//! Immutable audio/video resource placements and remote video descriptors.
//! Playback sessions stay in an optional platform adapter, not the document.
use super::frame_rect;
use canvas_core::{CanvasControl, Color, Document, Object, ObjectType, PayloadEditing, Point, Primitive, Result, ToolContext};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

pub const TYPE: &str = "phenix.media.playback-frame";
const SCHEMA: u32 = 1;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind { Audio, Video, Youtube, WebImage }

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MediaFrame {
    pub kind: Kind,
    pub rect: [f64; 4],
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mime: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub video_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

impl MediaFrame {
    fn decode(schema: u32, payload: &Value) -> Result<Self> {
        if schema != SCHEMA { return Err("unsupported media frame schema".into()); }
        let frame = Self::deserialize(payload)?;
        frame.validate()?;
        Ok(frame)
    }
    fn validate(&self) -> Result<()> {
        self.validate_descriptor()?;
        if matches!(self.kind, Kind::Audio | Kind::Video) && self.source.is_none_or(|source| source == 0) {
            return Err("missing local media asset".into());
        }
        Ok(())
    }
    fn validate_descriptor(&self) -> Result<()> {
        frame_rect::validate(self.rect)?;
        if self.label.chars().count() > 100 || self.label.chars().any(char::is_control) {
            return Err("invalid media frame label".into());
        }
        match self.kind {
            Kind::Audio | Kind::Video => {
                if self.video_id.is_some() || self.url.is_some()
                    || !self.mime.as_deref().is_some_and(|mime| accepted_mime(self.kind, mime))
                {
                    return Err("invalid local audio or video asset".into());
                }
            }
            Kind::Youtube => {
                if self.source.is_some() || self.mime.is_some() || self.url.is_some()
                    || !self.video_id.as_deref().is_some_and(is_youtube_id)
                {
                    return Err("invalid YouTube video ID".into());
                }
            }
            Kind::WebImage => {
                if self.source.is_some() || self.mime.is_some() || self.video_id.is_some()
                    || !self.url.as_deref().is_some_and(is_https_image_url)
                {
                    return Err("invalid web image URL".into());
                }
            }
        }
        Ok(())
    }
    pub fn from_object(object: &Object, document: &Document) -> Result<Self> {
        if object.type_id != TYPE { return Err("object is not a playback frame".into()); }
        let frame = Self::decode(object.schema, &object.payload)?;
        if let Some(source) = frame.source {
            if object.resources.as_slice() != [source]
                || document.asset(source).is_none_or(|asset| Some(asset.mime.as_str()) != frame.mime.as_deref())
            {
                return Err("media frame resource mismatch".into());
            }
        } else if !object.resources.is_empty() {
            return Err("remote media frame cannot own local assets".into());
        }
        Ok(frame)
    }
}

fn accepted_mime(kind: Kind, mime: &str) -> bool {
    let prefix = match kind {
        Kind::Audio => "audio/",
        Kind::Video => "video/",
        Kind::Youtube | Kind::WebImage => return false,
    };
    mime.strip_prefix(prefix).is_some_and(|subtype|
        !subtype.is_empty() && subtype.len() <= 64
        && subtype.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'+' | b'.' | b'-'))
    )
}

/// The native presenter may parse vetted YouTube URL forms, but no URL,
/// external origin, or arbitrary query parameter enters notebook storage.
fn is_youtube_id(id: &str) -> bool {
    id.len() == 11 && id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

/// A local persistence guard, not a network permission decision. The
/// platform must also enforce public destinations and bounded responses.
fn is_https_image_url(url: &str) -> bool {
    if url.len() > 2048 || !url.bytes().all(|b| b.is_ascii_graphic() && b != b'\\') {
        return false;
    }
    let Some(rest) = url.strip_prefix("https://") else { return false; };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if let Some(ipv6) = authority.strip_prefix('[') {
        return ipv6.split_once(']').is_some_and(|(address, suffix)|
            address.parse::<std::net::Ipv6Addr>().is_ok() && matches!(suffix, "" | ":443")
        );
    }
    let host = authority.strip_suffix(":443").unwrap_or(authority);
    let host = host.strip_suffix('.').unwrap_or(host);
    !host.is_empty() && host.len() <= 253 && host.split('.').all(|label|
        !label.is_empty() && label.len() <= 63
        && !label.starts_with('-') && !label.ends_with('-')
        && label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Create {
    kind: Kind,
    rect: [f64; 4],
    #[serde(default)]
    label: String,
    #[serde(default)]
    source_path: String,
    mime: Option<String>,
    video_id: Option<String>,
    url: Option<String>,
}

pub(crate) fn create(ctx: &mut ToolContext<'_>, request: Value) -> Result<()> {
    let req: Create = serde_json::from_value(request)?;
    let mut frame = MediaFrame {
        kind: req.kind, rect: req.rect, label: req.label,
        source: None, mime: req.mime, video_id: req.video_id, url: req.url,
    };
    match frame.kind {
        Kind::Audio | Kind::Video => {
            if req.source_path.is_empty() { return Err("choose a local media file".into()); }
            frame.validate_descriptor()?;
            let bytes = super::read(&req.source_path)?;
            frame.source = Some(ctx.document.add_asset(frame.mime.as_deref().unwrap(), bytes)?);
        }
        Kind::Youtube | Kind::WebImage => {
            if !req.source_path.is_empty() { return Err("remote frames cannot import local files".into()); }
            frame.validate()?;
        }
    }
    let object = ctx.document.insert_with_resources(
        ctx.layer, TYPE, SCHEMA, serde_json::to_value(&frame)?, frame.source.into_iter().collect(),
    )?;
    ctx.selection.clear();
    ctx.selection.insert(object);
    Ok(())
}
pub struct MediaFrameType;

impl ObjectType for MediaFrameType {
    fn id(&self) -> &'static str { TYPE }
    fn validate(&self, schema: u32, payload: &Value) -> Result<()> {
        MediaFrame::decode(schema, payload).map(|_| ())
    }
    fn render(&self, schema: u32, payload: &Value, out: &mut Vec<Primitive>) -> Result<()> {
        let frame = MediaFrame::decode(schema, payload)?;
        out.push(frame_rect::paper(frame.rect, Color(49, 54, 72)));
        Ok(())
    }
    fn editing(&self) -> Option<&dyn PayloadEditing> { Some(self) }
    fn remap_assets(&self, schema: u32, payload: &Value, ids: &BTreeMap<u64, u64>) -> Result<Value> {
        let mut frame = MediaFrame::decode(schema, payload)?;
        if let Some(source) = frame.source {
            frame.source = Some(*ids.get(&source).ok_or("missing copied media asset")?);
        }
        Ok(serde_json::to_value(frame)?)
    }
}

impl PayloadEditing for MediaFrameType {
    fn handles(&self, schema: u32, payload: &Value) -> Result<Vec<CanvasControl>> {
        Ok(frame_rect::handles(MediaFrame::decode(schema, payload)?.rect))
    }
    fn edit(&self, schema: u32, payload: &Value, key: &str, at: Point) -> Result<Value> {
        let mut frame = MediaFrame::decode(schema, payload)?;
        frame.rect = frame_rect::resized(frame.rect, key, at)?;
        Ok(serde_json::to_value(frame)?)
    }
}
