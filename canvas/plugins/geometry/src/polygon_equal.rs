use canvas_core::Point;
use kurbo::Vec2;

const TOLERANCE: f64 = 1e-8;

struct Support {
    anchor: Point,
    direction: Vec2,
}

pub(crate) fn valid(points: &[Point]) -> bool {
    supports(points).is_some()
}

pub(crate) fn edit_vertex(points: &[Point], i: usize, target: Point) -> Option<Vec<Point>> {
    let mut lines = supports(points)?;
    let len = lines.len();
    let previous = if i == 0 { len - 1 } else { i - 1 };
    lines.get_mut(i)?.anchor = target;
    lines[previous].anchor = target;
    let mut result = points.to_vec();
    let next = (i + 1) % len;
    result[previous] = intersection(&lines[(previous + len - 1) % len], &lines[previous]);
    result[i] = target;
    result[next] = intersection(&lines[i], &lines[next]);
    validate_edit(result, &lines)
}

pub(crate) fn edit_edge(points: &[Point], i: usize, target: Point) -> Option<Vec<Point>> {
    let mut lines = supports(points)?;
    let len = lines.len();
    let line = lines.get_mut(i)?;
    // An along-edge displacement of the pointer does not move the supporting line.
    let normal = Vec2::new(-line.direction.y, line.direction.x);
    line.anchor += normal * (target - line.anchor).dot(normal);
    let next = (i + 1) % len;
    let mut result = points.to_vec();
    result[i] = intersection(&lines[(i + len - 1) % len], &lines[i]);
    result[next] = intersection(&lines[i], &lines[next]);
    validate_edit(result, &lines)
}

fn intersection(a: &Support, b: &Support) -> Point {
    a.anchor
        + a.direction
            * ((b.anchor - a.anchor).cross(b.direction) / a.direction.cross(b.direction))
}

fn supports(points: &[Point]) -> Option<Vec<Support>> {
    let len = points.len();
    if len < 3 {
        return None;
    }
    let edges: Vec<_> = (0..len)
        .map(|i| points[(i + 1) % len] - points[i])
        .collect();
    let lengths: Vec<_> = edges.iter().map(|edge| edge.hypot()).collect();
    let scale = lengths.iter().copied().fold(0., f64::max);
    if lengths
        .iter()
        .any(|length| !length.is_finite() || *length <= scale * TOLERANCE)
    {
        return None;
    }
    let directions: Vec<_> = edges
        .into_iter()
        .zip(lengths)
        .map(|(edge, length)| Vec2::new(edge.x / length, edge.y / length))
        .collect();
    let (sin, cos) = (std::f64::consts::TAU / len as f64).sin_cos();
    let winding = directions[0].cross(directions[1]).signum();
    let lines: Vec<_> = points
        .iter()
        .copied()
        .zip(directions)
        .map(|(anchor, direction)| Support { anchor, direction })
        .collect();
    for (i, line) in lines.iter().enumerate() {
        let next = lines[(i + 1) % len].direction;
        if (line.direction.dot(next) - cos).abs() > TOLERANCE
            || (line.direction.cross(next) - winding * sin).abs() > TOLERANCE
        {
            return None;
        }
        // Every other vertex must be on the interior side of this edge.
        for (j, point) in points.iter().enumerate() {
            if j != i && j != (i + 1) % len {
                let relative = *point - line.anchor;
                let normalized = Vec2::new(relative.x / scale, relative.y / scale);
                let side = winding * line.direction.cross(normalized);
                if !side.is_finite() || side <= 0. {
                    return None;
                }
            }
        }
    }
    Some(lines)
}

fn validate_edit(result: Vec<Point>, old_lines: &[Support]) -> Option<Vec<Point>> {
    let new_lines = supports(&result)?;
    // Passing completely through the polygon can turn every support into its reverse.
    new_lines
        .iter()
        .zip(old_lines)
        .all(|(new, old)| new.direction.dot(old.direction) > 1. - TOLERANCE)
        .then_some(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn regular(n: usize) -> Vec<Point> {
        (0..n)
            .map(|i| {
                let angle = 0.47 + std::f64::consts::TAU * i as f64 / n as f64;
                Point::new(100. + 20. * angle.cos(), 200. + 20. * angle.sin())
            })
            .collect()
    }

    #[test]
    fn vertex_edits_preserve_angles_in_both_windings() {
        let mut points = regular(5);
        for _ in 0..2 {
            let target = points[0] + Vec2::new(-1., 3.);
            let edited = edit_vertex(&points, 0, target).unwrap();
            assert_eq!(edited[0], target);
            assert_eq!(edited[2..4], points[2..4]);
            assert!(valid(&edited));
            let lengths: Vec<_> = (0..5)
                .map(|i| (edited[(i + 1) % 5] - edited[i]).hypot())
                .collect();
            assert!((lengths[0] - lengths[2]).abs() > 0.1);
            points.reverse();
        }
    }

    #[test]
    fn edge_edits_slide_the_support_and_ignore_along_edge_movement() {
        let points = regular(6);
        let edge = points[4] - points[3];
        let normal = Vec2::new(edge.y, -edge.x) * (3. / edge.hypot());
        let target = points[3] + normal + edge * 10.;
        let edited = edit_edge(&points, 3, target).unwrap();
        assert_eq!(edited[..3], points[..3]);
        assert_eq!(edited[5], points[5]);
        assert!((edited[4] - edited[3]).cross(edge).abs() < 1e-8);
        assert!((edited[3] - points[3] - normal).dot(normal).abs() < 1e-8);
        assert!(valid(&edited));
    }

    #[test]
    fn crossed_collapsed_and_inverted_shapes_are_rejected() {
        let points = vec![
            Point::new(0., 0.),
            Point::new(10., 0.),
            Point::new(10., 5.),
            Point::new(0., 5.),
        ];
        assert!(valid(&points));
        assert!(edit_edge(&points, 2, Point::new(0., 0.)).is_none());
        assert!(edit_edge(&points, 2, Point::new(0., -10.)).is_none());
        assert!(edit_vertex(&points, 2, Point::new(-2., -2.)).is_none());
        assert!(edit_vertex(&points, 2, Point::new(f64::NAN, 1.)).is_none());
        let crossed: Vec<_> = [0, 2, 1, 3].into_iter().map(|i| points[i]).collect();
        assert!(!valid(&crossed));
        let pentagon = regular(5);
        let star: Vec<_> = [0, 2, 4, 1, 3].into_iter().map(|i| pentagon[i]).collect();
        assert!(!valid(&star));
    }
}
