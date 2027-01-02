//! What a page pattern offers. A pattern declares its settings, in the order
//! and groups it wants, and turns their values into lattices. Everything else
//! (controls, previews, undo, storage, rendering, export and snapping) is
//! shared, so a pattern never brings its own interface.
use crate::{paper::{PaperGrid, PaperPattern}, Document, PaperPaint, Parameter, ParameterKind, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::sync::OnceLock;

/// The same 96 units per inch as the Qt sheet.
pub const UNITS_PER_MM: f64 = 96. / 25.4;
const MAX_LAYERS: usize = 4;

pub struct PagePattern {
    pub id: &'static str,
    pub label: &'static str,
    pub groups: Vec<SettingGroup>,
    /// Painted in order. Tools snap to the first one.
    pub layers: fn(&PatternValues<'_>) -> Vec<PatternLayer>,
}
impl phenix_plugin::Contribution for PagePattern {
    const KIND: &'static str = "canvas.page-pattern";
    fn id(&self) -> &str { self.id }
}

/// Settings that belong together, such as those of one set of lines.
#[derive(Clone, Serialize)]
pub struct SettingGroup {
    pub label: &'static str,
    pub settings: Vec<Parameter>,
}

/// A lattice painted with the page paint setting that `paint` names.
pub struct PatternLayer {
    pub grid: PaperGrid,
    pub paint: &'static str,
}

/// Validated values, by setting.
pub struct PatternValues<'a>(&'a Value);
impl PatternValues<'_> {
    pub fn number(&self, key: &str) -> f64 { self.0[key].as_f64().unwrap_or(0.) }
    /// A lattice with the same spacing in both directions.
    pub fn lattice(&self, pattern: PaperPattern, millimetres: f64) -> PaperGrid {
        let pitch = millimetres * UNITS_PER_MM;
        PaperGrid::from_pattern(pattern, pitch, pitch).unwrap_or_default()
    }
}

/// A pattern of a plugin, as the page stores it. It survives unchanged when
/// its plugin is missing; the page then shows its built-in pattern.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StoredPattern {
    pub id: String,
    pub values: Value,
}
impl StoredPattern {
    pub(crate) fn validate(&self) -> Result<()> {
        if self.id.is_empty() || self.id.len() > 128 || !self.values.is_object() || self.values.to_string().len() > 4096 {
            return Err("invalid page pattern".into());
        }
        Ok(())
    }
}

/// One lattice, ready to paint. Without a color, it is mixed from the paper.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PaintedLayer {
    pub pattern: u32,
    pub x: f64,
    pub y: f64,
    pub rgb: Option<[u8; 3]>,
    pub contrast: f64,
}

impl PagePattern {
    pub fn settings(&self) -> impl Iterator<Item = &Parameter> { self.groups.iter().flat_map(|g| &g.settings) }

    /// Fill in defaults and refuse values that the pattern did not declare.
    pub fn resolve(&self, values: &Value) -> Result<Value> {
        crate::resolve_parameters(&self.settings().cloned().collect::<Vec<_>>(), values)
    }

    /// Keep what has the same meaning here, by key, and drop the rest.
    pub fn carry_over(&self, values: &Value) -> Value {
        Value::Object(self.settings().filter_map(|p| {
            let value = values.get(p.key)?;
            p.accepts(value).then(|| (p.key.to_string(), value.clone()))
        }).collect::<Map<_, _>>())
    }

    pub fn paint(&self, values: &Value, document: &Document) -> Vec<PaintedLayer> {
        (self.layers)(&PatternValues(values)).into_iter().take(MAX_LAYERS).map(|layer| {
            let (pattern, x, y) = layer.grid.configuration();
            let paint: Option<PaperPaint> = serde_json::from_value(values[layer.paint].clone()).ok();
            let contrast = self.settings().find(|p| p.key == layer.paint).and_then(|p| match p.kind {
                ParameterKind::PagePaint { contrast } => Some(contrast),
                _ => None,
            });
            PaintedLayer {
                pattern, x, y,
                rgb: paint.map(|p| p.resolve(document.named_palette())),
                contrast: contrast.unwrap_or(LINE_CONTRAST),
            }
        }).collect()
    }
}

/// How far automatic lines stand out from the paper.
pub const LINE_CONTRAST: f64 = 0.18;

