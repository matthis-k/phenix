//! What Neovim draws, kept up to date from its UI events.

use nvim_rs::Value;
use std::collections::HashMap;
use std::time::Instant;

#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    /// Empty for the right half of a wide character.
    pub text: String,
    pub style: u64,
}

impl Default for Cell {
    fn default() -> Self {
        Self {
            text: " ".into(),
            style: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Style {
    pub foreground: Option<u32>,
    pub background: Option<u32>,
    pub special: Option<u32>,
    pub reverse: bool,
    pub underline: bool,
    pub strikethrough: bool,
}

pub struct Screen {
    pub width: usize,
    pub height: usize,
    pub cells: Vec<Cell>,
    /// Column and row, counted from 0.
    pub cursor: (usize, usize),
    pub mode: String,
    pub styles: HashMap<u64, Style>,
    pub foreground: u32,
    pub background: u32,
    /// When Neovim last finished drawing.
    pub drawn: Option<Instant>,
}

impl Default for Screen {
    fn default() -> Self {
        Self {
            width: 0,
            height: 0,
            cells: vec![],
            cursor: (0, 0),
            mode: String::new(),
            styles: HashMap::new(),
            foreground: 0xffffff,
            background: 0x000000,
            drawn: None,
        }
    }
}

fn number(value: Option<&Value>) -> Option<usize> {
    value?.as_u64()?.try_into().ok()
}

fn color(value: Option<&Value>) -> Option<u32> {
    // Neovim sends -1 for "not set".
    value?.as_u64()?.try_into().ok()
}

impl Screen {
    /// Apply the arguments of one `redraw` notification.
    pub fn redraw(&mut self, batches: &[Value]) {
        for batch in batches.iter().filter_map(Value::as_array) {
            let Some((name, calls)) = batch.split_first() else {
                continue;
            };
            for call in calls.iter().filter_map(Value::as_array) {
                self.event(name.as_str().unwrap_or_default(), call);
            }
        }
    }

    fn event(&mut self, name: &str, args: &[Value]) -> Option<()> {
        match name {
            "grid_resize" => {
                (self.width, self.height) = (number(args.get(1))?, number(args.get(2))?);
                self.cells = vec![Cell::default(); self.width * self.height];
            }
            "grid_clear" => self.cells.fill(Cell::default()),
            "grid_cursor_goto" => self.cursor = (number(args.get(2))?, number(args.get(1))?),
            "grid_line" => self.line(number(args.get(1))?, number(args.get(2))?, args.get(3)?.as_array()?),
            "grid_scroll" => self.scroll(args)?,
            "mode_change" => self.mode = args.first()?.as_str()?.to_owned(),
            "default_colors_set" => {
                self.foreground = color(args.first()).unwrap_or(0xffffff);
                self.background = color(args.get(1)).unwrap_or(0x000000);
            }
            "hl_attr_define" => {
                self.styles.insert(args.first()?.as_u64()?, style(args.get(1)?));
            }
            "flush" => self.drawn = Some(Instant::now()),
            _ => {}
        }
        Some(())
    }

    fn line(&mut self, row: usize, start: usize, cells: &[Value]) {
        let (mut column, mut style) = (start, 0);
        for cell in cells.iter().filter_map(Value::as_array) {
            // A cell without a style repeats the one before it.
            style = cell.get(1).and_then(Value::as_u64).unwrap_or(style);
            let text = cell.first().and_then(Value::as_str).unwrap_or_default();
            for _ in 0..number(cell.get(2)).unwrap_or(1) {
                if row < self.height && column < self.width {
                    self.cells[row * self.width + column] = Cell {
                        text: text.to_owned(),
                        style,
                    };
                }
                column += 1;
            }
        }
    }

    fn scroll(&mut self, args: &[Value]) -> Option<()> {
        let (top, bottom) = (number(args.get(1))?, number(args.get(2))?.min(self.height));
        let (left, right) = (number(args.get(3))?, number(args.get(4))?.min(self.width));
        let rows = args.get(5)?.as_i64()?;
        let mut moved = |to: usize| {
            let from = to as i64 + rows;
            if from >= top as i64 && from < bottom as i64 {
                for column in left..right {
                    self.cells[to * self.width + column] = self.cells[from as usize * self.width + column].clone();
                }
            }
        };
        if rows > 0 {
            (top..bottom).for_each(&mut moved);
        } else {
            (top..bottom).rev().for_each(&mut moved);
        }
        Some(())
    }

    /// A part of the screen as a screen of its own, as far as it is visible.
    pub fn part(&self, [column, row, width, height]: [usize; 4]) -> Screen {
        let (left, top) = (column.min(self.width), row.min(self.height));
        let (right, bottom) = ((left + width).min(self.width), (top + height).min(self.height));
        let cells = (top..bottom).flat_map(|row| self.row(row)[left..right].iter().cloned());
        let (x, y) = self.cursor;
        let inside = (left..right).contains(&x) && (top..bottom).contains(&y);
        Screen {
            width: right - left,
            height: bottom - top,
            cells: cells.collect(),
            cursor: if inside {
                (x - left, y - top)
            } else {
                (usize::MAX, usize::MAX)
            },
            mode: self.mode.clone(),
            styles: self.styles.clone(),
            foreground: self.foreground,
            background: self.background,
            drawn: self.drawn,
        }
    }

    fn row(&self, row: usize) -> &[Cell] {
        &self.cells[row * self.width..(row + 1) * self.width]
    }

    /// The screen as lines, without trailing blanks.
    pub fn text(&self) -> String {
        let lines: Vec<String> = (0..self.height)
            .map(|row| {
                let line: String = self.row(row).iter().map(|cell| cell.text.as_str()).collect();
                line.trim_end().to_owned()
            })
            .collect();
        lines.join("\n").trim_end().to_owned()
    }

    /// Where `needle` starts, as column and row. It has to be on one line.
    pub fn find(&self, needle: &str) -> Vec<(usize, usize)> {
        let mut found = vec![];
        if needle.is_empty() {
            return found;
        }
        for row in 0..self.height {
            let (mut line, mut columns) = (String::new(), HashMap::new());
            for (column, cell) in self.row(row).iter().enumerate() {
                if !cell.text.is_empty() {
                    columns.insert(line.len(), column);
                }
                line.push_str(&cell.text);
            }
            found.extend(
                line.match_indices(needle)
                    .filter_map(|(at, _)| Some((*columns.get(&at)?, row))),
            );
        }
        found
    }
}

fn style(attributes: &Value) -> Style {
    let mut style = Style::default();
    for (key, value) in attributes.as_map().into_iter().flatten() {
        let on = value.as_bool().unwrap_or(false);
        match key.as_str().unwrap_or_default() {
            "foreground" => style.foreground = color(Some(value)),
            "background" => style.background = color(Some(value)),
            "special" => style.special = color(Some(value)),
            "reverse" => style.reverse = on,
            "underline" | "undercurl" | "underdouble" | "underdotted" | "underdashed" => style.underline |= on,
            "strikethrough" => style.strikethrough = on,
            _ => {}
        }
    }
    style
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(values: Vec<Value>) -> Value {
        Value::Array(values)
    }
    fn event(name: &str, args: Vec<Value>) -> Value {
        list(vec![name.into(), list(args)])
    }
    fn line(row: u64, text: &str) -> Value {
        let cells = text.chars().map(|c| list(vec![c.to_string().into()])).collect();
        event("grid_line", vec![1.into(), row.into(), 0.into(), list(cells)])
    }
    fn screen(lines: &[&str]) -> Screen {
        let mut screen = Screen::default();
        screen.redraw(&[event("grid_resize", vec![1.into(), 6.into(), 4.into()])]);
        for (row, text) in lines.iter().enumerate() {
            screen.redraw(&[line(row as u64, text)]);
        }
        screen
    }
    fn scroll(screen: &mut Screen, top: u64, bottom: u64, rows: i64) {
        let args = vec![
            1.into(),
            top.into(),
            bottom.into(),
            0.into(),
            6.into(),
            rows.into(),
            0.into(),
        ];
        screen.redraw(&[event("grid_scroll", args)]);
    }

    #[test]
    fn a_region_scrolls_both_ways_and_leaves_the_rest() {
        let mut up = screen(&["a", "b", "c", "d"]);
        scroll(&mut up, 0, 3, 1);
        assert_eq!(up.text(), "b\nc\nc\nd");
        let mut down = screen(&["a", "b", "c", "d"]);
        scroll(&mut down, 1, 4, -1);
        assert_eq!(down.text(), "a\nb\nb\nc");
    }

    #[test]
    fn a_part_ends_at_the_edge_and_keeps_the_cursor_only_inside() {
        let mut screen = screen(&["abcdef", "ghijkl", "mnopqr"]);
        screen.redraw(&[event("grid_cursor_goto", vec![1.into(), 1.into(), 4.into()])]);
        let part = screen.part([3, 1, 9, 2]);
        assert_eq!((part.text().as_str(), part.cursor), ("jkl\npqr", (1, 0)));
        assert_ne!(screen.part([0, 0, 2, 2]).cursor, (0, 0));
        assert_eq!(screen.part([50, 50, 2, 2]).text(), "");
    }

    #[test]
    fn text_is_found_by_screen_column_behind_wide_characters() {
        let mut screen = screen(&[]);
        let cells = ["é", "日", "", "o", "k"].map(|text| list(vec![text.into()]));
        screen.redraw(&[event(
            "grid_line",
            vec![1.into(), 2.into(), 0.into(), list(cells.to_vec())],
        )]);
        assert_eq!(screen.find("ok"), [(3, 2)]);
        assert_eq!(screen.find("日ok"), [(1, 2)]);
        assert!(screen.find("").is_empty());
    }

    #[test]
    fn cells_repeat_and_inherit_their_style() {
        let mut screen = screen(&[]);
        let cells = vec![
            list(vec!["x".into(), 7.into(), 3.into()]),
            list(vec!["y".into()]),
            list(vec!["z".into(), 0.into()]),
        ];
        screen.redraw(&[event("grid_line", vec![1.into(), 0.into(), 0.into(), list(cells)])]);
        assert_eq!(screen.text(), "xxxyz");
        let styles: Vec<u64> = screen.cells[..5].iter().map(|cell| cell.style).collect();
        assert_eq!(styles, [7, 7, 7, 7, 0]);
    }
}
