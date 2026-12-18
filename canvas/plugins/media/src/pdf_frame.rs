//! An editable page placement over an immutable, portable document asset.
//! The provider never decodes a PDF or stores native handles or cache entries.
use canvas_core::{
    CanvasControl, Color, Document, Object, ObjectType, PayloadEditing, Point, Primitive, Result,
    ToolContext,
};
use super::frame_rect;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

pub const TYPE: &str = "phenix.media.pdf-frame";
const SCHEMA: u32 = 1;
const MAX_STROKES: usize = 1024;
const MAX_SOURCE_BYTES: usize = 32 * 1024 * 1024;
const MAX_PAGES: u32 = 4096;
const MAX_POINTS: usize = 65536;

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PdfStroke {
    pub points: Vec<[f64; 2]>,
    pub color: [u8; 3],
    pub width: f64,
}

impl PdfStroke {
    fn validate(&self) -> Result<()> {
        if self.points.is_empty()
            || self.points.len() > 4096
            || !(0.0001..=0.1).contains(&self.width)
            || self.points.iter().flatten().any(|v| !(0. ..=1.).contains(v))
        {
            return Err("invalid PDF annotation".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct PdfFrame {
    pub source: u64,
    pub rect: [f64; 4],
    pub page_count: u32,
    pub page: u32,
    #[serde(default)]
    pub range: Option<[u32; 2]>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub annotations: BTreeMap<u32, Vec<PdfStroke>>,
}

impl PdfFrame {
    pub fn from_object(object: &Object) -> Result<Self> {
        if object.type_id != TYPE {
            return Err("object is not a PDF frame".into());
        }
        let frame = Self::decode(object.schema, &object.payload)?;
        if object.resources.as_slice() != [frame.source] {
            return Err("PDF frame resource mismatch".into());
        }
        Ok(frame)
    }
    pub fn verify_source(&self, document: &Document) -> Result<()> {
        if !document.asset(self.source).is_some_and(|a| a.mime == "application/pdf") {
            return Err("missing PDF source".into());
        }
        Ok(())
    }
    pub fn active_strokes(&self) -> &[PdfStroke] {
        self.annotations.get(&self.page).map_or(&[], Vec::as_slice)
    }
    fn decode(schema: u32, payload: &Value) -> Result<Self> {
        if schema != SCHEMA {
            return Err("unsupported PDF frame schema".into());
        }
        let frame: Self = Self::deserialize(payload)?;
        frame.validate()?;
        Ok(frame)
    }
    fn limits(&self) -> Result<[u32; 2]> {
        if !(1..=MAX_PAGES).contains(&self.page_count) {
            return Err("PDF frame must have between 1 and 4096 pages".into());
        }
        let last = self.page_count - 1;
        let [first, end] = self.range.unwrap_or([0, last]);
        if first > end || end > last {
            return Err("PDF page range is invalid".into());
        }
        Ok([first, end])
    }
    fn validate(&self) -> Result<()> {
        let [first, last] = self.limits()?;
        if !(first..=last).contains(&self.page) {
            return Err("PDF page is outside the frame range".into());
        }
        frame_rect::validate(self.rect)?;
        let mut strokes = 0;
        let mut points = 0;
        for (&page, page_strokes) in &self.annotations {
            if page >= self.page_count || page_strokes.is_empty() {
                return Err("invalid PDF annotation page".into());
            }
            strokes += page_strokes.len();
            if strokes > MAX_STROKES {
                return Err("PDF annotation count exceeds limit".into());
            }
            for stroke in page_strokes {
                stroke.validate()?;
                points += stroke.points.len();
                if points > MAX_POINTS {
                    return Err("PDF annotation point count exceeds limit".into());
                }
            }
        }
        Ok(())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Create {
    source: String,
    rect: [f64; 4],
    page_count: u32,
    #[serde(default)]
    page: u32,
    range: Option<[u32; 2]>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Update {
    id: u64,
    rect: Option<[f64; 4]>,
    page: Option<u32>,
    // Distinguish omission (keep) from null (clear).
    #[serde(default, deserialize_with = "present_range")]
    range: Option<Option<[u32; 2]>>,
    stroke: Option<PdfStroke>,
    stroke_page: Option<u32>,
    #[serde(default)]
    remove_last_stroke: bool,
}
fn present_range<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<Option<[u32; 2]>>, D::Error> {
    Option::deserialize(d).map(Some)
}

pub(crate) fn create(ctx: &mut ToolContext<'_>, value: Value) -> Result<()> {
    let v: Create = serde_json::from_value(value)?;
    let mut frame = PdfFrame {
        source: 0,
        rect: v.rect,
        page_count: v.page_count,
        page: v.page,
        range: v.range,
        annotations: BTreeMap::new(),
    };
    frame.validate()?;
    let bytes = super::read_limited(&v.source, MAX_SOURCE_BYTES)?;
    // Minimal type check only; the native adapter must open the document
    // and supply its page count before creating a placement.
    if !bytes.starts_with(b"%PDF-") {
        return Err("file is not a PDF".into());
    }
    frame.source = ctx.document.add_asset("application/pdf", bytes)?;
    let id = ctx.document.insert_with_resources(
        ctx.layer, TYPE, SCHEMA, serde_json::to_value(&frame)?, vec![frame.source],
    )?;
    ctx.selection.clear();
    ctx.selection.insert(id);
    Ok(())
}

pub(crate) fn update(ctx: &mut ToolContext<'_>, value: Value) -> Result<()> {
    let v: Update = serde_json::from_value(value)?;
    let object = ctx.document.editable_object(v.id).ok_or("PDF frame unavailable or locked")?;
    let mut frame = PdfFrame::from_object(object)?;
    frame.verify_source(ctx.document)?;
    let prior = frame.clone();
    if let Some(range) = v.range {
        frame.range = range;
        let [first, last] = frame.limits()?;
        frame.page = frame.page.clamp(first, last);
    }
    if let Some(rect) = v.rect {
        frame.rect = rect;
    }
    if let Some(page) = v.page {
        frame.page = page;
    }
    if v.remove_last_stroke || v.stroke.is_some() {
        if v.stroke_page != Some(prior.page) || frame.page != prior.page {
            return Err("PDF page changed during the annotation gesture".into());
        }
        if let Some(stroke) = v.stroke {
            if v.remove_last_stroke {
                return Err("conflicting PDF annotation edits".into());
            }
            frame.annotations.entry(frame.page).or_default().push(stroke);
        } else if let Some(strokes) = frame.annotations.get_mut(&frame.page) {
            strokes.pop();
            if strokes.is_empty() {
                frame.annotations.remove(&frame.page);
            }
        }
    }
    frame.validate()?;
    if frame != prior {
        ctx.document.set_payload(v.id, serde_json::to_value(frame)?)?;
    }
    Ok(())
}

fn render_rect(schema: u32, payload: &Value) -> Result<[f64; 4]> {
    if schema != SCHEMA { return Err("unsupported PDF frame schema".into()); }
    let rect = <[f64; 4]>::deserialize(&payload["rect"])?;
    frame_rect::validate(rect)?;
    Ok(rect)
}

pub struct PdfFrameType;

impl ObjectType for PdfFrameType {
    fn id(&self) -> &'static str { TYPE }
    fn validate(&self, schema: u32, p: &Value) -> Result<()> { PdfFrame::decode(schema, p).map(|_| ()) }
    fn editing(&self) -> Option<&dyn PayloadEditing> { Some(self) }
    fn remap_assets(&self, schema: u32, p: &Value, ids: &BTreeMap<u64, u64>) -> Result<Value> {
        let mut frame = PdfFrame::decode(schema, p)?;
        frame.source = *ids.get(&frame.source).ok_or("missing copied PDF source")?;
        Ok(serde_json::to_value(frame)?)
    }
    fn render(&self, schema: u32, p: &Value, out: &mut Vec<Primitive>) -> Result<()> {
        // A portable selection target when the optional host decoder is absent.
        out.push(frame_rect::paper(render_rect(schema, p)?, Color(245, 245, 248)));
        Ok(())
    }
}

impl PayloadEditing for PdfFrameType {
    fn handles(&self, schema: u32, p: &Value) -> Result<Vec<CanvasControl>> {
        Ok(frame_rect::handles(render_rect(schema, p)?))
    }
    fn edit(&self, schema: u32, p: &Value, key: &str, at: Point) -> Result<Value> {
        let mut frame = PdfFrame::decode(schema, p)?;
        frame.rect = frame_rect::resized(frame.rect, key, at)?;
        Ok(serde_json::to_value(frame)?)
    }
}
