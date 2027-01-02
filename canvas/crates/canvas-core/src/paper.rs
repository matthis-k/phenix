//! Canvas paper geometry. The lattice itself has no document identity.
use crate::{Point, SnapHit, SnapKind, Viewport};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u32)]
pub enum PaperPattern {
    #[default]
    Plain,
    Ruled,
    Grid,
    Hex,
    Dots,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaperSnap {
    #[default]
    Off,
    Lines,
    Points,
    Both,
}

impl PaperSnap {
    pub fn from_key(key: &str) -> Self {
        match key {
            "lines" => Self::Lines,
            "points" => Self::Points,
            "both" => Self::Both,
            _ => Self::Off,
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Lines => "lines",
            Self::Points => "points",
            Self::Both => "both",
        }
    }
}

impl PaperPattern {
    pub fn available_snaps(self) -> &'static [PaperSnap] {
        use PaperSnap::*;
        match self {
            Self::Plain => &[Off],
            Self::Ruled => &[Off, Lines],
            Self::Dots => &[Off, Points],
            Self::Grid | Self::Hex => &[Off, Lines, Points, Both],
        }
    }

    pub fn available_snap(self, mode: PaperSnap) -> PaperSnap {
        if self.available_snaps().contains(&mode) {
            return mode;
        }
        match (self, mode) {
            (Self::Ruled, PaperSnap::Both) => PaperSnap::Lines,
            (Self::Dots, PaperSnap::Both) => PaperSnap::Points,
            _ => PaperSnap::Off,
        }
    }
}

/// Far beyond the settings on offer, so that a pattern can combine a lattice
/// with a multiple of it.
const MAX_PITCH: f64 = 8192.;

#[derive(Clone, Copy, Debug)]
pub struct PaperGrid {
    pub pattern: PaperPattern,
    x: f64,
    y: f64,
    extent: Option<[f64; 2]>,
}

#[derive(Clone, Copy)]
pub enum PaperMark {
    Line(Point, Point),
    Dot(Point),
}

impl Default for PaperGrid {
    fn default() -> Self {
        Self::new(0, 32., 32.).unwrap()
    }
}

impl PaperGrid {
    pub fn new(pattern: u32, x: f64, y: f64) -> Option<Self> {
        let pattern = match pattern {
            0 => PaperPattern::Plain,
            1 => PaperPattern::Ruled,
            2 => PaperPattern::Grid,
            3 => PaperPattern::Hex,
            4 => PaperPattern::Dots,
            _ => return None,
        };
        Self::from_pattern(pattern, x, y)
    }

    pub fn from_pattern(pattern: PaperPattern, x: f64, y: f64) -> Option<Self> {
        (x.is_finite() && y.is_finite()).then(|| Self {
            pattern,
            x: x.clamp(8., MAX_PITCH),
            y: y.clamp(8., MAX_PITCH),
            extent: None,
        })
    }

    /// Optional paper edge in document coordinates, starting at (0, 0).
    /// Kept separate from pitch/pattern: the same lattice spans infinite pages.
    pub fn within(mut self, extent: [f64; 2]) -> Option<Self> {
        if extent.iter().any(|side| !side.is_finite() || *side <= 0.) {
            return None;
        }
        self.extent = Some(extent);
        Some(self)
    }

    pub(crate) fn extent(self) -> Option<[f64; 2]> { self.extent }

    fn contains(self, point: Point) -> bool {
        self.extent.is_none_or(|[width, height]| {
            point.x >= 0. && point.y >= 0. && point.x <= width && point.y <= height
        })
    }

    pub fn configuration(self)->(u32,f64,f64){(self.pattern as u32,self.x,self.y)}
    pub fn spacing(self) -> [f64; 2] {
        [self.x, self.y]
    }

    fn hex_geometry(self) -> (f64, f64, f64) {
        let b = self.x * 3f64.sqrt() / 2.;
        (b, 1.5 * self.x, 2. * b)
    }

