use canvas_core::{
    CanvasControl, Color, Curve, GeometryProperty, GeometryProvider, ObjectContribution,
    ObjectType, PathCommand, PayloadEditing, Point, Primitive, Projection, PropertyChange,
    PropertySubject, Result, Stroke, Transform,
    kurbo::{CubicBez, ParamCurve, Vec2},
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

const TOOL: &str = "phenix.geometry.fit-bezier";
pub(super) const TYPE: &str = "phenix.geometry.bezier-chain";
const MAX_SPANS: usize = 64;
const MAX_SAMPLES: usize = 262_144;
const EPS: f64 = 1e-10;
// Approximate merging is deliberately limited to subpixel control-hull error.
const MAX_MERGE_PIXELS: f64 = 0.75;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Tangents {
    #[default]
    Corner,
    Smooth,
    Symmetric,
}

impl Tangents {
    fn is_corner(&self) -> bool { *self == Self::Corner }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Span {
    out: Point,
    incoming: Point,
    end: Point,
    until: f64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    protected: bool,
    #[serde(default, skip_serializing_if = "Tangents::is_corner")]
    tangents: Tangents,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Chain {
    start: Point,
    spans: Vec<Span>,
    samples: Vec<Point>,
    stroke: Paint,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Paint { color: [u8; 3], width: f64, opacity: f64 }

fn finite(p: Point) -> bool {
    p.x.is_finite() && p.y.is_finite()
}

impl Chain {
    fn decode(schema: u32, payload: &Value) -> Result<Self> {
        if schema != 1 {
            return Err("unsupported Bézier chain schema".into());
        }
        let chain = Self::deserialize(payload)?;
        chain.validate()?;
        Ok(chain)
    }

    fn validate(&self) -> Result<()> {
        if self.spans.is_empty() || self.spans.len() > MAX_SPANS
            || self.samples.len() < 2 || self.samples.len() > MAX_SAMPLES
            || !finite(self.start) || !self.samples.iter().copied().all(finite)
            || self.spans.last().map(|s| s.until) != Some(1.)
            || !self.stroke.width.is_finite() || self.stroke.width <= 0.
            || !(0. ..=1.).contains(&self.stroke.opacity)
        {
            return Err("invalid Bézier chain".into());
        }
        let mut previous = 0.;
        for s in &self.spans {
            if ![s.out, s.incoming, s.end].into_iter().all(finite) || s.until - previous <= EPS {
                return Err("invalid Bézier span".into());
            }
            previous = s.until;
        }
        Ok(())
    }

    fn start_of(&self, index: usize) -> Point {
        if index == 0 { self.start } else { self.spans[index - 1].end }
    }

    fn span_start_parameter(&self, index: usize) -> f64 {
        if index == 0 { 0. } else { self.spans[index - 1].until }
    }

    fn cubic(&self, i: usize) -> CubicBez {
        let span = &self.spans[i];
        CubicBez::new(self.start_of(i), span.out, span.incoming, span.end)
    }

    fn span_at(&self, t: f64) -> usize {
        self.spans.partition_point(|s| s.until < t).min(self.spans.len() - 1)
    }

    fn refit(&mut self, n: usize) -> Result<()> {
        self.spans = fit_spans(&self.samples, n)?;
        self.start = self.samples[0];
        self.validate()
    }

    /// Keep the path and its existing normalized feature coordinates unchanged.
    fn split(&mut self, t: f64) -> Result<()> {
        if !t.is_finite() || self.spans.len() >= MAX_SPANS {
            return Err("cannot add another Bézier knot".into());
        }
        let i = self.span_at(t);
        let start = self.span_start_parameter(i);
        let end = self.spans[i].until;
        if t - start <= EPS || end - t <= EPS {
            return Err("a knot already exists at that location".into());
        }
        let cubic = self.cubic(i);
        let u = (t - start) / (end - start);
        let a = cubic.subsegment(0. ..u);
        let b = cubic.subsegment(u..1.);
        self.spans.splice(i..=i, [
            Span {out:a.p1, incoming:a.p2, end:a.p3, until:t, protected:false, tangents:Tangents::Smooth},
            Span {out:b.p1, incoming:b.p2, end:b.p3, until:end, protected:self.spans[i].protected, tangents:self.spans[i].tangents},
        ]);
        Ok(())
    }
    fn set_tangents(&mut self, i: usize, mode: Tangents) {
        self.spans[i].tangents = mode;
        let knot = self.spans[i].end;
        if (self.spans[i + 1].out - knot).hypot() > EPS {
            self.adjust_opposite_tangent(i, false);
        } else {
            self.adjust_opposite_tangent(i, true);
        }
    }

    fn adjust_opposite_tangent(&mut self, i: usize, incoming_driven: bool) {
        let mode = self.spans[i].tangents;
        if mode == Tangents::Corner { return; }
        let knot = self.spans[i].end;
        let incoming = self.spans[i].incoming - knot;
        let outgoing = self.spans[i + 1].out - knot;
        let (driver, other) = if incoming_driven {(incoming, outgoing)} else {(outgoing, incoming)};
        let length = driver.hypot();
        if length <= EPS && mode == Tangents::Smooth { return; }
        let before = self.spans[i].until - self.span_start_parameter(i);
        let after = self.spans[i + 1].until - self.spans[i].until;
        let ratio = if incoming_driven {after/before} else {before/after};
        // Equal and opposite derivatives in chain time, rather than equal
        // physical handle lengths for unequal spans. An exact subdivision
        // can then change span durations without invalidating the mode.
        let adjusted = if mode == Tangents::Symmetric {
            knot - driver * ratio
        } else {
            knot - driver * (other.hypot() / length)
        };
        if incoming_driven { self.spans[i + 1].out = adjusted; }
        else { self.spans[i].incoming = adjusted; }
    }

    fn pull_span(&self, t: f64) -> Option<(usize, f64)> {
        if !(0. ..=1.).contains(&t) { return None; }
        let i = self.span_at(t);
        let lo = self.span_start_parameter(i);
        let u = (t - lo) / (self.spans[i].until - lo);
        // Near a knot the inverse Bernstein weight tends to infinity:
        // the existing knot handle is the stable way to edit that region.
        (0.08..=0.92).contains(&u).then_some((i, u))
    }

    fn pull(&mut self, t: f64, shift: Vec2) -> Result<()> {
        let (i, u) = self.pull_span(t).ok_or("pull from the span interior")?;
        let shift = shift / (3. * u * (1. - u));
        self.spans[i].out += shift;
        self.spans[i].incoming += shift;
        if i > 0 { self.adjust_opposite_tangent(i - 1, false); }
        if i + 1 < self.spans.len() { self.adjust_opposite_tangent(i, true); }
        self.validate()
    }

    fn interior_knot(&self, t: f64) -> Option<usize> {
        self.spans.iter().take(self.spans.len() - 1).position(|s| (s.until - t).abs() <= EPS)
    }

    fn remove_plan(&self, i: usize, object: &canvas_core::Object, doc: &canvas_core::Document, scale: f64) -> Result<(Span, f64)> {
        if i + 1 >= self.spans.len() || self.spans[i].protected {
            return Err("this Bézier knot is protected".into());
        }
        let lo = self.span_start_parameter(i);
        let t = self.spans[i].until;
        let hi = self.spans[i + 1].until;
        let u = (t - lo) / (hi - lo);
        let a = self.cubic(i);
        let b = self.cubic(i + 1);
        // Invert de Casteljau from the two outer tangents. For an unedited
        // split the result is the original cubic; otherwise the same plan is
        // accepted only when the geometric change can be bounded.
        let joined = CubicBez::new(a.p0, a.p0 + (a.p1 - a.p0) / u,
            b.p3 + (b.p2 - b.p3) / (1. - u), b.p3);
        let error = merge_error(joined, a, b, u, object.transform);
        let exact = error * scale <= 1e-7;
        if !exact && (!error.is_finite() || error * scale > MAX_MERGE_PIXELS) {
            return Err("removing this knot would change the curve too much".into());
        }
        for receiver in doc.objects().iter().filter(|o| o.geometry_sources().any(|id| id == object.id)) {
            if receiver.path_source == Some(object.id) || receiver.intersection.is_some() || receiver.region_source.is_some() {
                if !exact { return Err("this curve has a dependent path, region or crossing".into()); }
                if receiver.intersection.is_some() || receiver.region_source.is_some() {
                    // These relations may retain a seed at the removed joint,
                    // independent of whether the two geometric paths match.
                    return Err("this knot can be used by a crossing or region".into());
                }
            }
            for b in receiver.geometry_bindings.values().filter(|b| b.object_id == object.id && !b.feature.coordinate.is_null()) {
                let p = b.feature.coordinate.as_f64().filter(|p| b.feature.feature == "curve" && (0. ..=1.).contains(p))
                    .ok_or("this curve has an unrecognized attachment")?;
                if (p - t).abs() <= (1e-7 * (hi - lo)).max(EPS) || (!exact && p > lo && p < hi) {
                    return Err("a linked point protects this curve interval".into());
                }
            }
        }
        Ok((Span {out:joined.p1, incoming:joined.p2, end:joined.p3, until:hi,
            protected:self.spans[i + 1].protected, tangents:self.spans[i + 1].tangents}, error))
    }

    fn best_removal(&self, object: &canvas_core::Object, doc: &canvas_core::Document, scale: f64) -> Option<(usize, Span)> {
        (0..self.spans.len() - 1).filter_map(|i| self.remove_plan(i, object, doc, scale)
            .ok().map(|(span, error)| (i, span, error)))
            .min_by(|a, b| a.2.total_cmp(&b.2)).map(|(i, span, _)| (i, span))
    }
}

fn merge_error(merged: CubicBez, a: CubicBez, b: CubicBez, u: f64, transform: Transform) -> f64 {
    fn controls(c: CubicBez) -> [Point; 4] { [c.p0, c.p1, c.p2, c.p3] }
    let differences = controls(merged.subsegment(0. ..u)).into_iter().zip(controls(a))
        .chain(controls(merged.subsegment(u..1.)).into_iter().zip(controls(b)));
    // Same parameterization on each side: by the convex hull property, the
    // maximum transformed control-vector difference bounds all path error.
    let [a, b, c, d, _, _] = transform.0;
    differences.map(|(p, q)| {
        let v = p - q;
        (a * v.x + c * v.y).hypot(b * v.x + d * v.y)
    }).fold(0., |max, d| if d.is_finite() { f64::max(max, d) } else { f64::INFINITY })

}

fn fit_spans(samples: &[Point], n: usize) -> Result<Vec<Span>> {
    if !(1..=MAX_SPANS).contains(&n) || !(2..=MAX_SAMPLES).contains(&samples.len()) {
        return Err("Bézier fit needs 2–262144 samples and 1–64 spans".into());
    }
    let mut total = 0.;
    let distances: Vec<_> = std::iter::once(0.).chain(samples.windows(2).map(|p| {
        total += (p[1] - p[0]).hypot();
        total
    })).collect();
    if !total.is_finite() || total <= EPS {
        return Err("stroke is too short for a Bézier fit".into());
    }
    let at = |d: f64| {
        let upper = distances.partition_point(|&v| v <= d);
        if upper >= samples.len() { return *samples.last().expect("checked"); }
        let lower = upper - 1;
        samples[lower].lerp(samples[upper], (d - distances[lower]) / (distances[upper] - distances[lower]))
    };
    let step = total / n as f64;
    let tangent = |distance: f64| {
        let radius = step / 20.;
        let vector = at((distance + radius).min(total)) - at((distance - radius).max(0.));
        let len = vector.hypot();
        if len <= EPS { Vec2::ZERO } else { vector / len }
    };
    let mut spans = Vec::with_capacity(n);
    for i in 0..n {
        let lo = step * i as f64;
        let hi = if i + 1 == n { total } else { step * (i + 1) as f64 };
        let a = at(lo);
        let d = at(hi);
        let ta = tangent(lo);
        let td = tangent(hi);
        let mut normal = [0.; 3];
        let mut rhs = [0.; 2];
        // Arc-spaced measurements make the fit independent of input event density.
        for j in 1..32 {
            let u = j as f64 / 32.;
            let s = 1. - u;
            let b1 = 3. * s * s * u;
            let b2 = 3. * s * u * u;
            let column_a = ta * b1;
            let column_b = -td * b2;
            let residual = at(lo + (hi - lo) * u) - (a + (d - a) * (b2 + u*u*u));
            normal[0] += column_a.dot(column_a);
            normal[1] += column_a.dot(column_b);
            normal[2] += column_b.dot(column_b);
            rhs[0] += column_a.dot(residual);
            rhs[1] += column_b.dot(residual);
        }
        let det = normal[0] * normal[2] - normal[1] * normal[1];
        let chord = (d - a).hypot();
        let fallback = chord / 3.;
        let handles = if det > EPS {
            [(rhs[0] * normal[2] - normal[1] * rhs[1]) / det,
             (normal[0] * rhs[1] - normal[1] * rhs[0]) / det]
                .map(|v| if (0. ..=hi-lo).contains(&v) {v} else {fallback})
        } else { [fallback; 2] };
        spans.push(Span {out:a + ta * handles[0], incoming:d - td * handles[1], end:d,
            until:(i + 1) as f64 / n as f64, protected:false, tangents:Tangents::Corner});
    }
    Ok(spans)
}

impl Curve for Chain {
    fn point_at(&self, t: f64) -> Point {
        let t = if t.is_finite() { t.clamp(0., 1.) } else { 0. };
        let i = self.span_at(t);
        let lo = self.span_start_parameter(i);
        self.cubic(i).eval((t - lo) / (self.spans[i].until - lo))
    }

    fn breakpoints(&self) -> Vec<f64> {
        self.spans.iter().take(self.spans.len() - 1).map(|s| s.until).collect()
    }

    fn project(&self, point: Point, transform: Transform) -> Option<Projection> {
        self.spans.iter().enumerate().filter_map(|(i, span)| {
            let lo = self.span_start_parameter(i);
            let mut projected = canvas_core::KurboCurve(self.cubic(i)).project(point, transform)?;
            projected.parameter = lo + (span.until - lo) * projected.parameter;
            Some(projected)
        }).min_by(|a, b| a.distance.total_cmp(&b.distance))
    }
}

struct ChainType;

impl ObjectType for ChainType {
    fn id(&self) -> &'static str { TYPE }
    fn validate(&self, schema: u32, payload: &Value) -> Result<()> { Chain::decode(schema, payload).map(|_| ()) }
    fn geometry(&self) -> Option<&dyn GeometryProvider> { Some(self) }
    fn controls(&self) -> Option<&dyn canvas_core::ObjectControls> { Some(self) }
    fn editing(&self) -> Option<&dyn PayloadEditing> { Some(self) }
    fn erasable_outline(&self) -> bool { true }

    fn render(&self, schema: u32, payload: &Value, out: &mut Vec<Primitive>) -> Result<()> {
        let chain = Chain::decode(schema, payload)?;
        let mut commands = vec![PathCommand::Move(chain.start)];
        commands.extend(chain.spans.iter().map(|s| PathCommand::Cubic(s.out, s.incoming, s.end)));
        out.push(Primitive::Path { commands, fill:None, stroke:Some(Stroke {color:Color(chain.stroke.color[0], chain.stroke.color[1], chain.stroke.color[2]), width:chain.stroke.width, opacity:chain.stroke.opacity}) });
        Ok(())
    }
}

const PULL_CONTROL: &str = "bezier-curve-pull";

impl canvas_core::ObjectControls for ChainType {
    fn controls(&self, ctx: &canvas_core::ToolRead<'_>, object: &canvas_core::Object) -> Result<Vec<CanvasControl>> {
        let Some(t) = pull_parameter(ctx, object.id) else { return Ok(vec![]); };
        let chain = Chain::decode(object.schema, &object.payload)?;
        if chain.pull_span(t).is_none() { return Ok(vec![]); }
        let mut handle = CanvasControl::tangent_handle(PULL_CONTROL, chain.point_at(t));
        handle.selected = true;
        handle.icon = vec![
            PathCommand::Move(Point::new(-0.65, 0.)), PathCommand::Line(Point::new(0.65, 0.)),
            PathCommand::Move(Point::new(0., -0.65)), PathCommand::Line(Point::new(0., 0.65)),
        ];
        Ok(vec![handle])
    }

    fn edit(&self, ctx: &mut canvas_core::ToolContext<'_>, object: &canvas_core::Object, key: &str, delta: Point) -> Result<()> {
        if key != PULL_CONTROL { return Err("unknown Bézier curve control".into()); }
        let t = pull_parameter(&ctx.read(), object.id).ok_or("curve pull is no longer active")?;
        let mut c = Chain::decode(object.schema, &object.payload)?;
        c.pull(t, Vec2::new(delta.x, delta.y))?;
        ctx.document.set_payload(object.id, serde_json::to_value(c)?)
    }
}

fn pull_parameter(ctx: &canvas_core::ToolRead<'_>, id: u64) -> Option<f64> {
    ctx.control_state.get(&id)?.get(PULL_CONTROL)?.as_f64()
}

impl GeometryProvider for ChainType {
    fn anchor_names(&self) -> &[&str] { &["start", "end"] }
    fn curve_names(&self) -> &[&str] { &["curve"] }
    fn anchors(&self, schema: u32, payload: &Value) -> Result<Vec<Point>> {
        let c = Chain::decode(schema, payload)?;
        Ok(vec![c.start, c.spans.last().expect("validated").end])
    }
    fn curves(&self, schema: u32, payload: &Value) -> Result<Vec<Box<dyn Curve>>> {
        Ok(vec![Box::new(Chain::decode(schema, payload)?)])
    }
}

impl PayloadEditing for ChainType {
    fn properties(&self, subject: &PropertySubject<'_>) -> Result<Vec<GeometryProperty>> {
        let chain = Chain::decode(subject.object.schema, &subject.object.payload)?;
        let mut field = GeometryProperty::number("refit-spans", "Refit from original (replaces edits)", chain.spans.len() as f64, "", true);
        if chain.spans.iter().any(|span| span.protected) {
            field.read_only_reason = Some("Unlock protected knots before refitting");
        }
        Ok(vec![field])
    }

    fn edit_property(&self, subject: &PropertySubject<'_>, change: &PropertyChange) -> Result<Value> {
        if change.key != "refit-spans" || !(1. ..=MAX_SPANS as f64).contains(&change.value)
            || change.value.fract() != 0.
        {
            return Err("enter a whole number of spans from 1 to 64".into());
        }
        let mut chain = Chain::decode(subject.object.schema, &subject.object.payload)?;
        if chain.spans.len() != change.value as usize {
            if chain.spans.iter().any(|span| span.protected) { return Err("unlock protected knots before refitting".into()); }
            chain.refit(change.value as usize)?;
        }
        Ok(serde_json::to_value(chain)?)
    }

    fn handles(&self, schema: u32, payload: &Value) -> Result<Vec<CanvasControl>> {
        let c = Chain::decode(schema, payload)?;
        let mut handles = vec![CanvasControl::handle("knot:0", c.start)];
        for (i, s) in c.spans.iter().enumerate() {
            handles.push(CanvasControl::tangent_handle(format!("out:{i}"), s.out));
            handles.push(CanvasControl::tangent_handle(format!("in:{i}"), s.incoming));
            handles.push(CanvasControl::handle(format!("knot:{}", i+1), s.end));
        }
        Ok(handles)
    }

    fn guide_lines(&self, schema: u32, payload: &Value) -> Result<Vec<(Point, Point)>> {
        let c = Chain::decode(schema, payload)?;
        Ok(c.spans.iter().enumerate().flat_map(|(i, s)| [(c.start_of(i), s.out), (s.end, s.incoming)]).collect())
    }

    fn edit(&self, schema: u32, payload: &Value, key: &str, position: Point) -> Result<Value> {
        let mut chain = Chain::decode(schema, payload)?;
        let (kind, index) = key.split_once(':').ok_or("invalid Bézier control")?;
        let i = index.parse::<usize>()?;
        match kind {
            "knot" if i <= chain.spans.len() => {
                let old = if i == 0 { chain.start } else { chain.spans[i - 1].end };
                let delta = position - old;
                if i == 0 { chain.start = position; } else {
                    chain.spans[i - 1].end = position;
                    chain.spans[i - 1].incoming += delta;
                }
                if let Some(span) = chain.spans.get_mut(i) { span.out += delta; }
            }
            "out" if i < chain.spans.len() => {
                chain.spans[i].out = position;
                if i > 0 { chain.adjust_opposite_tangent(i - 1, false); }
            }
            "in" if i < chain.spans.len() => {
                chain.spans[i].incoming = position;
                if i + 1 < chain.spans.len() { chain.adjust_opposite_tangent(i, true); }
            }
            _ => return Err("invalid Bézier control".into()),
        }
        chain.validate()?;
        Ok(serde_json::to_value(chain)?)
    }
}

// The ink-v1 adapter reads only the captured centerline and the fallback
// literal paint. Pressure, texture and pigment dynamics are not vector widths.
#[derive(Deserialize)]
struct InkV1 {
    samples: Vec<InkSample>,
    width: f64,
    color: Option<[u8; 3]>,
    opacity: Option<f64>,
}

#[derive(Deserialize)]
struct InkSample { position: Point }

fn convert(object: &canvas_core::Object, n: usize) -> Result<Value> {
    if object.type_id != "phenix.ink.stroke" || object.schema != 1 {
        return Err("select one freehand stroke".into());
    }
    let ink = InkV1::deserialize(object.payload.as_ref())?;
    let samples: Vec<_> = ink.samples.into_iter().map(|s| s.position).collect();
    let spans = fit_spans(&samples, n)?;
    let c = Chain {
        start:samples[0], spans, samples,
        stroke:Paint {color:ink.color.unwrap_or([39,72,108]), width:ink.width, opacity:ink.opacity.unwrap_or(1.)},
    };
    c.validate()?;
    Ok(serde_json::to_value(c)?)
}

struct FitTool;

impl canvas_core::Tool for FitTool {
    fn id(&self) -> &'static str { TOOL }
    fn label(&self) -> &'static str { "Fit Bézier chain" }
    fn icon(&self) -> Option<&'static str> { Some("M 3 19 C 8 2 15 23 21 5 M 11 12 L 14 12") }
    fn scenario_methods(&self) -> Result<Vec<canvas_core::ScenarioMethod>> {
        Ok(["fit", "insert-knot", "link-point"].into_iter().map(canvas_core::ScenarioMethod::action).collect())
    }

    fn scenarios(&self) -> Result<Vec<canvas_core::ToolScenario>> {
        use canvas_core::{scenario_samples, ScenarioExpectation, ScenarioStep, ToolScenario, ACTION_DEVICES};
        let mut cases = vec![];
        for device in ACTION_DEVICES {
            for method in ["fit", "insert-knot", "link-point"] {
                let mut steps = vec![
                    ScenarioStep::Gesture { tool:Some("phenix.ink.pen".into()), samples:scenario_samples("mouse",
                        &[Point::new(40., 80.), Point::new(160., 80.)]) },
                    ScenarioStep::Gesture { tool:Some("phenix.selection.select".into()), samples:scenario_samples("mouse",
                        &[Point::new(100., 80.)]) },
                    ScenarioStep::Action { tool:None, input:json!({"object":1,"spans":2}) },
                    ScenarioStep::Expect(ScenarioExpectation { objects:Some(1),
                        object_type:Some(TYPE.into()), selection:Some(1), ..Default::default() }),
                ];
                if method == "insert-knot" {
                    steps.push(ScenarioStep::Action { tool:None, input:json!({"object":1,"insert_at":0.33}) });
                    steps.push(ScenarioStep::Check(|e| {
                        let o=e.document().object(1).ok_or("missing chain")?;
                        if Chain::decode(o.schema, &o.payload)?.spans.len()!=3 {
                            return Err("knot not added".into());
                        }
                        Ok(())
                    }));
                }
                if method == "link-point" {
                    steps.push(ScenarioStep::Action { tool:None, input:json!({"object":1,"link_at":0.33}) });
                    steps.push(ScenarioStep::Check(|e| {
                        let p=e.document().object(2).ok_or("missing linked point")?;
                        if p.geometry_bindings.get("point").map(|a| a.object_id)!=Some(1) {
                            return Err("point did not stay linked".into());
                        }
                        Ok(())
                    }));
                }
                cases.push(ToolScenario { device:(*device).into(), method:method.into(), steps });
            }
        }
        Ok(cases)
    }

    fn surfaces(&self) -> &'static [&'static str] { &[canvas_core::SIDEBAR_SURFACE] }
    fn has_menu(&self) -> bool { true }
    fn edit_selection_after_action(&self) -> bool { true }

    fn menu(&self, ctx: &canvas_core::ToolRead<'_>) -> Result<Option<canvas_core::ToolMenu>> {
        let Some(object) = (ctx.selection.len() == 1).then(|| ctx.selection.first())
            .flatten().and_then(|id| ctx.document.object(*id))
            .filter(|o| o.type_id == "phenix.ink.stroke" && o.schema == 1)
        else { return Ok(None); };
        Ok(Some(canvas_core::ToolMenu {
            title:"Fit as editable Bézier (uniform width)".into(),
            choices:[1, 2, 4, 8, 16].into_iter().map(|n| canvas_core::MenuChoice {
                label:format!("{n} {}", if n == 1 {"span"} else {"spans"}),
                input:json!({"object":object.id,"spans":n}),
            }).collect(),
        }))
    }

    fn global_context_menu(&self) -> bool { true }

    fn context_menu(&self, ctx: &canvas_core::ToolRead<'_>, at: Point) -> Result<Option<canvas_core::ToolMenu>> {
        let Some(object) = (ctx.selection.len() == 1).then(|| ctx.selection.first())
            .flatten().and_then(|id| ctx.document.object(*id))
            .filter(|o| ctx.document.layer_access(o.layer, true))
        else { return Ok(None); };
        if object.type_id == "phenix.ink.stroke" && ctx.selected_context_hit(at, 12.)? {
            return self.menu(ctx);
        }
        if object.type_id != TYPE { return Ok(None); }
        let chain = Chain::decode(object.schema, &object.payload)?;
        let Some(hit) = chain.project(at, object.transform)
            .filter(|p| p.distance <= ctx.control_tolerance(10.))
        else { return Ok(None); };
        let mut choices = vec![canvas_core::MenuChoice {
            label:"Add linked point".into(),
            input:json!({"object":object.id,"link_at":hit.parameter}),
        }];
        if pull_parameter(ctx, object.id).is_some() {
            choices.push(canvas_core::MenuChoice {label:"Done pulling curve".into(),
                input:json!({"object":object.id,"finish_pull":true})});
        }
        if chain.pull_span(hit.parameter).is_some() {
            choices.push(canvas_core::MenuChoice {label:"Pull curve here".into(),
                input:json!({"object":object.id,"pull_at":hit.parameter})});
        }
        let i = chain.span_at(hit.parameter);
        if chain.spans.len() < MAX_SPANS && hit.parameter - chain.span_start_parameter(i) > EPS
            && chain.spans[i].until - hit.parameter > EPS {
            choices.push(canvas_core::MenuChoice {
                label:"Insert editable knot".into(),
                input:json!({"object":object.id,"insert_at":hit.parameter}),
            });
        }
        let nearest_knot = chain.spans.iter().take(chain.spans.len() - 1).enumerate()
            .map(|(i, s)| (i, (object.transform.apply(s.end) - at).hypot()))
            .filter(|(_, distance)| *distance <= ctx.control_tolerance(7.))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i);
        if let Some(i) = nearest_knot {
            let span = &chain.spans[i];
            choices.push(canvas_core::MenuChoice {
                label:if span.protected {"Unlock knot"} else {"Protect knot"}.into(),
                input:json!({"object":object.id,"knot_at":span.until,"protect":!span.protected}),
            });
            for (mode, label) in [(Tangents::Corner, "Make corner"), (Tangents::Smooth, "Make smooth"),
                (Tangents::Symmetric, "Match tangent speeds")] {
                if mode != span.tangents {
                    choices.push(canvas_core::MenuChoice {label:label.into(),
                        input:json!({"object":object.id,"knot_at":span.until,"tangents":mode})});
                }
            }
            if chain.remove_plan(i, object, ctx.document, ctx.view.scale).is_ok() {
                choices.push(canvas_core::MenuChoice {
                    label:"Remove this knot".into(),
                    input:json!({"object":object.id,"remove_at":span.until}),
                });
            }
        }
        if chain.best_removal(object, ctx.document, ctx.view.scale).is_some() {
            choices.push(canvas_core::MenuChoice {
                label:"Reduce by one span".into(),
                input:json!({"object":object.id,"reduce":true}),
            });
        }
        if chain.spans.len() < MAX_SPANS && !choices.iter().any(|c| c.input["insert_at"].is_number()) {
            let start = chain.span_start_parameter(i);
            choices.push(canvas_core::MenuChoice {
                label:"Split nearby span in half".into(),
                input:json!({"object":object.id,"insert_at":start+(chain.spans[i].until-start)/2.}),
            });
        }
        Ok(Some(canvas_core::ToolMenu {title:"Bézier chain".into(), choices}))
    }

    fn selection_context_menu(&self, ctx: &canvas_core::ToolRead<'_>, at: Point) -> Result<Option<canvas_core::ToolMenu>> {
        self.context_menu(ctx, at)
    }

    fn apply(&self, ctx: &mut canvas_core::ToolContext<'_>, input: Value) -> Result<()> {
        let id = input["object"].as_u64().ok_or("missing source stroke")?;
        if ctx.selection.len() != 1 || !ctx.selection.contains(&id) {
            return Err("fit target is no longer selected".into());
        }
        let source = ctx.document.object(id).ok_or("stroke no longer exists")?;
        if let Some(n) = input["spans"].as_u64() {
            let payload = convert(source, usize::try_from(n)?)?;
            ctx.document.replace_independent_leaf_type(id, TYPE, 1, payload)?;
        } else if input["finish_pull"].as_bool() == Some(true) {
            if source.type_id != TYPE { return Err("select a Bézier chain".into()); }
            ctx.control_state.remove(&id);
        } else if let Some(t) = input["pull_at"].as_f64() {
            if source.type_id != TYPE { return Err("select a Bézier chain".into()); }
            let chain = Chain::decode(source.schema, &source.payload)?;
            if chain.pull_span(t).is_none() { return Err("pull from the span interior".into()); }
            ctx.control_state.insert(id, json!({PULL_CONTROL:t}));
        } else if let Some(t) = input["insert_at"].as_f64() {
            if source.type_id != TYPE { return Err("select a Bézier chain".into()); }
            let mut chain = Chain::decode(source.schema, &source.payload)?;
            chain.split(t)?;
            ctx.document.set_payload(id, serde_json::to_value(chain)?)?;
        } else if input["remove_at"].is_number() || input["reduce"].as_bool() == Some(true) {
            if source.type_id != TYPE { return Err("select a Bézier chain".into()); }
            let mut chain = Chain::decode(source.schema, &source.payload)?;
            let (i, span) = if let Some(t) = input["remove_at"].as_f64() {
                let i = chain.interior_knot(t).ok_or("knot no longer exists")?;
                (i, chain.remove_plan(i, source, ctx.document, ctx.view.scale)?.0)
            } else {
                chain.best_removal(source, ctx.document, ctx.view.scale)
                    .ok_or("no knot can be removed without disturbing an edit or link")?
            };
            chain.spans.splice(i..=i+1, [span]);
            chain.validate()?;
            ctx.document.set_payload(id, serde_json::to_value(chain)?)?;
        } else if !input["tangents"].is_null() {
            if source.type_id != TYPE { return Err("select a Bézier chain".into()); }
            let mut chain = Chain::decode(source.schema, &source.payload)?;
            let i = chain.interior_knot(input["knot_at"].as_f64().ok_or("missing knot")?)
                .ok_or("knot no longer exists")?;
            chain.set_tangents(i, Tangents::deserialize(&input["tangents"])?);
            chain.validate()?;
            ctx.document.set_payload(id, serde_json::to_value(chain)?)?;
        } else if let Some(protect) = input["protect"].as_bool() {
            if source.type_id != TYPE { return Err("select a Bézier chain".into()); }
            let mut chain = Chain::decode(source.schema, &source.payload)?;
            let i = chain.interior_knot(input["knot_at"].as_f64().ok_or("missing knot")?)
                .ok_or("knot no longer exists")?;
            chain.spans[i].protected = protect;
            ctx.document.set_payload(id, serde_json::to_value(chain)?)?;
        } else if let Some(t) = input["link_at"].as_f64() {
            if source.type_id != TYPE || !(0. ..=1.).contains(&t) {
                return Err("invalid Bézier point".into());
            }
            let chain = Chain::decode(source.schema, &source.payload)?;
            let location = source.transform.apply(chain.point_at(t));
            let point_id = ctx.document.insert(source.layer, "phenix.geometry.guide.point", 1,
                serde_json::to_value(location)?)?;
            ctx.document.bind_geometry(point_id, "point", canvas_core::GeometryAnchor {
                object_id:id, feature:canvas_core::FeatureCoordinate { feature:"curve".into(), coordinate:json!(t) },
                weak:true,
            })?;
        } else {
            return Err("missing Bézier action".into());
        }
        Ok(())
    }
}

pub(super) fn register(r: &mut phenix_plugin::Registrar) -> std::result::Result<(), phenix_plugin::Failure> {
    r.add(ObjectContribution(Box::new(ChainType)))?;
    r.add(canvas_core::ToolContribution(Box::new(FitTool)))
}


#[cfg(test)]
mod tests {
    use super::*;
    fn chain(samples: Vec<Point>, n: usize) -> Result<Chain> {
        Ok(Chain { start:samples[0], spans:fit_spans(&samples, n)?, samples,
            stroke:Paint {color:[12,34,56], width:2., opacity:1.} })
    }

    fn close(a: Point, b: Point) {
        assert!((a-b).hypot() < 1e-8, "{a:?} != {b:?}");
    }

    #[test]
    fn exact_count_and_repeated_input_samples() -> Result<()> {
        let p = |x| Point::new(x, x*0.5);
        for n in [1, 2, 4, 17, 64] {
            let c = chain(vec![p(0.), p(0.), p(0.5), p(13.), p(13.)], n)?;
            assert_eq!(c.spans.len(), n);
            c.validate()?;
            for i in 0..=64 { close(c.point_at(i as f64 / 64.), p(13. * i as f64 / 64.)); }
        }
        for n in [0, 65] { assert!(fit_spans(&[p(0.),p(1.)], n).is_err()); }
        assert!(fit_spans(&[p(0.),p(0.)], 4).is_err());
        assert!(fit_spans(&[p(0.),p(f64::INFINITY)], 4).is_err());
        Ok(())
    }

    #[test]
    fn insertion_preserves_curve_and_attached_coordinate_through_edits() -> Result<()> {
        let mut c = chain((0..30).map(|i| Point::new(i as f64,(i as f64 * 0.3).sin()*7.)).collect(), 4)?;
        let old = c.clone();
        let t = 0.38;
        c.split(t)?;
        c.validate()?;
        assert_eq!(c.spans.len(), 5);
        assert!(c.split(t).is_err());
        assert!(c.split(0.).is_err());
        assert!(c.split(1.).is_err());
        for i in 0..=100 {
            let u = i as f64/100.;
            close(c.point_at(u), old.point_at(u));
        }
        let payload = serde_json::to_value(&c)?;
        let target = c.point_at(t) + Vec2::new(1., -3.);
        let edited = ChainType.edit(1, &payload, "knot:2", target)?;
        let feature = canvas_core::FeatureCoordinate {feature:"curve".into(), coordinate:json!(t)};
        close(ChainType.evaluate_feature(1, &edited, &feature)?.expect("still linked"), target);
        let mut edited = Chain::decode(1, &edited)?;
        assert_eq!(edited.samples, old.samples);
        edited.refit(3)?;
        assert_eq!(edited.spans.len(), 3);
        assert_eq!(edited.samples, old.samples);
        assert!(ChainType.evaluate_feature(1, &serde_json::to_value(&edited)?, &feature)?.is_some());
        Ok(())
    }
    #[test]
    fn tangent_modes_only_couple_neighboring_handles_and_survive_subdivision() -> Result<()> {
        let mut c = chain(vec![Point::new(0.,0.), Point::new(120.,0.)], 2)?;
        c.set_tangents(0, Tangents::Smooth);
        let future = Point::new(80., 30.);
        let original_length = (c.spans[0].incoming - c.spans[0].end).hypot();
        c = Chain::decode(1, &ChainType.edit(1, &serde_json::to_value(&c)?, "out:1", future)?)?;
        let left = c.spans[0].incoming - c.spans[0].end;
        let right = c.spans[1].out - c.spans[0].end;
        assert!(left.dot(right) < 0.);
        assert!(left.cross(right).abs() < 1e-8);
        assert!((left.hypot() - original_length).abs() < 1e-8);
        c.set_tangents(0, Tangents::Symmetric);
        c.split(0.35)?;
        assert_eq!(c.spans[1].tangents, Tangents::Symmetric);
        let left = (c.spans[1].end - c.spans[1].incoming) / 0.15;
        let right = (c.spans[2].out - c.spans[1].end) / 0.5;
        assert!((left-right).hypot() < 1e-7);
        c.set_tangents(1, Tangents::Corner);
        let original = c.spans[1].incoming;
        c = Chain::decode(1, &ChainType.edit(1, &serde_json::to_value(&c)?, "out:2", Point::new(80.,-30.))?)?;
        assert_eq!(c.spans[1].incoming, original);
        Ok(())
    }

}
