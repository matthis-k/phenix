//! Optional adapter: Core does not depend on the shaper.
use canvas_core::{PathCommand, Point};
use unicode_bidi::ParagraphBidiInfo;
use unicode_segmentation::UnicodeSegmentation;
use std::sync::LazyLock;
use harfrust::{Buffer, Direction, GlyphId, ShaperFont};
use skrifa::{FontRef, MetadataProvider, instance::{LocationRef, Size}, outline::{DrawSettings, OutlinePen}};

pub struct LabelRun {
    pub advance: f64,

    commands: Vec<PathCommand>,
}
struct Builder<'a> {
    commands: &'a mut Vec<PathCommand>,
    x: f64,
    y: f64,
    current: Point,
}
impl Builder<'_> {
    fn point(&self, x: f32, y: f32) -> Point {
        Point::new(self.x + f64::from(x), self.y - f64::from(y))
    }
}
impl OutlinePen for Builder<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.current = self.point(x,y);
        self.commands.push(PathCommand::Move(self.current));
    }
    fn line_to(&mut self, x:f32, y:f32) {
        self.current = self.point(x,y);
        self.commands.push(PathCommand::Line(self.current));
    }
    fn quad_to(&mut self, x1:f32, y1:f32, x:f32, y:f32) {
        let q = self.point(x1,y1);
        let b = self.point(x,y);
        let toward = |p:Point| Point::new(p.x+(q.x-p.x)*2./3., p.y+(q.y-p.y)*2./3.);
        self.commands.push(PathCommand::Cubic(toward(self.current),toward(b),b));
        self.current = b;
    }
    fn curve_to(&mut self, x1:f32, y1:f32, x2:f32, y2:f32, x:f32, y:f32) {
        self.current = self.point(x,y);
        self.commands.push(PathCommand::Cubic(self.point(x1,y1),self.point(x2,y2),self.current));
    }
    fn close(&mut self) { self.commands.push(PathCommand::Close); }
}

/// Shapes a simple script/direction run. A missing glyph is a failed
/// coverage result so callers can fall back without silently dropping text.
fn shape(font: Font, text: &str, rtl: bool, outlines: bool) -> Option<LabelRun> {
    let face = font.face();
    let mut buffer = Buffer::new();
    buffer.push_str(text);
    buffer.set_direction(if rtl {Direction::RightToLeft} else {Direction::LeftToRight});
    buffer.guess_segment_properties();
    harfrust::shape(&ShaperFont::new(&face.shaping), &mut buffer, Default::default()).ok()?;
    if buffer.glyph_infos().iter().any(|id| id.glyph_id == 0) { return None; }
    let units = f64::from(face.shaping.units_per_em());
    let glyphs = outlines.then(|| face.source.outline_glyphs());
    let mut commands = Vec::new();
    let (mut advance,mut y) = (0.,0.);
    for (glyph, pos) in buffer.glyph_infos().iter().zip(buffer.glyph_positions()) {
        let sy = y-f64::from(pos.y_offset);
        let mut builder = Builder{x:advance+f64::from(pos.x_offset),y:sy,current:Point::new(0.,0.),commands:&mut commands};
        if let Some(outline) = glyphs.as_ref().and_then(|set| set.get(GlyphId::new(glyph.glyph_id))) {
            outline.draw(DrawSettings::unhinted(Size::unscaled(), LocationRef::default()), &mut builder).ok()?;
        }
        advance += f64::from(pos.x_advance);
        y -= f64::from(pos.y_advance);
    }
    let point = |p:Point| Point::new(p.x/units,p.y/units);
    for command in &mut commands {
        *command = match *command {
            PathCommand::Move(p) => PathCommand::Move(point(p)),
            PathCommand::Line(p) => PathCommand::Line(point(p)),
            PathCommand::Cubic(a,b,c) => PathCommand::Cubic(point(a),point(b),point(c)),
            PathCommand::Close => PathCommand::Close,
        };
    }
    Some(LabelRun {advance:advance/units,commands})
}