    fn hex_edges(self, col: f64, row: f64) -> [Point; 4] {
        let (b, dx, dy) = self.hex_geometry();
        let x = col * dx;
        let y = row * dy + if col.rem_euclid(2.) >= 1. { b } else { 0. };
        [
            Point::new(x - self.x / 2., y + b),
            Point::new(x + self.x / 2., y + b),
            Point::new(x + self.x, y),
            Point::new(x + self.x / 2., y - b),
        ]
    }

    fn legible(self, scale: f64) -> bool {
        let minimum = match self.pattern {
            PaperPattern::Dots | PaperPattern::Hex => 10.,
            _ => 5.,
        };
        scale.is_finite()
            && scale > 0.
            && (self.pattern == PaperPattern::Ruled || self.x * scale >= minimum)
            && (self.pattern == PaperPattern::Hex || self.y * scale >= minimum)
    }

    /// The same analytic lattice as the backdrop, only a bounded neighborhood.
    pub fn nearby(self, q: Point, tolerance: f64, scale: f64, mode: PaperSnap) -> Option<SnapHit> {
        let mode = self.pattern.available_snap(mode);
        if mode == PaperSnap::Off
            || !self.legible(scale)
            || !self.contains(q)
            || !q.x.is_finite()
            || !q.y.is_finite()
            || !tolerance.is_finite()
            || tolerance <= 0.
        {
            return None;
        }
        let nearest = |coordinate: f64, pitch: f64, axis: usize| {
            let index = (coordinate / pitch).round();
            self.extent.map_or(index, |size| index.min((size[axis] / pitch).floor())) * pitch
        };
        let mut point = None;
        let mut line = None;
        let dist = |p: Point| (q.x - p.x).hypot(q.y - p.y);
        let nearer = |current: &mut Option<Point>, p| {
            if self.contains(p) && current.is_none_or(|old| dist(p) < dist(old)) {
                *current = Some(p);
            }
        };
        match self.pattern {
            PaperPattern::Plain => return None,
            PaperPattern::Ruled => line = Some(Point::new(q.x, nearest(q.y, self.y, 1))),
            PaperPattern::Grid | PaperPattern::Dots => {
                let x = nearest(q.x, self.x, 0);
                let y = nearest(q.y, self.y, 1);
                point = Some(Point::new(x, y));
                if self.pattern == PaperPattern::Grid {
                    nearer(&mut line, Point::new(q.x, y));
                    nearer(&mut line, Point::new(x, q.y));
                }
            }
            PaperPattern::Hex => {
                let (_, dx, dy) = self.hex_geometry();
                let (col, row) = ((q.x / dx).floor(), (q.y / dy).floor());
                for i in -1..=1 {
                    for j in -1..=1 {
                        let vertices = self.hex_edges(col + f64::from(i), row + f64::from(j));
                        if mode != PaperSnap::Lines {
                            for vertex in vertices {
                                nearer(&mut point, vertex);
                            }
                        }
                        if mode != PaperSnap::Points {
                            for pair in vertices.windows(2) {
                                let (a, b) = (pair[0], pair[1]);
                                let edge = b - a;
                                let length = edge.hypot2();
                                if length > 0. {
                                    let t = ((q - a).dot(edge) / length).clamp(0., 1.);
                                    nearer(&mut line, a + edge * t);
                                }
                            }
                        }
                    }
                }
            }
        }
        let hit = |candidate: Option<Point>, kind, radius| {
            candidate.and_then(|point| {
                let distance = dist(point);
                (distance <= radius).then_some(SnapHit {
                    point,
                    distance,
                    kind,
                })
            })
        };
        match mode {
            PaperSnap::Off => None,
            PaperSnap::Lines => hit(line, SnapKind::Curve, tolerance),
            PaperSnap::Points => hit(point, SnapKind::Anchor, tolerance),
            // Intersections win only within a small screen-space radius, so
            // the rest of the line remains an ordinary projection.
            PaperSnap::Both => hit(point, SnapKind::Anchor, tolerance.min(3. / scale))
                .or_else(|| hit(line, SnapKind::Curve, tolerance)),
        }
    }

