//! Shared, screen-sized decoration for construction geometry.
//! Presentation never changes hit targets, relationships, or authored paint.
use crate::{Color, Document, PathCommand, Point, Primitive, SnapHit, SnapKind, Stroke, Viewport};
use PathCommand::{Line, Move};

#[derive(Clone, Copy)]
pub(crate) struct ConstructionInk {
    pub paper: Color,
    pub blue: Color,
    pub linked: Color,
}

impl ConstructionInk {
    pub fn from_document(document: &Document, fallback: Color) -> Self {
        let Color(r,g,b) = fallback;
        let [r, g, b] = document.paint_catalog().paper.as_ref()
            .map_or([r,g,b], |paper| paper.resolve(document.named_palette()));
        Self::new(Color(r, g, b))
    }

    pub(crate) fn new(paper: Color) -> Self {
        // Pick the member of the blue pair with stronger contrast.
        let luminance = |Color(r, g, b)| {
            let linear = |c| {
                let v = f64::from(c) / 255.;
                if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
        };
        let l = luminance(paper);
        let dark = Color(28, 73, 165);
        let light = Color(163, 203, 255);
        let contrast = |color| {
            let k = luminance(color);
            (k.max(l) + 0.05) / (k.min(l) + 0.05)
        };
        let blue = if contrast(dark) >= contrast(light) { dark } else { light };
        let blue = if contrast(blue) >= 3. { blue } else {
            // Keep a blue tint even against mid-tone custom paper.
            let deep = Color(9,24,65);
            let pale = Color(232,242,255);
            if contrast(deep)>=contrast(pale){deep}else{pale}
        };
        // Warm guidance is deliberately distinct from blue selection.
        let amber = Color(148, 77, 32);
        let gold = Color(255, 202, 117);
        let linked = if contrast(amber) >= contrast(gold) { amber } else { gold };
        let linked = if contrast(linked) >= 3. { linked } else {
            let deep = Color(63, 26, 7);
            let pale = Color(255, 232, 179);
            if contrast(deep) >= contrast(pale) { deep } else { pale }
        };
        Self { paper, blue, linked }
    }

    pub fn point(self, p: Point, view: Viewport, crossing: bool, out: &mut Vec<Primitive>) {
        let r = 5. / view.scale;
        out.push(Primitive::Path { commands: ring(p, r), fill: Some(self.blue), stroke: None });
        if crossing {
            // Paint the paper color, not transparent cuts: guide lines must
            // not show through and make the crossing unreadable.
            out.push(stroke(cross(p, 0.39*r), self.paper, 1.45/view.scale));
        }
    }

    pub fn snap(self, hit: SnapHit, view: Viewport, saved: Option<bool>, out: &mut Vec<Primitive>) {
        let r = 8. / view.scale;
        let p = hit.point;
        let at = |x, y| Point::new(p.x+x*r, p.y+y*r);
        let commands = match (hit.kind, saved) {
            (_, Some(_)) | (SnapKind::Curve, None) => ring(p, r),
            (SnapKind::Anchor, None) => vec![Move(at(0.,-1.)), Line(at(1.,0.)), Line(at(0.,1.)), Line(at(-1.,0.)), PathCommand::Close],
            (SnapKind::Intersection, None) => cross(p, r*0.8),
        };
        out.push(stroke(commands.clone(), self.paper, 4.5/view.scale));
        out.push(stroke(commands, self.blue, 2./view.scale));
        if let Some(crossing) = saved { self.point(p, view, crossing, out); }
    }

    pub fn selection_ring(self, p: Point, view: Viewport, out: &mut Vec<Primitive>) {
        let path = ring(p, 8. / view.scale);
        out.push(stroke(path.clone(), self.paper, 3. / view.scale));
        out.push(stroke(path, self.blue, 1.25 / view.scale));
    }

    pub fn link_ring(self, p: Point, view: Viewport, out: &mut Vec<Primitive>) {
        out.push(stroke(ring(p, 7. / view.scale), self.linked, 1.5 / view.scale));
    }

    pub fn slide(self, p: Point, tangent: kurbo::Vec2, view: Viewport, out: &mut Vec<Primitive>) {
        let at = |a, b| Point::new(p.x+(a*tangent.x-b*tangent.y)/view.scale,
                                     p.y+(a*tangent.y+b*tangent.x)/view.scale);
        let commands = [-1.,1.].into_iter().flat_map(|s|
            [Move(at(14.*s,4.)), Line(at(19.*s,0.)), Line(at(14.*s,-4.))]).collect();
        out.push(stroke(commands, self.blue, 1.8/view.scale));
    }
}

/// Indicate a guide continues beyond the shown part, without adding a handle.
pub(crate) fn extension_arrow(from:Point, end:Point, view:Viewport)->Vec<PathCommand> {
    let len=(end.x-from.x).hypot(end.y-from.y);
    if len*view.scale < 48. { return vec![]; }
    let (u,v)=((end.x-from.x)/len,(end.y-from.y)/len);
    let at=|back:f64,side:f64|Point::new(end.x-(u*back+v*side)/view.scale,end.y-(v*back-u*side)/view.scale);
    vec![Move(at(22.,4.)),Line(at(15.,0.)),Line(at(22.,-4.))]
}

pub(crate) fn invalid_edges(points:&[Point],view:Viewport,out:&mut Vec<Primitive>){
    let mut commands=Vec::new();
    for pair in points.windows(2){
        let [a,b]=[pair[0],pair[1]];
        let len=(b.x-a.x).hypot(b.y-a.y)*view.scale;
        if !len.is_finite()||len<1.{continue;}
        let n=(len/7.).ceil().clamp(1.,1024.) as usize;
        let at=|i:usize|{
            let k=i as f64/n as f64;
            Point::new(a.x+(b.x-a.x)*k,a.y+(b.y-a.y)*k)
        };
        for i in (0..n).step_by(2){commands.extend([Move(at(i)),Line(at(i+1))]);}
    }
    if !commands.is_empty(){out.push(stroke(commands,Color(178,45,38),1.6/view.scale));}
}

pub(crate) fn ring(p: Point, r: f64) -> Vec<PathCommand> {
    let a = |x, y| Point::new(p.x+x*r, p.y+y*r);
    let k = 0.5522847498307936;
    use PathCommand::Cubic;
    vec![Move(a(0.,-1.)), Cubic(a(k,-1.),a(1.,-k),a(1.,0.)),
         Cubic(a(1.,k),a(k,1.),a(0.,1.)), Cubic(a(-k,1.),a(-1.,k),a(-1.,0.)),
         Cubic(a(-1.,-k),a(-k,-1.),a(0.,-1.)), PathCommand::Close]
}

fn cross(p: Point, r: f64) -> Vec<PathCommand> {
    vec![Move(Point::new(p.x-r,p.y-r)), Line(Point::new(p.x+r,p.y+r)),
         Move(Point::new(p.x-r,p.y+r)), Line(Point::new(p.x+r,p.y-r))]
}

fn stroke(commands: Vec<PathCommand>, color: Color, width: f64) -> Primitive {
    Primitive::Path { commands, fill: None, stroke: Some(Stroke { color, width, opacity: 1. }) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn crossing_keeps_its_blue_silhouette_and_uses_the_paper_for_the_inset() {
        for paper in [Color(245,248,255), Color(22,33,56)] {
            let style = ConstructionInk::new(paper);
            let mut plain = Vec::new();
            let mut crossing = Vec::new();
            let p = Point::new(40., 70.);
            let view = Viewport { scale: 0.25, ..Default::default() };
            style.point(p, view, false, &mut plain);
            style.point(p, view, true, &mut crossing);
            assert_eq!(plain.len(), 1);
            assert_eq!(crossing.len(), 2);
            let Primitive::Path { commands: a, fill, .. } = &plain[0] else { panic!() };
            let Primitive::Path { commands: b, .. } = &crossing[0] else { panic!() };
            assert_eq!(format!("{a:?}"), format!("{b:?}"));
            assert!(matches!(a[0], Move(Point { x: 40., y: 50. })));
            assert_eq!(*fill, Some(style.blue));
            let Primitive::Path { commands, stroke: Some(line), .. } = &crossing[1] else { panic!() };
            assert_eq!(line.color, paper);
            for command in commands {
                let (Move(c) | Line(c)) = command else { panic!() };
                assert!((c.x-p.x).hypot(c.y-p.y)+line.width/2. < 5./view.scale);
            }
        }
    }
}
