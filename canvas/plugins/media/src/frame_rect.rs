//! Shared geometry for placed media widgets. Static images retain their
//! separate aspect-ratio-preserving resize policy.
use canvas_core::{CanvasControl, Color, PathCommand, Point, Primitive, Result, Stroke};

pub fn validate([x, y, w, h]: [f64; 4]) -> Result<()> {
    if ![x, y, x + w, y + h].iter().all(|v| v.is_finite())
        || x + w <= x || y + h <= y
        || !(1. ..=1_000_000.).contains(&w)
        || !(1. ..=1_000_000.).contains(&h)
    {
        return Err("invalid media frame bounds".into());
    }
    Ok(())
}

pub fn handles([x, y, w, h]: [f64; 4]) -> Vec<CanvasControl> {
    vec![
        CanvasControl::handle("nw", Point::new(x, y)),
        CanvasControl::handle("ne", Point::new(x + w, y)),
        CanvasControl::handle("sw", Point::new(x, y + h)),
        CanvasControl::handle("se", Point::new(x + w, y + h)),
    ]
}

pub fn resized([x, y, w, h]: [f64; 4], key: &str, at: Point) -> Result<[f64; 4]> {
    if !at.x.is_finite() || !at.y.is_finite() {
        return Err("invalid media frame handle position".into());
    }
    let (left, top) = match key {
        "nw" => (true, true), "ne" => (false, true),
        "sw" => (true, false), "se" => (false, false),
        _ => return Err("unknown media frame handle".into()),
    };
    let (opposite_x, opposite_y) = (if left { x + w } else { x }, if top { y + h } else { y });
    let (x0, x1) = if left { (at.x.min(opposite_x - 1.), opposite_x) } else { (opposite_x, at.x.max(opposite_x + 1.)) };
    let (y0, y1) = if top { (at.y.min(opposite_y - 1.), opposite_y) } else { (opposite_y, at.y.max(opposite_y + 1.)) };
    let rect = [x0, y0, x1 - x0, y1 - y0];
    validate(rect)?;
    Ok(rect)
}

pub fn paper([x, y, w, h]: [f64; 4], fill: Color) -> Primitive {
    Primitive::Path {
        commands: vec![
            PathCommand::Move(Point::new(x, y)), PathCommand::Line(Point::new(x + w, y)),
            PathCommand::Line(Point::new(x + w, y + h)), PathCommand::Line(Point::new(x, y + h)),
            PathCommand::Close,
        ],
        fill: Some(fill),
        stroke: Some(Stroke { color: Color(125, 131, 146), width: 1., opacity: 1. }),
    }
}