    fn span(self, bounds: [f64; 4], scale: f64) -> Option<([f64; 4], usize, usize)> {
        if self.pattern == PaperPattern::Plain || !self.legible(scale) {
            return None;
        }
        let [left, top, right, bottom] = bounds;
        let bounds = [
            left - 2. * self.x,
            top - 2. * self.y,
            right + 2. * self.x,
            bottom + 2. * self.y,
        ];
        let [left, top, right, bottom] = bounds;
        let (width, height) = (right - left, bottom - top);
        if !bounds.into_iter().all(f64::is_finite) || width <= 0. || height <= 0. {
            return None;
        }
        let (_, dx, dy) = self.hex_geometry();
        let (pitch_x, pitch_y) = if self.pattern == PaperPattern::Hex {
            (dx, dy)
        } else {
            (self.x, self.y)
        };
        let count = |extent: f64, pitch: f64| ((extent / pitch).ceil() + 1.) as usize;
        let (nx, ny) = (count(width, pitch_x), count(height, pitch_y));
        if ny > 2048 || (self.pattern != PaperPattern::Ruled && nx > 2048) {
            return None;
        }
        if (self.pattern == PaperPattern::Dots && nx * ny > 180_000)
            || (self.pattern == PaperPattern::Hex && nx * ny > 60_000)
        {
            return None;
        }
        Some((bounds, nx, ny))
    }

    /// The backdrop and input must hide the same excessively dense patterns.
    pub(crate) fn visible_in(self, view: Viewport, extent: [f64; 2]) -> bool {
        self.span(view.document_bounds(extent), view.scale)
            .is_some()
    }

