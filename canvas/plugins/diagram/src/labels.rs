use canvas_core::{Color, Point, Primitive};
use canvas_text::{plain_label, plain_label_advance};

pub fn width(text: &str, size: f64) -> f64 {
    plain_label_advance(text) * size
}

pub fn draw(text: &str, center: Point, size: f64, available: f64, color: Color) -> Option<Primitive> {
    let run = plain_label(text);
    let scale = size * (available / (run.advance * size).max(1.)).min(1.);
    let x = center.x - run.advance * scale / 2.;
    let commands = run.at(x, center.y + 0.335 * scale, scale);
    (!commands.is_empty()).then_some(Primitive::Path { commands, fill: Some(color), stroke: None })
}

#[test]
fn diagram_labels_shape_supported_glyphs_not_replacement_glyphs() {
    let paths = |label| draw(label, Point::new(0., 0.), 18., 120., Color(0, 0, 0));
    let replacement = paths("\u{fffd}");
    for label in ["π", "→", "Я", "م", "学", "校", "笔"] {
        let path = paths(label);
        assert!(path.is_some(), "{label}");
        assert_ne!(path, replacement, "{label}");
        assert_eq!(width(label,18.),plain_label(label).advance*18.);
    }
    assert_eq!(paths("Café"), paths("Cafe\u{301}"));
    assert_ne!(paths("学"), paths("校"));
    // The bounded Han subset is not a claim of full Unicode coverage.
    assert_eq!(paths("\u{10ffff}"), replacement);
}
