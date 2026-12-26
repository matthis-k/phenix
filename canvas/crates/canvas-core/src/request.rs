use crate::{Editor, Result};
use phenix_plugin::Contribution;
use serde_json::Value;

/// What a plugin's own interface asks of its Rust part, when neither a tool
/// action nor an object covers it. The host passes the request on by ID.
#[derive(Clone, Copy)]
pub struct PluginRequest {
    /// Starts with the plugin's ID, such as `media.pdf.frames`.
    pub id: &'static str,
    /// Change the document only through the editor, which keeps the history.
    pub handle: fn(&mut Editor, &RequestContext<'_>, Value) -> Result<Value>,
}
pub struct RequestContext<'a> {
    /// The open notebook page.
    pub page: &'a str,
}
impl Contribution for PluginRequest {
    const KIND: &'static str = "canvas.request";
    fn id(&self) -> &str { self.id }
}