    /// Enumerate a bounded, padded world-space viewport for either renderer.
    pub fn marks(self, bounds: [f64; 4], scale: f64, mut visit: impl FnMut(PaperMark)) {
        let Some(([left, top, right, bottom], nx, ny)) = self.span(bounds, scale) else {
            return;
        };
        let (x0, y0) = (
            (left / self.x).floor() * self.x,
            (top / self.y).floor() * self.y,
        );
        match self.pattern {
            PaperPattern::Plain => {}
            PaperPattern::Ruled | PaperPattern::Grid => {
                for j in 0..ny {
                    let y = y0 + j as f64 * self.y;
                    visit(PaperMark::Line(Point::new(left, y), Point::new(right, y)));
                }
                if self.pattern == PaperPattern::Grid {
                    for i in 0..nx {
                        let x = x0 + i as f64 * self.x;
                        visit(PaperMark::Line(Point::new(x, top), Point::new(x, bottom)));
                    }
                }
            }
            PaperPattern::Dots => {
                for j in 0..ny {
                    for i in 0..nx {
                        visit(PaperMark::Dot(Point::new(
                            x0 + i as f64 * self.x,
                            y0 + j as f64 * self.y,
                        )));
                    }
                }
            }
            PaperPattern::Hex => {
                let (_, dx, dy) = self.hex_geometry();
                let (col, row) = ((left / dx).floor(), (top / dy).floor());
                for i in 0..nx {
                    for j in 0..ny {
                        let vertices = self.hex_edges(col + i as f64, row + j as f64);
                        for pair in vertices.windows(2) {
                            visit(PaperMark::Line(pair[0], pair[1]));
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sized_sheets_never_snap_to_hidden_marks() {
        let q = Point::new(95., 64.);
        let infinite = PaperGrid::new(4, 32., 32.).unwrap();
        let finite = infinite.within([95.5, 120.]).unwrap();
        assert_eq!(infinite.nearby(q, 4., 1., PaperSnap::Points).unwrap().point, Point::new(96., 64.));
        assert!(finite.nearby(q, 4., 1., PaperSnap::Points).is_none());
        assert_eq!(finite.nearby(Point::new(63., 65.), 4., 1., PaperSnap::Points).unwrap().point, Point::new(64., 64.));
        assert!(finite.nearby(Point::new(-1., 64.), 4., 1., PaperSnap::Points).is_none());
    }

    #[test]
    fn paper_targets_match_visible_lattice_and_keep_their_kind() {
        let ruled = PaperGrid::new(1, 32., 24.).unwrap();
        let hit = ruled
            .nearby(Point::new(17., -23.), 2., 1., PaperSnap::Lines)
            .unwrap();
        assert_eq!(
            (hit.kind, hit.point),
            (SnapKind::Curve, Point::new(17., -24.))
        );
        assert!(ruled
            .nearby(Point::new(17., -20.), 2., 1., PaperSnap::Lines)
            .is_none());
        for pattern in [2, 4] {
            let grid = PaperGrid::new(pattern, 40., 28.).unwrap();
            let hit = grid
                .nearby(Point::new(-38., 27.), 3., 1., PaperSnap::Points)
                .unwrap();
            assert_eq!(
                (hit.kind, hit.point),
                (SnapKind::Anchor, Point::new(-40., 28.))
            );
            assert!(grid
                .nearby(Point::new(20., 27.), 3., 1., PaperSnap::Points)
                .is_none());
            assert!(grid
                .nearby(Point::new(-38., 27.), 3., 0.1, PaperSnap::Points)
                .is_none());
        }
        let hex = PaperGrid::new(3, 24., 32.).unwrap();
        let mut count = 0;
        hex.marks([-160., -190., 160., 190.], 1., |mark| {
            let PaperMark::Line(a, b) = mark else {
                panic!("hex does not have dots")
            };
            for p in [a, b] {
                let hit = hex.nearby(p, 0.01, 1., PaperSnap::Points).unwrap();
                assert_eq!(hit.kind, SnapKind::Anchor);
                assert!(hit.distance < 1e-8);
                count += 1;
            }
        });
        assert!(count > 50);
        assert!(hex.visible_in(Viewport::default(), [800., 600.]));
        assert!(!hex.visible_in(Viewport::default(), [40000., 40000.]));
        hex.marks([0., 0., 40000., 40000.], 1., |_| {
            panic!("over-budget paper is hidden")
        });
        let grid = PaperGrid::new(2, 32., 32.).unwrap();
        let near_corner = Point::new(33., 34.);
        let mid_edge = Point::new(46., 34.);
        assert_eq!(
            grid.nearby(near_corner, 8., 1., PaperSnap::Lines)
                .unwrap()
                .kind,
            SnapKind::Curve
        );
        assert_eq!(
            grid.nearby(near_corner, 8., 1., PaperSnap::Both)
                .unwrap()
                .kind,
            SnapKind::Anchor
        );
        assert_eq!(
            grid.nearby(mid_edge, 8., 1., PaperSnap::Both)
                .unwrap()
                .point,
            Point::new(46., 32.)
        );
        assert!(grid.nearby(mid_edge, 8., 1., PaperSnap::Points).is_none());
        let mark = hex.hex_edges(-3., -4.);
        let middle = mark[0].lerp(mark[1], 0.5);
        assert_eq!(
            hex.nearby(middle, 3., 1., PaperSnap::Lines).unwrap().kind,
            SnapKind::Curve
        );
        assert!(hex.nearby(middle, 3., 1., PaperSnap::Points).is_none());
        assert_eq!(
            ruled.pattern.available_snaps(),
            &[PaperSnap::Off, PaperSnap::Lines]
        );
        assert_eq!(
            PaperPattern::Dots.available_snaps(),
            &[PaperSnap::Off, PaperSnap::Points]
        );
        assert!(ruled
            .nearby(Point::new(17., -24.), 5., 1., PaperSnap::Points)
            .is_none());
        assert!(PaperGrid::new(4, 32., 32.)
            .unwrap()
            .nearby(Point::new(0., 0.), 5., 1., PaperSnap::Lines)
            .is_none());
    }
}