/// Spacing between lines in millimetres, pulled lightly towards common rulings.
pub fn spacing_setting() -> Parameter {
    Parameter::number("spacing", "Spacing", 32. / UNITS_PER_MM, 3., 40., &[]).logarithmic()
        .marks(&[(5., "5"), (7., "7"), (10., "10"), (15., "15"), (20., "20")]).snap_marks()
        .unit("mm").quick("")
}

/// The patterns every build has. The page layout stores them by position.
pub fn built_in_patterns() -> &'static [PagePattern] {
    static PATTERNS: OnceLock<Vec<PagePattern>> = OnceLock::new();
    PATTERNS.get_or_init(|| {
        let paint = || Parameter::page_paint("rule", "Pattern color", LINE_CONTRAST).compact_caption("Lines", "");
        // Uneven lattices: exact sizes beside the slider that scales both.
        let side = |key, label| Parameter::number(key, label, 32. / UNITS_PER_MM, 2.2, 135.4, &[]).unit("mm").advanced();
        let one = |settings| vec![SettingGroup { label: "", settings }];
        let even = || one(vec![spacing_setting(), paint()]);
        let uneven = || one(vec![spacing_setting(), side("width", "Column width"), side("height", "Row height"), paint()]);
        // The page layout always has both sides, see `lattice_values`.
        let pattern = |id, label, groups, layers| PagePattern { id, label, groups, layers };
        macro_rules! lattice { ($kind:ident) => { |v: &PatternValues<'_>| {
            PaperGrid::from_pattern(PaperPattern::$kind, v.number("width") * UNITS_PER_MM, v.number("height") * UNITS_PER_MM)
                .into_iter().map(|grid| PatternLayer { grid, paint: "rule" }).collect()
        } } }
        vec![
            pattern("plain", "Plain", vec![], |_| vec![]),
            pattern("ruled", "Ruled", even(), lattice!(Ruled)),
            pattern("grid", "Grid", uneven(), lattice!(Grid)),
            pattern("hex", "Hex", even(), lattice!(Hex)),
            pattern("dots", "Dots", uneven(), lattice!(Dots)),
        ]
    })
}

/// A built-in lattice as setting values. Ruled lines have only a row height.
pub fn lattice_values(grid: PaperGrid) -> Value {
    let (pattern, x, y) = grid.configuration();
    let [x, y] = [x, y].map(|side| side / UNITS_PER_MM);
    json!({"spacing": if pattern == PaperPattern::Ruled as u32 { y } else { x }, "width": x, "height": y})
}

/// Apply edited settings to a lattice. Spacing scales both sides, so that an
/// uneven lattice keeps its shape.
pub fn edit_lattice(grid: PaperGrid, pattern: PaperPattern, patch: &Value) -> Option<PaperGrid> {
    let [mut x, mut y] = grid.spacing();
    let units = |key: &str| patch.get(key).and_then(Value::as_f64).map(|mm| mm * UNITS_PER_MM);
    if let Some(spacing) = units("spacing") {
        let from = if pattern == PaperPattern::Ruled { y } else { x };
        (x, y) = (x * spacing / from, y * spacing / from);
    }
    // The limits of the stored page layout.
    let [x, y] = [units("width").unwrap_or(x), units("height").unwrap_or(y)].map(|side| side.clamp(8., 512.));
    PaperGrid::from_pattern(pattern, x, y)
}

impl crate::Contributions {
    /// Every pattern on offer: the built-in ones, then those of each plugin.
    pub fn page_patterns(&self) -> impl Iterator<Item = &PagePattern> {
        built_in_patterns().iter().chain(self.page_patterns.iter().map(|p| &**p))
    }
    pub fn page_pattern(&self, id: &str) -> Option<&PagePattern> { self.page_patterns().find(|p| p.id == id) }

    /// The plugin pattern of a page with its values, if its plugin is here and
    /// still understands them.
    pub fn stored_pattern(&self, document: &Document) -> Option<(&PagePattern, Value)> {
        let stored = document.paint_catalog().page_pattern.as_ref()?;
        let pattern = self.page_patterns.iter().find(|p| p.id == stored.id)?;
        Some((pattern, pattern.resolve(&stored.values).ok()?))
    }
    pub(crate) fn capture_grid(&self, document: &Document, layout: PaperGrid) -> PaperGrid {
        let Some((pattern, values)) = self.stored_pattern(document) else { return layout };
        let Some(first) = (pattern.layers)(&PatternValues(&values)).into_iter().next() else { return layout };
        layout.extent().and_then(|extent| first.grid.within(extent)).unwrap_or(first.grid)
    }
}
