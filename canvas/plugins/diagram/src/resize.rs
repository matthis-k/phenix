//! Frame resizing, not group scaling. Ports follow the edited frame while
//! handwriting remains materialized in place and retains its exact size.
use crate::{
    labels,
    objects::{node, Form, Node},
    NODE,
};
use canvas_core::*;
use serde_json::Value;

pub(crate) static CONTROLS: NodeResize = NodeResize;
pub(crate) struct NodeResize;

const MIN: f64 = 24.;
const MAX: f64 = 100_000.;
const PAD: f64 = 14.;
const SLOT: &str = "ink";

#[derive(Clone, Copy)]
enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl Corner {
    const ALL: [Self; 4] = [
        Self::TopLeft,
        Self::TopRight,
        Self::BottomLeft,
        Self::BottomRight,
    ];

    fn key(self) -> &'static str {
        match self {
            Self::TopLeft => "resize-top-left",
            Self::TopRight => "resize-top-right",
            Self::BottomLeft => "resize-bottom-left",
            Self::BottomRight => "resize-bottom-right",
        }
    }

    fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|corner| corner.key() == key)
    }

    fn axes(self) -> (bool, bool) {
        (
            matches!(self, Self::TopLeft | Self::BottomLeft),
            matches!(self, Self::TopLeft | Self::TopRight),
        )
    }

    fn position(self, n: &Node) -> Point {
        let (left, top) = self.axes();
        Point::new(
            if left { 0. } else { n.width },
            if top { 0. } else { n.height },
        )
    }

    /// Keep the diagonally opposite corner anchored; never flip the node.
    fn rect(self, n: &Node, delta: Point) -> Frame {
        let (left, top) = self.axes();
        let width = (n.width + if left { -delta.x } else { delta.x }).clamp(MIN, MAX);
        let height = (n.height + if top { -delta.y } else { delta.y }).clamp(MIN, MAX);
        Frame {
            x: if left { n.width - width } else { 0. },
            y: if top { n.height - height } else { 0. },
            width,
            height,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Frame {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

fn resize(ctx: &mut ToolContext<'_>, object: &Object, frame: Frame) -> Result<()> {
    // Change only known fields so optional imported metadata survives.
    let mut payload: Value = (*object.payload).clone();
    payload["width"] = serde_json::json!(frame.width);
    payload["height"] = serde_json::json!(frame.height);
    let transform =
        Transform::translation(Point::new(frame.x, frame.y)).then(object.transform);
    if transform == object.transform && payload == *object.payload {
        return Ok(());
    }
    ctx.reframe_freeform_container(object.id, payload, transform)
}

impl ObjectControls for NodeResize {
    fn controls(&self, ctx: &ToolRead<'_>, object: &Object) -> Result<Vec<CanvasControl>> {
        // Keep corner handles distinct from the midpoint connector ports.
        if ctx.selection.len() != 1 || object.layer != ctx.active_layer {
            return Ok(vec![]);
        }
        let n = node(object.schema, &object.payload)?;
        if n.form.is_marker() {
            return Ok(vec![]);
        }
        Ok(Corner::ALL
            .into_iter()
            .map(|corner| CanvasControl {
                radius: 5.0,
                ..CanvasControl::handle(corner.key(), corner.position(&n))
            })
            .collect())
    }

    fn edit(
        &self,
        ctx: &mut ToolContext<'_>,
        object: &Object,
        key: &str,
        delta: Point,
    ) -> Result<()> {
        let corner = Corner::from_key(key).ok_or("Unknown diagram resize control")?;
        let n = node(object.schema, &object.payload)?;
        if n.form.is_marker() {
            return Ok(());
        }
        resize(ctx, object, corner.rect(&n, delta))
    }
}

fn fitted(n: &Node, ink: Option<[f64; 4]>) -> Option<Frame> {
    if n.form.is_marker() {
        return None;
    }
    let has_caption = !n.label.is_empty() || !n.members.is_empty();
    let [natural_width,natural_height] = n.natural_content();
    let caption_width = if matches!(n.form, Form::Diamond) {
        labels::width(&n.label, 15.) / 0.69 + 2. * PAD
    } else {
        natural_width
    };
    let (mut center_x, mut center_y) = (n.width / 2., n.height / 2.);
    let (mut width, mut height) = (caption_width, natural_height.max(48.));
    if let Some([l, t, r, b]) = ink {
        center_x = (l + r) / 2.;
        width = width.max(r - l + 2. * PAD);
        match n.form {
            Form::Diamond => {
                // In a diamond, a padded rectangular envelope fits inside
                // the middle half on either axis. Reserve its centerline for
                // a caption if present, with handwriting beneath it.
                center_y = if has_caption { t - 18. } else { (t + b) / 2. };
                width = width.max(2. * (r - l + 2. * PAD));
                height = 4. * ((center_y - t).abs().max((b - center_y).abs()) + PAD);
            }
            _ => {
                let top = if matches!(n.form, Form::Class) {
                    natural_height + PAD
                } else if has_caption {
                    32.
                } else {
                    PAD
                };
                height = b - t + top + PAD;
                center_y = (t + b + PAD - top) / 2.;
            }
        }
    } else if !has_caption {
        return None;
    }
    let width = width.clamp(MIN, MAX);
    let height = height.clamp(MIN, MAX);
    Some(Frame {
        x: center_x - width / 2.,
        y: center_y - height / 2.,
        width,
        height,
    })
}

pub(crate) fn fit(ctx: &mut ToolContext<'_>, id: u64) -> Result<()> {
    let object = ctx
        .document
        .editable_object(id)
        .filter(|o| o.type_id == NODE && o.layer == ctx.layer)
        .ok_or("Select a diagram node first")?
        .clone();
    let n = node(object.schema, &object.payload)?;
    let ink = slot_content_bounds(&ctx.read(), &object, SLOT)?;
    if let Some(frame) = fitted(&n, ink) {
        resize(ctx, &object, frame)?;
    }
    Ok(())
}

/// A first typed title shouldn't land on handwriting placed at the top
/// of a previously blank node. Grow only the header side of the frame;
/// renaming a title never auto-fits or moves the box.
pub(crate) fn set_label(ctx: &mut ToolContext<'_>, id: u64, label: String) -> Result<()> {
    crate::objects::check_label(&label)?;
    let object = ctx
        .document
        .editable_object(id)
        .filter(|o| o.type_id == NODE && o.layer == ctx.layer)
        .ok_or("Select a diagram node first")?
        .clone();
    let n = node(object.schema, &object.payload)?;
    if n.form.is_marker() {
        return Err("State start and end markers don't have editable titles".into());
    }
    if n.label == label {
        return Ok(());
    }
    let mut payload = (*object.payload).clone();
    payload["label"] = serde_json::json!(label);
    if n.label.trim().is_empty()
        && !label.trim().is_empty()
        && !matches!(n.form, Form::Diamond)
    {
        if let Some([_, top, _, _]) = slot_content_bounds(&ctx.read(), &object, SLOT)? {
            let grow = (32. - top).clamp(0., MAX - n.height);
            if grow > 1e-8 {
                payload["height"] = serde_json::json!(n.height + grow);
                let transform =
                    Transform::translation(Point::new(0., -grow)).then(object.transform);
                return ctx.reframe_freeform_container(object.id, payload, transform);
            }
        }
    }
    ctx.document.set_payload(object.id, payload)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example(form: Form, label: &str) -> Node {
        node(1,&serde_json::json!({
            "width":200., "height":100., "form":form, "label":label,
            "rgb":[0,0,0], "slot":""
        })).unwrap()
    }

    #[test]
    fn northwest_resize_keeps_opposite_corner_and_clamps() {
        let n = example(Form::Box, "");
        let frame = Corner::TopLeft.rect(&n, Point::new(-24., 200.));
        assert_eq!(
            frame,
            Frame { x: -24., y: 76., width: 224., height: MIN }
        );
        assert_eq!(frame.x + frame.width, n.width);
        assert_eq!(frame.y + frame.height, n.height);
    }

    #[test]
    fn fit_is_centered_on_ink_and_reserves_header_space() {
        let mut n = example(Form::Rounded, "");
        assert!(fitted(&n, None).is_none());
        let bounds = [80., 25., 150., 54.];
        let frame = fitted(&n, Some(bounds)).unwrap();
        assert_eq!(frame, Frame { x: 66., y: 11., width: 98., height: 57. });
        n.label = "Name".into();
        let captioned_frame = fitted(&n, Some(bounds)).unwrap();
        assert_eq!(captioned_frame.y, -7.);
        assert_eq!(captioned_frame.y + captioned_frame.height, 68.);
    }

    #[test]
    fn fit_diamond_contains_all_padded_ink_corners() {
        let n = example(Form::Diamond, "Check");
        let bounds = [25., 40., 120., 62.];
        let Frame { x, y, width, height } = fitted(&n, Some(bounds)).unwrap();
        let fitted_node = Node { width, height, ..n };
        for px in [bounds[0] - PAD, bounds[2] + PAD] {
            for py in [bounds[1] - PAD, bounds[3] + PAD] {
                assert!(fitted_node.contains(Point::new(px - x, py - y)));
            }
        }
    }
    #[test]
    fn fit_class_reserves_member_compartments_and_skips_markers() {
        let mut class = example(Form::Class, "Order");
        class.members = vec!["+String customerReference".to_owned(), "+calculatePaymentDue()".to_owned()];
        let [width, height] = class.natural_content();
        let no_ink = fitted(&class, None).unwrap();
        assert_eq!(no_ink.width, width);
        assert_eq!(no_ink.height, height);
        let with_ink = fitted(&class, Some([25.,150.,50.,160.])).unwrap();
        assert_eq!(with_ink.height, height + 10. + 2. * PAD);
        assert!(with_ink.y + height < 150.);
        assert!(fitted(&example(Form::Start, ""), Some([0.,0.,80.,25.])).is_none());
    }

    struct FixtureInk;
    impl ObjectType for FixtureInk {
        fn id(&self) -> &'static str { "test.attached.ink" }
        fn validate(&self, _:u32,_:&Value) -> Result<()> { Ok(()) }
        fn render(&self, _:u32,_:&Value, out:&mut Vec<Primitive>) -> Result<()> {
            let at = Point::new;
            out.push(Primitive::Path {
                commands:vec![PathCommand::Move(at(0.,0.)), PathCommand::Line(at(42.,0.)),
                    PathCommand::Line(at(42.,15.)), PathCommand::Line(at(0.,15.)), PathCommand::Close],
                fill:Some(Color(0,0,0)), stroke:None,
            });
            Ok(())
        }
    }

    struct FixturePlugin;
    impl phenix_plugin::PluginInstance for FixturePlugin {
        fn contribute(&self,r:&mut phenix_plugin::Registrar)->std::result::Result<(),phenix_plugin::Failure>{
            phenix_plugin::PluginInstance::contribute(&crate::DiagramPlugin,r)?;
            r.add(ObjectContribution(Box::new(FixtureInk)))
        }
    }

    #[test]
    fn rotated_resize_and_fit_leave_ink_in_place_until_move() {
        use phenix_plugin::PluginCatalog;
        use serde_json::json;
        let mut catalog = PluginCatalog::new();
        let diagram = catalog.register("phenix.diagram", |()| Ok(FixturePlugin)).unwrap();
        let mut set = catalog.instance();
        set.load(&diagram, ()).unwrap();
        let contributions = Contributions::resolve(&set).unwrap();

        let frame = Transform::rotation(0.35).then(Transform::translation(Point::new(280.,160.)));
        let mut doc = Document::default();
        let node_id = doc.insert_placed(0,NODE,1,serde_json::to_value(example(Form::Box,"")).unwrap(),
            vec![],frame).unwrap();
        let ink = Transform::translation(Point::new(50.,40.)).then(frame);
        let ink_id = doc.insert_placed(0,"test.attached.ink",1,json!({}),vec![],ink).unwrap();
        // Seed the same explicit attachment scene that a brush gesture
        // would create; keep the fixture independent of the brush plugin.
        doc.insert_placed(0,NODE,1,serde_json::to_value(example(Form::Box,"")).unwrap(),
            vec![],Transform::translation(Point::new(590.,190.))).unwrap();
        let mut data = serde_json::to_value(&doc).unwrap();
        let record = &mut data["objects"][1];
        record["attachment"] = json!({"parent":node_id,"slot":"ink"});
        record["layout_base"] = serde_json::to_value(Transform::translation(Point::new(50.,40.))).unwrap();
        let doc = serde_json::from_value(data).unwrap();
        let mut editor = Editor::new(doc,contributions).unwrap();

        let sample = |p| PointerSample::new(p,1.);
        let port = frame.apply(Point::new(200.,50.));
        editor.apply_gesture(crate::TOOL,0,&[sample(port),sample(Point::new(590.,240.))]).unwrap();
        let edge_id = editor.document().objects().last().unwrap().id;
        assert_eq!(editor.document().object(edge_id).unwrap().type_id,crate::EDGE);
        let edge_start=editor.document().object(edge_id).unwrap().payload["start"].clone();
        let at = frame.apply(Point::new(80.,50.));
        editor.apply_gesture(crate::TOOL,0,&[sample(at)]).unwrap();
        let resize = [sample(frame.apply(Point::new(0.,0.))),sample(frame.apply(Point::new(-20.,-10.)))];
        let preview = editor.preview(crate::TOOL,&resize).unwrap();
        assert!(preview.hidden_objects.contains(&node_id));
        assert!(preview.hidden_objects.contains(&edge_id));
        assert!(!preview.hidden_objects.contains(&ink_id));
        editor.apply_gesture(crate::TOOL,0,&resize).unwrap();
        let node = editor.document().object(node_id).unwrap();
        assert!((node.payload["width"].as_f64().unwrap() - 220.).abs()<1e-8);
        assert!((node.payload["height"].as_f64().unwrap() - 110.).abs()<1e-8);
        assert_ne!(editor.document().object(edge_id).unwrap().payload["start"],edge_start);
        assert_eq!(editor.document().object(ink_id).unwrap().transform, ink);
        editor.apply(crate::TOOL,0,json!({"action":"fit_content","id":node_id})).unwrap();
        let node=editor.document().object(node_id).unwrap();
        assert!((node.payload["width"].as_f64().unwrap()-70.).abs()<1e-8);
        assert!((node.payload["height"].as_f64().unwrap()-43.).abs()<1e-8);
        assert_eq!(editor.document().object(ink_id).unwrap().transform, ink);

        let fitted_transform=node.transform;
        editor.apply(crate::TOOL,0,json!({"action":"label","id":node_id,"label":"New title"})).unwrap();
        let labeled=editor.document().object(node_id).unwrap();
        assert_eq!(labeled.payload["label"],"New title");
        assert!((labeled.payload["height"].as_f64().unwrap()-61.).abs()<1e-8);
        let expected=fitted_transform.apply(Point::new(70.,43.));
        let bottom_right=labeled.transform.apply(Point::new(70.,61.));
        assert!((bottom_right.x-expected.x).abs()<1e-8&&(bottom_right.y-expected.y).abs()<1e-8);
        assert_eq!(editor.document().object(ink_id).unwrap().transform, ink);

        let movement = Point::new(32.,29.);
        let end = Point::new(at.x+movement.x,at.y+movement.y);
        editor.apply_gesture(crate::TOOL,0,&[sample(at),sample(end)]).unwrap();
        let after = editor.document().object(ink_id).unwrap().transform;
        let expected = ink.then(Transform::translation(movement));
        assert!(after.0.into_iter().zip(expected.0).all(|(a,b)|(a-b).abs()<1e-8));
    }

}
