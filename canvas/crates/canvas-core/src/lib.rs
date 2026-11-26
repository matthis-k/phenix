//! Domain-neutral document, contribution contracts and retained render vocabulary.
//! No knowledge of the standard plugins.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::{BTreeMap, BTreeSet}, fmt::Write, path::Path};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Point { pub x: f64, pub y: f64 }
impl Point { pub fn new(x: f64, y: f64) -> Self { Self { x, y } } }

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Transform(pub [f64; 6]);
impl Default for Transform { fn default() -> Self { Self([1., 0., 0., 1., 0., 0.]) } }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Layer { pub id: u64, pub name: String, pub visible: bool, pub locked: bool }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Object {
    pub id: u64,
    pub layer: u64,
    pub type_id: String,
    pub schema: u32,
    pub transform: Transform,
    pub payload: Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Document { next_id: u64, layers: Vec<Layer>, objects: Vec<Object> }
impl Default for Document {
    fn default() -> Self {
        Self { next_id: 1, layers: vec![Layer { id: 0, name: "Layer 1".into(), visible: true, locked: false }], objects: vec![] }
    }
}
impl Document {
    pub fn objects(&self) -> &[Object] { &self.objects }
    pub fn layers(&self) -> &[Layer] { &self.layers }
    pub fn set_layer_visibility(&mut self, layer: u64, visible: bool) -> Result<()> {
        self.layers.iter_mut().find(|l| l.id == layer).ok_or("unknown layer")?.visible = visible;
        Ok(())
    }
    pub fn add_layer(&mut self, name: impl Into<String>) -> Result<u64> {
        let id = self.allocate()?;
        self.layers.push(Layer { id, name: name.into(), visible: true, locked: false });
        Ok(id)
    }
    fn allocate(&mut self) -> Result<u64> {
        let id = self.next_id;
        self.next_id = id.checked_add(1).ok_or("id exhausted")?;
        Ok(id)
    }
    pub fn insert(&mut self, layer: u64, type_id: &str, schema: u32, payload: Value) -> Result<u64> {
        let target = self.layers.iter().find(|l| l.id == layer).ok_or("unknown layer")?;
        if target.locked { return Err("layer locked".into()); }
        let id = self.allocate()?;
        self.objects.push(Object { id, layer, type_id: type_id.into(), schema, transform: Transform::default(), payload });
        Ok(id)
    }
    pub fn validate(&self) -> Result<()> {
        let mut ids = BTreeSet::new();
        if self.layers.is_empty() { return Err("missing layers".into()); }
        for l in &self.layers { if !ids.insert(l.id) || l.id >= self.next_id { return Err("invalid layer ID".into()); } }
        for o in &self.objects {
            if !self.layers.iter().any(|l| l.id == o.layer) || !ids.insert(o.id) || o.id >= self.next_id || o.type_id.is_empty() || !o.transform.0.iter().all(|v| v.is_finite()) { return Err("invalid object envelope".into()); }
        }
        Ok(())
    }
}

/// Deliberately closed graphics vocabulary; it describes output, not object types.
#[derive(Clone, Debug, PartialEq)]
pub enum PathCommand { Move(Point), Line(Point), Cubic(Point, Point, Point), Close }
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color(pub u8, pub u8, pub u8);
#[derive(Clone, Debug, PartialEq)]
pub struct Stroke { pub color: Color, pub width: f64 }
#[derive(Clone, Debug, PartialEq)]
pub enum Primitive { Path { commands: Vec<PathCommand>, fill: Option<Color>, stroke: Option<Stroke> } }

/// Object codecs and rendering are supplied at composition time. No object enum.
pub trait ObjectType: Send + Sync {
    fn id(&self) -> &'static str;
    fn validate(&self, schema: u32, payload: &Value) -> Result<()>;
    fn render(&self, schema: u32, payload: &Value, out: &mut Vec<Primitive>) -> Result<()>;
}
/// A tool is behavior, not an object variant. The experiment uses completed gestures.
pub trait Tool: Send + Sync {
    fn id(&self) -> &'static str;
    fn apply(&self, document: &mut Document, layer: u64, input: Value) -> Result<u64>;
}

/// Device-neutral completed gesture. Tool implementations own interpretation.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct PointerSample { pub position: Point, pub pressure: f64 }

/// Optional tool contribution for pointer-driven frontends. Neither the input
/// router nor the renderer needs to know the tool's semantic object type.
pub trait GestureTool: Send + Sync {
    fn id(&self) -> &'static str;
    fn label(&self) -> &'static str;
    fn input(&self, samples: &[PointerSample]) -> Result<Value>;
    fn preview(&self, samples: &[PointerSample], out: &mut Vec<Primitive>) -> Result<()>;
}

/// Canvas-specific typed contributions, using the standalone Phenix registry.
use phenix_plugin::{Contribution, ContributionHandle, PluginSet};

pub struct ObjectContribution(pub Box<dyn ObjectType>);
impl Contribution for ObjectContribution {
    const KIND: &'static str = "canvas.object";
    fn id(&self) -> &str { self.0.id() }
}
pub struct ToolContribution(pub Box<dyn Tool>);
impl Contribution for ToolContribution {
    const KIND: &'static str = "canvas.tool";
    fn id(&self) -> &str { self.0.id() }
}
pub struct GestureContribution(pub Box<dyn GestureTool>);
impl Contribution for GestureContribution {
    const KIND: &'static str = "canvas.gesture";
    fn id(&self) -> &str { self.0.id() }
}

/// Resolved domain index over leased contributions. Plugin registration, ownership,
/// and lifecycle are exclusively handled by phenix-plugin.
#[derive(Default)]
pub struct Contributions {
    objects: BTreeMap<String, ContributionHandle<ObjectContribution>>,
    tools: BTreeMap<String, ContributionHandle<ToolContribution>>,
    gestures: BTreeMap<String, ContributionHandle<GestureContribution>>,
}
impl Contributions {
    pub fn resolve(set: &PluginSet) -> Result<Self> {
        let mut result = Self::default();
        for snapshot in set.snapshots() {
            for (_, kind, id) in snapshot.keys() {
                match kind {
                    ObjectContribution::KIND => {
                        let handle = snapshot.get::<ObjectContribution>(id).ok_or("invalid object contribution")?;
                        if result.objects.insert(id.into(), handle).is_some() { return Err(format!("ambiguous object type {id}").into()); }
                    }
                    ToolContribution::KIND => {
                        let handle = snapshot.get::<ToolContribution>(id).ok_or("invalid tool contribution")?;
                        if result.tools.insert(id.into(), handle).is_some() { return Err(format!("ambiguous tool {id}").into()); }
                    }
                    GestureContribution::KIND => {
                        let handle = snapshot.get::<GestureContribution>(id).ok_or("invalid gesture contribution")?;
                        if result.gestures.insert(id.into(), handle).is_some() { return Err(format!("ambiguous gesture {id}").into()); }
                    }
                    _ => {}
                }
            }
        }
        for id in result.gestures.keys() {
            if !result.tools.contains_key(id) { return Err(format!("gesture {id} has no tool").into()); }
        }
        Ok(result)
    }
    pub fn tool_ids(&self) -> impl Iterator<Item = &str> { self.tools.keys().map(String::as_str) }
    pub fn object_ids(&self) -> impl Iterator<Item = &str> { self.objects.keys().map(String::as_str) }
    pub fn gestures(&self) -> impl Iterator<Item = &dyn GestureTool> { self.gestures.values().map(|g| g.0.as_ref()) }
    pub fn gesture(&self, id: &str) -> Option<&dyn GestureTool> { self.gestures.get(id).map(|g| g.0.as_ref()) }
    fn validate_known(&self, doc: &Document) -> Result<()> {
        doc.validate()?;
        for o in doc.objects() {
            if let Some(provider) = self.objects.get(o.type_id.as_str()) { provider.0.validate(o.schema, &o.payload)?; }
        }
        Ok(())
    }
}

/// Snapshot transactions are intentionally a small experimental implementation.
pub struct Editor { document: Document, contributions: Contributions, undo: Vec<Document>, redo: Vec<Document> }
impl Editor {
    pub fn new(document: Document, contributions: Contributions) -> Result<Self> {
        contributions.validate_known(&document)?;
        Ok(Self { document, contributions, undo: vec![], redo: vec![] })
    }
    pub fn document(&self) -> &Document { &self.document }
    pub fn contributions(&self) -> &Contributions { &self.contributions }
    pub fn apply(&mut self, id: &str, layer: u64, input: Value) -> Result<u64> {
        let tool = self.contributions.tools.get(id).ok_or("unknown tool")?;
        let mut next = self.document.clone();
        let result = tool.0.apply(&mut next, layer, input)?;
        self.contributions.validate_known(&next)?;
        self.undo.push(std::mem::replace(&mut self.document, next));
        self.redo.clear();
        Ok(result)
    }
    pub fn undo(&mut self) -> bool {
        if let Some(mut prior) = self.undo.pop() {
            prior.next_id = prior.next_id.max(self.document.next_id);
            self.redo.push(std::mem::replace(&mut self.document, prior)); true
        } else { false }
    }
    pub fn redo(&mut self) -> bool {
        if let Some(mut next) = self.redo.pop() {
            next.next_id = next.next_id.max(self.document.next_id);
            self.undo.push(std::mem::replace(&mut self.document, next)); true
        } else { false }
    }
    pub fn render(&self) -> Result<Scene> {
        let mut scene = Scene::default();
        for layer in self.document.layers().iter().filter(|l| l.visible) {
            for o in self.document.objects().iter().filter(|o| o.layer == layer.id) {
                if let Some(provider) = self.contributions.objects.get(o.type_id.as_str()) {
                    let mut primitives = vec![];
                    provider.0.render(o.schema, &o.payload, &mut primitives)?;
                    scene.groups.push((o.transform, primitives));
                } else { scene.unavailable.push(o.id); }
            }
        }
        Ok(scene)
    }
}

#[derive(Default)]
pub struct Scene { pub groups: Vec<(Transform, Vec<Primitive>)>, pub unavailable: Vec<u64> }
/// SVG is an experimental rendering adapter, not the authoritative document format.
pub fn svg(scene: &Scene, width: u32, height: u32) -> String {
    let mut out = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\">\n");
    fn color(c: Color) -> String { format!("#{:02x}{:02x}{:02x}", c.0, c.1, c.2) }
    for (transform, primitives) in &scene.groups {
        let [a,b,c,d,e,f] = transform.0;
        let _ = writeln!(out, "<g transform=\"matrix({a} {b} {c} {d} {e} {f})\">");
        for primitive in primitives {
            match primitive {
                Primitive::Path { commands, fill, stroke } => {
                    let mut data = String::new();
                    for command in commands {
                        match *command {
                            PathCommand::Move(p) => { let _ = write!(data, "M {} {} ",p.x,p.y); }
                            PathCommand::Line(p) => { let _ = write!(data, "L {} {} ",p.x,p.y); }
                            PathCommand::Cubic(p,q,r) => { let _ = write!(data, "C {} {} {} {} {} {} ",p.x,p.y,q.x,q.y,r.x,r.y); }
                            PathCommand::Close => data.push_str("Z "),
                        }
                    }
                    let fill = fill.map(color).unwrap_or_else(|| "none".into());
                    let (stroke_color, stroke_width) = stroke.as_ref().map(|s| (color(s.color),s.width)).unwrap_or(("none".into(),0.));
                    let _ = writeln!(out, "<path d=\"{data}\" fill=\"{fill}\" stroke=\"{stroke_color}\" stroke-width=\"{stroke_width}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>");
                }
            }
        }
        out.push_str("</g>\n");
    }
    out.push_str("</svg>\n"); out
}