#[derive(Clone,Copy,PartialEq,Eq)]
enum Font { Hand, Sans, Han }
struct BundledFace {
    shaping: harfrust::Font,
    source: FontRef<'static>,
}
impl BundledFace {
    fn new(bytes: &'static [u8]) -> Self {
        Self {
            shaping: harfrust::Font::new(bytes, 0).expect("bundled shaping font"),
            source: FontRef::new(bytes).expect("bundled outline font"),
        }
    }
}
impl Font {
    fn face(self) -> &'static BundledFace {
        static HAND: LazyLock<BundledFace> = LazyLock::new(|| BundledFace::new(include_bytes!("../fonts/FuzzyBubbles-Regular.ttf")));
        static SANS: LazyLock<BundledFace> = LazyLock::new(|| BundledFace::new(include_bytes!("../fonts/DejaVuSans.ttf")));
        static HAN: LazyLock<BundledFace> = LazyLock::new(|| BundledFace::new(include_bytes!("../fonts/PhenixHanFallback-Regular.otf")));
        match self { Self::Hand => &HAND, Self::Sans => &SANS, Self::Han => &HAN }
    }
    fn covers(self, text: &str) -> bool {
        let map = self.face().shaping.charmap();
        text.chars().all(|c| map.map_unicode(c).is_some_and(|g| g.to_u32() != 0))
    }
}
pub const LEADING:f64=1.38;
fn line_layout(text:&str)->LabelRun { layout_with_font(text,Font::Hand,true) }
pub fn plain_label(text:&str)->LabelRun { layout_with_font(text,Font::Sans,true) }
pub fn plain_label_advance(text:&str)->f64 { layout_with_font(text,Font::Sans,false).advance }
fn layout_with_font(text:&str, primary:Font, outlines:bool)->LabelRun {
    let mut result=LabelRun{advance:0.,commands:vec![]};
    if text.is_empty(){return result;}
    let bidi=ParagraphBidiInfo::new(text,None);
    let (levels,runs)=bidi.visual_runs(0..text.len());
    for r in runs{
        let rtl=levels[r.start].is_rtl();
        let mut spans:Vec<(Font,String)>=Vec::new();
        for g in text[r].graphemes(true){
            let face=[primary,Font::Sans,Font::Han].into_iter().find(|font|font.covers(g));
            let (face,g)=face.map(|font|(font,g)).unwrap_or((Font::Sans,"\u{fffd}"));
            if let Some((_,span))=spans.last_mut().filter(|(font,_)|*font==face){span.push_str(g);}
            else{spans.push((face,g.to_owned()));}
        }
        if rtl{spans.reverse();}
        for (face,s) in spans{
            if let Some(span)=shape(face,&s,rtl,outlines){
                let shift=canvas_core::Transform::translation(Point::new(result.advance,0.));
                result.commands.extend(span.commands.into_iter().map(|p|p.transformed(shift)));
                result.advance+=span.advance;
            }
        }
    }
    result
}
pub fn lines(text:&str,max_em:f64)->Vec<LabelRun>{
    let mut lines=vec![];
    for paragraph in text.split('\n'){
        let paragraph=paragraph.replace('\t',"    ");
        let mut content=String::new();
        let mut count=0.;
        let mut pending_space=String::new();
        for token in paragraph.split_inclusive(char::is_whitespace){
            let word=token.trim_end_matches(char::is_whitespace);
            if word.is_empty(){pending_space.push_str(token);continue;}
            let space_advance=line_layout(&pending_space).advance;
            let run=line_layout(word);
            if !content.is_empty() && count+space_advance+run.advance>max_em{
                lines.push(line_layout(&content));content.clear();count=0.;pending_space.clear();
            }
            if run.advance>max_em{
                for cluster in word.graphemes(true){
                    let w=line_layout(cluster).advance;
                    if !content.is_empty()&&count+w>max_em{
                        lines.push(line_layout(&content));content.clear();count=0.;
                    }
                    content.push_str(cluster);count+=w;
                }
            }else{
                content.push_str(&pending_space);content.push_str(word);count+=space_advance+run.advance;
            }
            pending_space=token[word.len()..].to_owned();
        }
        lines.push(line_layout(&content));
    }
    lines
}
impl LabelRun{
 pub fn at(self,x:f64,baseline:f64,size:f64)->Vec<PathCommand>{
    let t=canvas_core::Transform([size,0.,0.,size,x,baseline]);
    self.commands.into_iter().map(|p|p.transformed(t)).collect()
 }
}

#[cfg(test)]
mod tests {
    use super::{plain_label, plain_label_advance};

    #[test]
    fn stored_label_layout_uses_the_same_advances_after_the_shaper_migration() {
        // Reference widths in em from the shipped fonts and prior renderer.
        for (text, width) in [
            ("AV ffi office", 5.650390625),
            ("e\u{301} café", 3.06298828125),
            ("123 אבג, שלום!", 7.134765625),
            ("مرحبا 123", 4.53857421875),
            ("Graph 图 文档", 6.703125),
            ("🤖", 1.025390625),
            (" ", 0.31787109375),
        ] {
            assert_eq!(plain_label(text).advance, width, "{text}");
            assert_eq!(plain_label_advance(text), width, "{text}");
        }
    }
}
