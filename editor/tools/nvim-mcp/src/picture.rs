//! The screen as a PNG, for what text cannot show: colors, selection, borders.

use crate::screen::{Screen, Style};
use ab_glyph::{Font, FontVec, PxScale, ScaleFont};
use std::path::PathBuf;

/// Width of one screen cell in pixels.
const CELL: usize = 10;

pub struct Painter {
    /// The first font sets the cell size; the others fill in missing characters.
    fonts: Vec<(FontVec, PxScale)>,
    height: usize,
    baseline: f32,
}

impl Painter {
    pub fn new(files: &[PathBuf]) -> Result<Self, String> {
        let mut fonts = vec![];
        let mut em = 0.0;
        for file in files {
            let bytes = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
            let font = FontVec::try_from_vec(bytes).map_err(|e| format!("{}: {e}", file.display()))?;
            let units = font.units_per_em().ok_or("a font without a size")?;
            if fonts.is_empty() {
                em = CELL as f32 * units / font.h_advance_unscaled(font.glyph_id('M'));
            }
            let scale = PxScale::from(em * font.height_unscaled() / units);
            fonts.push((font, scale));
        }
        let (font, scale) = fonts
            .first()
            .ok_or("pictures need a font; start the server with --font")?;
        let scaled = font.as_scaled(*scale);
        let (height, baseline) = (scaled.height().round() as usize, scaled.ascent());
        Ok(Self {
            fonts,
            height,
            baseline,
        })
    }

    pub fn paint(&self, screen: &Screen) -> Result<Vec<u8>, String> {
        let width = screen.width * CELL;
        let mut pixels = vec![0u8; width * screen.height * self.height * 3];
        let mut canvas = Canvas {
            pixels: &mut pixels,
            width,
        };
        // All backgrounds first, because a glyph may reach into the next cell.
        for pass in [Pass::Background, Pass::Text] {
            for (index, cell) in screen.cells.iter().enumerate() {
                let (column, row) = (index % screen.width, index / screen.width);
                let style = screen.styles.get(&cell.style).copied().unwrap_or_default();
                let cursor = (column, row) == screen.cursor;
                let (foreground, background) = colors(screen, style, cursor);
                let (x, y) = (column * CELL, row * self.height);
                match pass {
                    Pass::Background => canvas.fill(x, y, CELL, self.height, background),
                    Pass::Text => {
                        self.glyphs(&mut canvas, &cell.text, x, y, foreground);
                        if style.underline {
                            let line = style.special.unwrap_or(foreground);
                            canvas.fill(x, y + self.height - 2, CELL, 1, line);
                        }
                        if style.strikethrough {
                            canvas.fill(x, y + self.height / 2, CELL, 1, foreground);
                        }
                    }
                }
            }
        }
        encode(&pixels, width, screen.height * self.height).map_err(|e| e.to_string())
    }

    fn glyphs(&self, canvas: &mut Canvas, text: &str, x: usize, y: usize, color: u32) {
        for character in text.chars().filter(|c| !c.is_whitespace()) {
            if let Some(edges) = edges(character) {
                self.bars(canvas, edges, x, y, color);
                continue;
            }
            let known = self.fonts.iter().find(|(font, _)| font.glyph_id(character).0 != 0);
            // Variation selectors and joiners have no picture of their own.
            let Some((font, scale)) = known else { continue };
            let position = ab_glyph::point(x as f32, y as f32 + self.baseline);
            let glyph = font.glyph_id(character).with_scale_and_position(*scale, position);
            if let Some(outline) = font.outline_glyph(glyph) {
                let bounds = outline.px_bounds();
                outline.draw(|dx, dy, coverage| {
                    canvas.blend(
                        bounds.min.x as i64 + i64::from(dx),
                        bounds.min.y as i64 + i64::from(dy),
                        color,
                        coverage,
                    );
                });
            }
        }
    }

    /// Thin bars along the edges of a cell, which join with those of the next cells.
    fn bars(&self, canvas: &mut Canvas, edges: Edges, x: usize, y: usize, color: u32) {
        let (wide, high) = ((CELL / 8).max(1), (self.height / 8).max(1));
        if edges.top {
            canvas.fill(x, y, CELL, high, color);
        }
        if edges.bottom {
            canvas.fill(x, y + self.height - high, CELL, high, color);
        }
        if edges.left {
            canvas.fill(x, y, wide, self.height, color);
        }
        if edges.right {
            canvas.fill(x + CELL - wide, y, wide, self.height, color);
        }
    }
}

#[derive(Default)]
struct Edges {
    top: bool,
    bottom: bool,
    left: bool,
    right: bool,
}

/// The characters of a border at the outer edge. Terminals draw them on their
/// own, because few fonts have the corners.
fn edges(character: char) -> Option<Edges> {
    Some(Edges {
        top: matches!(character, '▔' | '🭽' | '🭾'),
        bottom: matches!(character, '▁' | '🭼' | '🭿'),
        left: matches!(character, '▏' | '🭽' | '🭼'),
        right: matches!(character, '▕' | '🭾' | '🭿'),
    })
    .filter(|edges| edges.top || edges.bottom || edges.left || edges.right)
}

enum Pass {
    Background,
    Text,
}

fn colors(screen: &Screen, style: Style, cursor: bool) -> (u32, u32) {
    let foreground = style.foreground.unwrap_or(screen.foreground);
    let background = style.background.unwrap_or(screen.background);
    if style.reverse != cursor {
        (background, foreground)
    } else {
        (foreground, background)
    }
}

struct Canvas<'a> {
    pixels: &'a mut [u8],
    width: usize,
}

impl Canvas<'_> {
    fn fill(&mut self, x: usize, y: usize, width: usize, height: usize, color: u32) {
        for row in y..y + height {
            for column in x..x + width {
                self.blend(column as i64, row as i64, color, 1.0);
            }
        }
    }

    fn blend(&mut self, x: i64, y: i64, color: u32, coverage: f32) {
        if x < 0 || y < 0 || x >= self.width as i64 {
            return;
        }
        let start = (y as usize * self.width + x as usize) * 3;
        let Some(pixel) = self.pixels.get_mut(start..start + 3) else {
            return;
        };
        let [_, new @ ..] = color.to_be_bytes();
        for (old, new) in pixel.iter_mut().zip(new) {
            let mixed = f32::from(*old) + (f32::from(new) - f32::from(*old)) * coverage.min(1.0);
            *old = mixed.round() as u8;
        }
    }
}

fn encode(pixels: &[u8], width: usize, height: usize) -> Result<Vec<u8>, png::EncodingError> {
    let mut file = vec![];
    let mut encoder = png::Encoder::new(&mut file, width as u32, height as u32);
    encoder.set_color(png::ColorType::Rgb);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(pixels)?;
    writer.finish()?;
    Ok(file)
}
