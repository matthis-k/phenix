//! Graph paper with fine and bold lines in two colors. This is the whole
//! plugin: it says which settings it has and which lattices they give.
use canvas_core::{paper::PaperPattern::Grid, spacing_setting, PagePattern, Parameter, PatternLayer, SettingGroup, LINE_CONTRAST};

pub struct TwoTone;

impl phenix_plugin::PluginInstance for TwoTone {
    fn contribute(&self, r: &mut phenix_plugin::Registrar) -> Result<(), phenix_plugin::Failure> {
        r.add(PagePattern {
            id: "phenix.two-tone",
            label: "Two-tone",
            groups: vec![
                SettingGroup { label: "Fine lines", settings: vec![
                    Parameter::page_paint("rule", "Color", LINE_CONTRAST).compact_caption("Fine", ""),
                    spacing_setting(),
                ] },
                SettingGroup { label: "Bold lines", settings: vec![
                    Parameter::page_paint("bold", "Color", 0.4).compact_caption("Bold", ""),
                    Parameter::number("every", "Every", 5., 2., 10., &[]).integer().unit("squares").quick(""),
                ] },
            ],
            layers: |v| {
                let fine = v.number("spacing");
                vec![
                    PatternLayer { grid: v.lattice(Grid, fine), paint: "rule" },
                    PatternLayer { grid: v.lattice(Grid, fine * v.number("every")), paint: "bold" },
                ]
            },
        })
    }
}
