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
    fn has(&self, key: &str) -> bool { self.0.get(key).is_some() }
    pub fn number(&self, key: &str) -> f64 { self.0[key].as_f64().unwrap_or(0.) }
    /// A lattice with the same spacing in both directions.
    pub fn lattice(&self, pattern: PaperPattern, millimetres: f64) -> PaperGrid {
        let pitch = millimetres * UNITS_PER_MM;
        PaperGrid::from_pattern(pattern, pitch, pitch).unwrap_or_default()
    }
}

/// A pattern as the page stores it. It survives unchanged when its plugin is
/// missing; the page then shows the pattern of its layout. A page that never
/// had a plugin's pattern has only its layout.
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
        let mut values = crate::resolve_parameters(&self.settings().cloned().collect::<Vec<_>>(), values)?;
        // 5 and 5.0 are the same setting, and no edit.
        for value in values.as_object_mut().into_iter().flat_map(|all| all.values_mut()) {
            if let Some(number) = value.as_f64() { *value = json!(number); }
        }
        Ok(values)
    }

    /// Take values over from another pattern or from another version of this
    /// one: keep what has the same meaning here, by key, move numbers into
    /// the limits and use the default for the rest.
    pub fn fit(&self, values: &Value) -> Value {
        Value::Object(self.settings().map(|p| {
            let nearest = values.get(p.key).map(|value| match (&p.kind, value.as_f64()) {
                (ParameterKind::Number { min, max, .. }, Some(n)) => json!(n.clamp(*min, *max)),
                _ => value.clone(),
            });
            (p.key.to_string(), nearest.filter(|value| p.accepts(value)).unwrap_or_else(|| p.default.clone()))
        }).collect::<Map<_, _>>())
    }

    /// Refuse what the shared interface could not show.
    pub(crate) fn validate(&self) -> Result<()> {
        let values = self.resolve(&Value::Null)?;
        for p in self.settings() {
            if !matches!(p.kind, ParameterKind::Number { .. } | ParameterKind::PagePaint { .. } | ParameterKind::Choice { .. }) ||
                p.visible_when.is_some()
            {
                return Err(format!("page pattern {} has an unsupported setting {}", self.id, p.key).into());
            }
        }
        let layers = (self.layers)(&PatternValues(&values));
        if layers.len() > MAX_LAYERS { return Err(format!("page pattern {} has too many layers", self.id).into()); }
        for layer in layers {
            if !self.settings().any(|p| p.key == layer.paint && matches!(p.kind, ParameterKind::PagePaint { .. })) {
                return Err(format!("page pattern {} paints with an undeclared setting {}", self.id, layer.paint).into());
            }
        }
        Ok(())
    }

    /// The lattice that tools snap to.
    pub fn first_lattice(&self, values: &Value) -> Option<PaperGrid> {
        (self.layers)(&PatternValues(values)).into_iter().next().map(|layer| layer.grid)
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

/// The limits of the stored page layout, in canvas units.
const MIN_SIDE: f64 = 8.;
const MAX_SIDE: f64 = 512.;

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
        let side = |key, label| Parameter::number(key, label, 32. / UNITS_PER_MM, MIN_SIDE / UNITS_PER_MM, MAX_SIDE / UNITS_PER_MM, &[]).unit("mm").advanced();
        let one = |settings| vec![SettingGroup { label: "", settings }];
        let even = || one(vec![spacing_setting(), paint()]);
        let uneven = || one(vec![spacing_setting(), side("width", "Column width"), side("height", "Row height"), paint()]);
        // The page layout always has both sides, see `lattice_values`. Even
        // lattices otherwise have only their spacing.
        let pattern = |id, label, groups, layers| PagePattern { id, label, groups, layers };
        macro_rules! lattice { ($kind:ident) => { |v: &PatternValues<'_>| {
            let side = |key| v.number(if v.has(key) { key } else { "spacing" }) * UNITS_PER_MM;
            PaperGrid::from_pattern(PaperPattern::$kind, side("width"), side("height"))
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
    let [x, y] = [units("width").unwrap_or(x), units("height").unwrap_or(y)]
        // Millimetres must not turn 24 units into 23.999999999999996.
        .map(|side| ((side * 1e10).round() / 1e10).clamp(MIN_SIDE, MAX_SIDE));
    PaperGrid::from_pattern(pattern, x, y)
}

impl crate::Contributions {
    /// Every pattern on offer: the built-in ones, then those of each plugin.
    pub fn page_patterns(&self) -> impl Iterator<Item = &PagePattern> {
        built_in_patterns().iter().chain(self.page_patterns.iter().map(|p| &**p))
    }
    pub fn page_pattern(&self, id: &str) -> Option<&PagePattern> { self.page_patterns().find(|p| p.id == id) }

    /// The stored pattern of a page with its values, if its plugin is here.
    /// Values of another version of the plugin are fitted one by one.
    pub fn stored_pattern(&self, document: &Document) -> Option<(&PagePattern, Value)> {
        let stored = document.paint_catalog().page_pattern.as_ref()?;
        let pattern = self.page_pattern(&stored.id)?;
        Some((pattern, pattern.resolve(&pattern.fit(&stored.values)).ok()?))
    }
    pub(crate) fn capture_grid(&self, document: &Document, layout: PaperGrid) -> PaperGrid {
        let Some((pattern, values)) = self.stored_pattern(document) else { return layout };
        let [x, y] = layout.spacing();
        // Without lines there is nothing to snap to, whatever the layout has.
        let Some(grid) = pattern.first_lattice(&values).or_else(|| PaperGrid::from_pattern(PaperPattern::Plain, x, y))
            else { return layout };
        layout.extent().and_then(|extent| grid.within(extent)).unwrap_or(grid)
    }
}