/// Prototype container. Snapshot blob is intentionally not a final normalized schema.
/// No plugin-specific serialization layout leaks into the container.
pub fn save(path: impl AsRef<Path>, document: &Document) -> Result<()> {
    document.validate()?;
    let mut db = rusqlite::Connection::open(path)?;
    let tx = db.transaction()?;
    tx.execute_batch("CREATE TABLE IF NOT EXISTS document (id INTEGER PRIMARY KEY CHECK(id=1), version INTEGER NOT NULL, payload BLOB NOT NULL);")?;
    let previous: Option<i64> = { use rusqlite::OptionalExtension; tx.query_row("SELECT version FROM document WHERE id=1", [], |r| r.get(0)).optional()? };
    if previous.is_some_and(|v| v != 1) { return Err("unsupported container version".into()); }
    tx.execute("INSERT INTO document (id,version,payload) VALUES (1,1,?1) ON CONFLICT(id) DO UPDATE SET payload=excluded.payload", [serde_json::to_vec(document)?])?;
    tx.commit()?; Ok(())
}
pub fn load(path: impl AsRef<Path>) -> Result<Document> {
    let db = rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let (version, payload): (i64, Vec<u8>) = db.query_row("SELECT version,payload FROM document WHERE id=1", [], |r| Ok((r.get(0)?,r.get(1)?)))?;
    if version != 1 { return Err("unsupported container version".into()); }
    let doc: Document = serde_json::from_slice(&payload)?;
    doc.validate()?; Ok(doc)
}
