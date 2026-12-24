//! Non-printing, page-local guide for future brush strokes.
use canvas_core::{
    ActionRow, AuthoringContext, BrushRecipe, BrushReplication, BrushScope, MAX_BRUSH_PLACEMENTS, Color, MenuChoice, RowAction, RowPanel, GesturePreview, GestureTool, InteractionStatus, Object,
    ObjectContribution, ObjectType, Parameter, ParameterPanel, PathCommand::{Line, Move},
    Point, PointerSample, Primitive, Result, Stroke, Tool, ToolContext, ToolContribution, ToolGroup,
    ToolRead, Transform, SIDEBAR_SURFACE, WHEEL_SURFACE, resolve_parameters, update_parameter_overrides,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value,json};

pub const TOOL: &str = "phenix.geometry.symmetry";
const TYPE: &str = "phenix.geometry.guide.symmetry";
const HANDLE_RADIUS: f64 = 74.;
const MAX_SECTORS: u8 = 16;
const MAX_GUIDES: u8 = 12;
const MAX_RADIUS: f64 = 10_000.;
const GUIDE_LABELS: [&str; MAX_GUIDES as usize]=["1","2","3","4","5","6","7","8","9","10","11","12"];
fn first_number()->u8{1}
const PARENT_LABELS:[&str;MAX_GUIDES as usize]=["Guide 1","Guide 2","Guide 3","Guide 4","Guide 5","Guide 6",
    "Guide 7","Guide 8","Guide 9","Guide 10","Guide 11","Guide 12"];

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all="snake_case")]
enum Mode { Axis, Point, Radial, Kaleidoscope }
// Point is only a legacy stored spelling of a two-sector rotation.
// Keep its old document representation readable, not a second user mode.
impl Options {
    fn normalized(mut self)->Self{
        if self.mode==Mode::Point{
            self.mode=Mode::Radial;
            self.sectors=2;
            self.step=0.;
        }
        self
    }
    fn half_turn(&self)->bool{
        self.mode==Mode::Radial&&self.sectors==2&&(self.step==0.||self.step==180.)
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Options {
    mode: Mode,
    angle: f64,
    sectors: u8,
    step: f64,
    enabled: bool,
    show: bool,
    #[serde(default)]
    radius: f64,
}

#[derive(Clone, Serialize, Deserialize)]
struct Guide {
    #[serde(default="first_number")]
    number:u8,
    #[serde(default,skip_serializing_if="Option::is_none")]
    parent:Option<u64>,
    center: Point,
    options: Options,
}

impl Guide {
    fn validate(&self) -> Result<()> {
        let o=&self.options;
        if ![self.center.x,self.center.y].iter().all(|v| v.abs()<=1e9)
            || !(0. ..=360.).contains(&o.angle) || !(0. ..=359.).contains(&o.step)
            || !(2..=MAX_SECTORS).contains(&o.sectors)
            || !(0. ..=MAX_RADIUS).contains(&o.radius) || !(1..=MAX_GUIDES).contains(&self.number)
            || self.parent.is_some()&&o.radius==0. {
            return Err("invalid symmetry guide".into());
        }
        Ok(())
    }

    fn from_object(object: &Object) -> Result<Self> {
        let mut guide=decode(object.schema,&object.payload)?;
        // Most guide edits already store document-space geometry. Do not
        // round-trip an explicitly typed angle through trigonometry.
        if object.transform==Transform::default(){return Ok(guide);}
        let angle=guide.options.angle.to_radians();
        let c=object.transform.apply(guide.center);
        let handle=object.transform.apply(guide.center+canvas_core::kurbo::Vec2::new(angle.cos(),angle.sin()));
        guide.center=c;
        guide.options.angle=angle_between(c,handle).unwrap_or(guide.options.angle);
        guide.validate()?;
        Ok(guide)
    }

    fn rotations(&self) -> Vec<f64> {
        let normalized=self.options.clone().normalized();
        let o=&normalized;
        let step=if o.mode==Mode::Kaleidoscope||o.step==0.{360./f64::from(o.sectors)}else{o.step};
        let mut angles=Vec::<f64>::new();
        for index in 0..o.sectors {
            let angle=(f64::from(index)*step).rem_euclid(360.);
            if !angles.iter().any(|a| (a-angle).abs().min(360.-(a-angle).abs())<1e-8){
                angles.push(angle);
            }
        }
        angles
    }

    fn placements(&self) -> Vec<Transform> {
        let o=&self.options;
        if !o.enabled { return vec![]; }
        let theta=o.angle.to_radians();
        let (s,c)=(2.*theta).sin_cos();
        // Reflect in the line through center, oriented theta from x.
        let mirror=Transform::translation(Point::new(-self.center.x,-self.center.y))
            .then(Transform([c,s,s,-c,0.,0.])).then(Transform::translation(self.center));
        match o.mode {
            Mode::Axis => vec![mirror],
            Mode::Point | Mode::Radial | Mode::Kaleidoscope => {
                let mut out=vec![];
                for (i,angle) in self.rotations().into_iter().enumerate() {
                    let rotation=match angle{
                        0.=>Transform::default(),
                        180.=>Transform([-1.,0.,0.,-1.,2.*self.center.x,2.*self.center.y]),
                        _=>Transform::rotation_about(self.center,angle.to_radians()),
                    };
                    if i!=0 { out.push(rotation); }
                    if o.mode==Mode::Kaleidoscope { out.push(mirror.then(rotation)); }
                }
                out
            }
        }
    }

    fn knob(&self,ctx:&ToolRead<'_>)->Point{
        let angle=self.options.angle.to_radians();
        self.center+canvas_core::kurbo::Vec2::new(angle.cos(),angle.sin())*(HANDLE_RADIUS/ctx.view.scale)
    }

    fn render(&self,ctx:&ToolRead<'_>,editing:bool,selected:bool,badge:Point,out:&mut Vec<Primitive>){
        if !editing&&(!self.options.enabled||!self.options.show){return;}
        let accent=ctx.construction_accent();
        let mut primary=vec![];
        let mut secondary=vec![];
        let angle=self.options.angle;
        match self.options.mode {
            Mode::Axis=>dashed_ray(self.center,angle,true,self.options.radius,ctx,&mut primary),
            Mode::Point=>{},
            Mode::Radial if self.options.half_turn()=>{},
            Mode::Radial|Mode::Kaleidoscope=>{
                let angles=self.rotations();
                for (i,offset) in angles.into_iter().enumerate(){
                    dashed_ray(self.center,angle+offset,false,self.options.radius,ctx,if i==0{&mut primary}else{&mut secondary});
                    if self.options.mode==Mode::Kaleidoscope {
                        let shift=180./f64::from(self.options.sectors);
                        dashed_ray(self.center,angle+offset+shift,false,self.options.radius,ctx,&mut secondary);
                    }
                }
            },
        }
        if self.options.radius>0. {
            let r=self.options.radius;
            let steps=((r*ctx.view.scale*0.24).round() as usize).clamp(20,256);
            for i in 0..steps{
                let p=|v:f64|{
                    let a=std::f64::consts::TAU*v/steps as f64;
                    self.center+canvas_core::kurbo::Vec2::new(r*a.cos(),r*a.sin())
                };
                secondary.extend([Move(p(i as f64)),Line(p(i as f64+0.56))]);
            }
        }
        let opacity=if editing&&!selected{0.6}else{1.};
        for (commands,alpha) in [(primary,0.65),(secondary,0.32)] {
            if !commands.is_empty(){
                out.push(Primitive::Path{commands,fill:None,stroke:Some(Stroke{color:accent,width:1./ctx.view.scale,opacity:alpha*opacity})});
            }
        }
        if badge!=self.center{
            out.push(glyph(vec![Move(self.center),Line(badge)],accent,1./ctx.view.scale,None,0.72));
        }
        badge_marker(badge,self.number,selected,ctx,out);
        if editing&&selected&&!self.options.half_turn()&&self.options.mode!=Mode::Point {
            let knob=self.knob(ctx);
            out.push(glyph(vec![Move(self.center),Line(knob)],accent,1.3/ctx.view.scale,None,0.82));
            out.push(circle_marker(knob,6.,ctx,accent,None));
            let screen=ctx.view.to_screen(knob);
            let side=if screen.x+60.<ctx.screen_extent[0]{1.}else{-1.};
            let pos=ctx.view.to_document(Point::new(screen.x+side*25.,screen.y));
            out.push(Primitive::OverlayLabel{position:pos,text:format!("{:.0}°",self.options.angle.round().rem_euclid(360.)),
                size:11./ctx.view.scale,color:Color(33,67,118)});
        }
    }
}

fn glyph(commands:Vec<canvas_core::PathCommand>,color:Color,width:f64,fill:Option<Color>,opacity:f64)->Primitive{
    Primitive::Path{commands,fill,stroke:Some(Stroke{color,width,opacity})}
}
fn circle_marker(center:Point,r:f64,ctx:&ToolRead<'_>,color:Color,fill:Option<Color>)->Primitive{
    let r=r/ctx.view.scale;
    let mut commands=vec![Move(Point::new(center.x+r,center.y))];
    for i in 1..24 {
        let a=std::f64::consts::TAU*f64::from(i)/24.;
        commands.push(Line(Point::new(center.x+r*a.cos(),center.y+r*a.sin())));
    }
    commands.push(canvas_core::PathCommand::Close);
    glyph(commands,color,1.5/ctx.view.scale,fill,1.)
}

const DIGITS:[&[&[(f64,f64)]];10]=[
    &[&[(1.,0.),(4.,0.),(5.,1.),(5.,7.),(4.,8.),(1.,8.),(0.,7.),(0.,1.),(1.,0.)]],
    &[&[(0.,2.),(2.5,0.),(2.5,8.)],&[(0.,8.),(5.,8.)]],
    &[&[(0.,1.),(1.,0.),(4.,0.),(5.,1.),(5.,3.),(0.,7.),(0.,8.),(5.,8.)]],
    &[&[(0.,0.),(4.,0.),(5.,1.),(5.,3.),(4.,4.),(2.,4.)],&[(4.,4.),(5.,5.),(5.,7.),(4.,8.),(0.,8.)]],
    &[&[(4.,8.),(4.,0.),(0.,5.),(5.,5.)]],
    &[&[(5.,0.),(0.,0.),(0.,4.),(4.,4.),(5.,5.),(5.,7.),(4.,8.),(0.,8.)]],
    &[&[(5.,0.),(2.,0.),(0.,2.),(0.,7.),(1.,8.),(4.,8.),(5.,7.),(5.,5.),(4.,4.),(0.,4.)]],
    &[&[(0.,0.),(5.,0.),(2.,8.)]],
    &[&[(1.,4.),(0.,3.),(0.,1.),(1.,0.),(4.,0.),(5.,1.),(5.,3.),(4.,4.),
         (5.,5.),(5.,7.),(4.,8.),(1.,8.),(0.,7.),(0.,5.),(1.,4.),(4.,4.)]],
    &[&[(0.,8.),(3.,8.),(5.,6.),(5.,1.),(4.,0.),(1.,0.),(0.,1.),(0.,3.),(1.,4.),(5.,4.)]],
];
fn badge_marker(center:Point,number:u8,selected:bool,ctx:&ToolRead<'_>,out:&mut Vec<Primitive>){
    let accent=ctx.construction_accent();
    let Color(r,g,b)=accent;
    let contrast=if u32::from(r)+u32::from(g)+u32::from(b)>390{Color(22,28,44)}else{Color(250,251,255)};
    let (fill,ink)=if selected{(accent,contrast)}else{(contrast,accent)};
    out.push(circle_marker(center,if selected{11.}else{10.},ctx,accent,Some(fill)));
    let name=GUIDE_LABELS[usize::from(number-1)].as_bytes();
    let screen=ctx.view.to_screen(center);
    let half=(name.len() as f64*7.-2.)/2.;
    let mut commands=vec![];
    for (i,d) in name.iter().enumerate(){
        for contour in DIGITS[usize::from(*d-b'0')]{
            for (j,(x,y)) in contour.iter().enumerate(){
                let p=ctx.view.to_document(Point::new(screen.x+x+i as f64*7.-half,screen.y+y-4.));
                commands.push(if j==0{Move(p)}else{Line(p)});
            }
        }
    }
    out.push(glyph(commands,ink,1.35/ctx.view.scale,None,1.));
}

/// Clip the ray before generating screen-spaced dashes. A pivot offscreen
/// must not produce an unbounded allocation or hide a guide crossing the view.
fn dashed_ray(center:Point,angle:f64,both:bool,radius:f64,ctx:&ToolRead<'_>,out:&mut Vec<canvas_core::PathCommand>){
    let a=angle.to_radians();
    let axis=canvas_core::kurbo::Vec2::new(a.cos(),a.sin())/ctx.view.scale;
    let p=ctx.view.to_screen(center);
    let direction=ctx.view.to_screen(center+axis)-p;
    let mut t0=if both{f64::NEG_INFINITY}else{0.};
    let mut t1=f64::INFINITY;
    if radius>0.{let bound=radius*ctx.view.scale;t0=t0.max(-bound);t1=t1.min(bound);}
    for (p,d,max) in [(p.x,direction.x,ctx.screen_extent[0]),(p.y,direction.y,ctx.screen_extent[1])] {
        if d.abs()<1e-8{if !(0. ..=max).contains(&p){return;}}
        else {
            let x=-p/d;
            let y=(max-p)/d;
            t0=t0.max(x.min(y)); t1=t1.min(x.max(y));
        }
    }
    if !t0.is_finite()||!t1.is_finite()||t1<=t0{return;}
    let mut t=(t0/13.).floor()*13.;
    for _ in 0..4096 {
        if t>=t1{break;}
        let end=(t+7.).min(t1);
        let start=t.max(t0);
        if end>start { out.extend([Move(center+axis*start),Line(center+axis*end)]); }
        t+=13.;
    }
}

fn decode(schema:u32,payload:&Value)->Result<Guide>{
    if schema!=1{return Err("unsupported symmetry guide schema".into());}
    let mut guide=Guide::deserialize(payload)?;
    guide.validate()?;
    guide.options=guide.options.normalized();
    Ok(guide)
}

struct SymmetryGuide;
impl ObjectType for SymmetryGuide {
    fn id(&self)->&'static str{TYPE}
    fn validate(&self,s:u32,p:&Value)->Result<()>{decode(s,p).map(|_|())}
    fn render(&self,_:u32,_:&Value,_:&mut Vec<Primitive>)->Result<()>{Ok(())}
    fn reference_only(&self)->bool{true}
    fn brush_replication(&self)->Option<&dyn BrushReplication>{Some(self)}
}
type GuideSet=Vec<(u64,Guide)>;

fn near(a:Transform,b:Transform)->bool{
    a.0.iter().zip(b.0).all(|(a,b)|(a-b).abs()<1e-8)
}

fn parent_charts(id:u64,guides:&[(u64,Guide)])->Result<Vec<Transform>>{
    fn gather(id:u64,guides:&[(u64,Guide)],path:&mut Vec<u64>)->Result<Vec<Transform>>{
        if path.contains(&id){return Err("symmetry guides cannot repeat through a cycle".into());}
        let Some((_,guide))=guides.iter().find(|(key,_)|*key==id)else{return Ok(vec![Transform::default()]);};
        let Some(parent)=guide.parent.and_then(|pid|guides.iter().find(|(key,_)|*key==pid))else{
            return Ok(vec![Transform::default()]);
        };
        path.push(id);
        let ancestors=gather(parent.0,guides,path)?;
        path.pop();
        let sectors=parent.1.placements();
        if (sectors.len()+1).saturating_mul(ancestors.len())>MAX_BRUSH_PLACEMENTS{
            return Err("reduce symmetry sectors: nesting would produce too many copies".into());
        }
        let mut charts=vec![];
        for outer in ancestors{
            for local in std::iter::once(Transform::default()).chain(sectors.iter().copied()){
                let world=local.then(outer);
                if !charts.iter().any(|t|near(*t,world)){charts.push(world);}
            }
        }
        Ok(charts)
    }
    gather(id,guides,&mut vec![])
}

fn plans(id:u64,guide:&Guide,guides:&[(u64,Guide)])->Result<Vec<BrushRecipe>>{
    if !guide.options.enabled{return Ok(vec![]);}
    let charts=parent_charts(id,guides)?;
    let local=guide.placements();
    if (local.len()+1).saturating_mul(charts.len())>MAX_BRUSH_PLACEMENTS{
        return Err("reduce symmetry sectors: nesting would produce too many copies".into());
    }
    let mut placements=vec![];
    for chart in &charts{
        for internal in std::iter::once(Transform::default()).chain(local.iter().copied()){
            let world=internal.then(*chart);
            if !placements.iter().any(|t|near(*t,world)){placements.push(world);}
        }
    }
    let mut recipes=Vec::with_capacity(charts.len());
    for chart in charts{
        let center=chart.apply(guide.center);
        let inv=chart.inverse().ok_or("invalid symmetry instance")?;
        let copies=placements.iter().map(|world|inv.then(*world)).filter(|t|!near(*t,Transform::default())).collect();
        let scope=if guide.options.radius==0.{BrushScope::Page}else{BrushScope::Disk{center,radius:guide.options.radius}};
        recipes.push(BrushRecipe{scope,copies});
    }
    Ok(recipes)
}
fn decode_peers(peers:&[&Object])->Result<GuideSet>{
    peers.iter().copied().filter(|o|o.type_id==TYPE).map(|o|Ok((o.id,Guide::from_object(o)?))).collect()
}
fn render_repeats(id:u64,guide:&Guide,guides:&[(u64,Guide)],ctx:&ToolRead<'_>,editing:bool,out:&mut Vec<Primitive>)->Result<()> {
    if !editing&&(!guide.options.enabled||!guide.options.show){return Ok(());}
    for chart in parent_charts(id,guides)?.into_iter().skip(1){
        let mut copy=guide.clone();
        copy.center=chart.apply(guide.center);
        copy.options.mode=Mode::Point; // only the instance badge and circular boundary
        copy.render(ctx,editing,false,copy.center,out);
    }
    Ok(())
}
impl BrushReplication for SymmetryGuide {
    fn recipes(&self,object:&Object,peers:&[&Object])->Result<Vec<BrushRecipe>>{
        plans(object.id,&Guide::from_object(object)?,&decode_peers(peers)?)
    }
    fn overlay(&self,object:&Object,peers:&[&Object],ctx:&ToolRead<'_>,out:&mut Vec<Primitive>)->Result<()>{
        let guides=decode_peers(peers)?;
        if let Some((id,guide))=guides.iter().find(|(id,_)|*id==object.id){
            let peers:Vec<_>=guides.iter().filter(|(_,g)|g.options.enabled&&g.options.show).map(|(_id,g)|g).collect();
            guide.render(ctx,false,false,badge_position(guide,&peers,ctx),out);
            render_repeats(*id,guide,&guides,ctx,false,out)?;
        }
        Ok(())
    }
}

struct SymmetryTool;
fn objects<'a>(ctx:&ToolRead<'a>)->Vec<&'a Object>{
    ctx.document.objects().iter().filter(|o|o.type_id==TYPE).collect()
}
fn selected<'a>(ctx:&ToolRead<'a>)->Option<&'a Object>{
    let id=ctx.settings["selected"].as_u64();
    let all=objects(ctx);
    all.iter().copied().find(|o|Some(o.id)==id).or_else(||all.last().copied())
}
fn placing(ctx:&ToolRead<'_>)->bool{ctx.settings["draft"].is_object()}
fn draft_parent(ctx:&ToolRead<'_>)->Option<u64>{ctx.settings["draft_parent"].as_u64()}
fn inherits(child:u64,ancestor:u64,ctx:&ToolRead<'_>)->bool{
    let mut id=child;
    for _ in 0..MAX_GUIDES {
        if id==ancestor{return true;}
        let Some(parent)=ctx.document.object(id).filter(|o|o.type_id==TYPE).and_then(|o|o.payload["parent"].as_u64())else{return false;};
        id=parent;
    }
    true
}
fn validate_hierarchy(ctx:&ToolRead<'_>)->Result<()>{
    let guides=decode_peers(&objects(ctx))?;
    for (id,guide) in &guides {
        parent_charts(*id,&guides)?;
        plans(*id,guide,&guides)?;
    }
    Ok(())
}
fn parent_allowed(parent:u64,child:Option<u64>,ctx:&ToolRead<'_>)->bool{
    ctx.document.object(parent).is_some_and(|o|o.type_id==TYPE)
        && child.is_none_or(|id|!inherits(parent,id,ctx))
}
fn current_default<'a>(ctx:&ToolRead<'a>)->&'a Value{ctx.settings.get("defaults").unwrap_or(&Value::Null)}
fn state<'a>(ctx:&'a mut ToolContext<'_>)->&'a mut serde_json::Map<String,Value>{
    if !ctx.settings.is_object(){*ctx.settings=json!({});}
    ctx.settings.as_object_mut().expect("settings object")
}
fn guide_number(object:&Object)->u8{object.payload["number"].as_u64().unwrap_or(1) as u8}
fn next_number(ctx:&ToolRead<'_>)->Result<u8>{
    let all=objects(ctx);
    (1..=MAX_GUIDES).find(|n|!all.iter().any(|o|guide_number(o)==*n))
        .ok_or_else(||"symmetry guide limit reached".into())
}
fn badge_position(guide:&Guide,peers:&[&Guide],ctx:&ToolRead<'_>)->Point{
    // Concentric guides are valid. Fan their numbered handles without
    // changing the logical pivot or hiding the other selectable number.
    let mut numbers:Vec<_>=peers.iter().filter(|g|(g.center-guide.center).hypot()*ctx.view.scale<0.5)
        .map(|g|g.number).collect();
    if numbers.len()<=1{return guide.center;}
    numbers.sort_unstable();
    let index=numbers.iter().position(|n|*n==guide.number).unwrap_or(0);
    let shift=(index as f64-(numbers.len()-1) as f64/2.)*25.;
    let screen=ctx.view.to_screen(guide.center);
    ctx.view.to_document(Point::new(screen.x+shift,screen.y))
}
fn render_editing(guides:&[(u64,Guide)],selected:Option<u64>,ctx:&ToolRead<'_>,out:&mut Vec<Primitive>)->Result<()>{
    let peers:Vec<_>=guides.iter().map(|(_,g)|g).collect();
    for (id,g) in guides.iter().filter(|(id,_)|Some(*id)!=selected).chain(guides.iter().filter(|(id,_)|Some(*id)==selected)){
        g.render(ctx,true,Some(*id)==selected,badge_position(g,&peers,ctx),out);
        render_repeats(*id,g,guides,ctx,true,out)?;
    }
    Ok(())
}
fn visible_guides(ctx:&ToolRead<'_>)->Result<Vec<(u64,Guide)>>{
    objects(ctx).into_iter().filter(|o|ctx.document.layers().iter().any(|l|l.id==o.layer&&l.visible))
        .map(|o|Ok((o.id,Guide::from_object(o)?))).collect()
}
fn parameters()->Vec<Parameter>{
    let choice=|k:&'static str|json!(k);
    vec![
        Parameter::choice("mode","Symmetry",choice("axis"),vec![
            ("Reflect",choice("axis")),("Rotate",choice("radial")),("Rotate + reflect",choice("kaleidoscope")),
        ]).quick("M 12 3 V 21 M 8 7 L 3 12 L 8 17 Z M 16 7 L 21 12 L 16 17 Z")
          .describe("Reflect across an axis, rotate around the pivot, or reflect each rotated copy."),
        Parameter::number("angle","Orientation (°)",90.,0.,360.,&[])
            .marks(canvas_core::CARDINAL_ANGLE_MARKS).snap_marks()
            .quick("M 4 18 H 20 M 4 18 L 17 5 M 10 18 Q 10 16 8 14")
            .describe("Orientation of the axis or the starting spoke."),
        Parameter::number("sectors","Sectors",6.,2.,f64::from(MAX_SECTORS),&[]).integer()
            .marks(&[(2.,"2 · Half-turn"),(6.,"6"),(12.,"12")])
            .quick("M 12 3 V 21 M 3 12 H 21 M 6 6 L 18 18 M 18 6 L 6 18")
            .describe("Includes the original. Two sectors with an even step give point symmetry."),
        Parameter::number("step","Angle step (°)",0.,0.,359.,&[])
            .marks(&[(0.,"Even"),(60.,"60°"),(90.,"90°"),(180.,"180°")]).snap_marks()
            .advanced().visible_when("mode",json!("radial")).describe("Zero evenly divides 360°. Any other value sets the step between copies."),
        Parameter::number("radius","Radius",0.,0.,MAX_RADIUS,&[]).quick("M 12 3 A 9 9 0 1 1 12 21 A 9 9 0 1 1 12 3 M 12 12 H 21")
            .describe("Brush stroke start must be inside this radius. Zero uses the whole page. Smaller overlapping guides win."),
        Parameter::toggle("enabled","Mirror new ink",true).quick("M 8 4 H 16 V 20 H 8 Z M 12 4 V 20"),
        Parameter::toggle("show","Show guides while drawing",true).advanced(),
    ]
}
fn option_values(ctx:&ToolRead<'_>)->Result<Value>{
    if let Some(draft)=ctx.settings.get("draft").filter(|v|v.is_object()){return Ok(draft.clone());}
    if let Some(o)=selected(ctx){
        return Ok(serde_json::to_value(Guide::from_object(o)?.options)?);
    }
    resolve_parameters(&parameters(),current_default(ctx))
}
fn parse_options(v:&Value)->Result<Options>{
    let n=|key:&str|v[key].as_f64().ok_or("invalid symmetry number");
    Ok(Options {
        mode:Mode::deserialize(&v["mode"])?,
        angle:n("angle")?,sectors:n("sectors")? as u8,step:n("step")?,radius:n("radius")?,
        enabled:v["enabled"].as_bool().ok_or("invalid enabled value")?,
        show:v["show"].as_bool().ok_or("invalid visibility value")?,
    })
}
fn action(id:Option<u64>,mut g:Guide,ctx:&mut ToolContext<'_>)->Result<()>{
    if let Some(id)=id{
        let prior=ctx.document.editable_object(id).filter(|o|o.type_id==TYPE).ok_or("symmetry guide is not editable")?;
        g.number=guide_number(prior);
        g.validate()?;
        ctx.document.set_payload(id,serde_json::to_value(g)?)?;
        ctx.document.set_transform(id,Transform::default())?;
        state(ctx).insert("selected".into(),json!(id));
    }else{
        g.number=next_number(&ctx.read())?;
        g.validate()?;
        let id=ctx.document.insert(ctx.layer,TYPE,1,serde_json::to_value(g)?)?;
        let state=state(ctx);
        state.insert("selected".into(),json!(id));
        state.remove("draft");
        state.remove("draft_parent");
    }
    validate_hierarchy(&ctx.read())
}
fn row_action(label:&str,icon:&str,input:Value,enabled:bool,selected:bool)->RowAction{
    RowAction{label:label.into(),icon:icon.into(),input,enabled,selected,text:None,confirm:None}
}
impl Tool for SymmetryTool {
    fn scenarios(&self)->Result<Vec<canvas_core::ToolScenario>> {
        use canvas_core::{POINTER_DEVICES,ScenarioStep,ToolScenario,scenario_gesture};
        Ok(POINTER_DEVICES.iter().map(|&device|ToolScenario{
            method:"gesture".into(),device:device.into(),steps:vec![
                scenario_gesture(device,&[Point::new(120.,120.),Point::new(120.,220.)]),
                scenario_gesture(device,&[Point::new(120.,120.),Point::new(145.,155.)]),
                ScenarioStep::Check(|e|{
                    let [o]=e.document().objects() else{return Err("expected one moved symmetry guide".into());};
                    let guide=Guide::from_object(o)?;
                    if o.type_id!=TYPE||guide.number!=1||guide.center!=Point::new(145.,155.){
                        return Err("the symmetry guide did not move with its badge".into());
                    }
                    Ok(())
                }),
            ],
        }).collect())
    }
    fn id(&self)->&'static str{TOOL}
    fn label(&self)->&'static str{"Symmetry"}
    fn surfaces(&self)->&'static [&'static str]{&[SIDEBAR_SURFACE,WHEEL_SURFACE]}
    fn icon(&self)->Option<&'static str>{Some("M 12 3 V 21 M 8 7 L 3 12 L 8 17 Z M 16 7 L 21 12 L 16 17 Z")}
    fn group(&self)->Option<ToolGroup>{Some(ToolGroup{id:"canvas.construction.references",label:"Construction guides"})}
    fn authoring_context(&self)->Option<AuthoringContext>{Some(AuthoringContext::Construction)}
    fn gesture(&self)->Option<&dyn GestureTool>{Some(self)}
    fn has_menu(&self)->bool{true}
    fn touch_target(&self,_:&ToolRead<'_>,_:Point)->Result<bool>{Ok(true)}
    fn parameter_panel(&self,ctx:&ToolRead<'_>)->Result<Option<ParameterPanel>>{
        let mut values=option_values(ctx)?;
        let mut params=parameters();
        if let Some(current)=selected(ctx).filter(|_|!placing(ctx)){
            let number=guide_number(current);
            let mut numbers:Vec<_>=objects(ctx).into_iter().map(guide_number).collect();
            numbers.sort_unstable();numbers.dedup();
            let choices=numbers.into_iter().map(|n|(GUIDE_LABELS[usize::from(n-1)],json!(n))).collect();
            params.insert(0,Parameter::choice("guide","Guide",json!(number),choices)
                .quick("M 12 3 A 9 9 0 1 1 12 21 A 9 9 0 1 1 12 3 M 10 10 L 12 8 V 16")
                .describe("Select a numbered guide to edit. The smallest eligible radius still decides which guide is used when drawing."));
            values["guide"]=json!(number);
        }
        let child=selected(ctx).filter(|_|!placing(ctx));
        let current=if placing(ctx){draft_parent(ctx)}else{child.and_then(|o|o.payload["parent"].as_u64())};
        let mut choices=vec![("None",json!(""))];
        let mut all=objects(ctx);
        all.sort_by_key(|o|guide_number(o));
        for o in all {
            if parent_allowed(o.id,child.map(|c|c.id),ctx){
                choices.push((PARENT_LABELS[usize::from(guide_number(o)-1)],json!(o.id.to_string())));
            }
        }
        if choices.len()>1{
            let value=current.filter(|id|parent_allowed(*id,child.map(|c|c.id),ctx))
                .map_or_else(String::new,|id|id.to_string());
            params.push(Parameter::choice("repeat_with","Repeat with",json!(value),choices)
                .quick("M 4 7 H 10 V 13 H 4 Z M 14 11 H 20 V 17 H 14 Z M 10 10 H 13 L 16 11")
                .describe("Repeat this guide and its entire motif in every copy of the parent guide."));
            values["repeat_with"]=json!(value);
        }
        let mode=values["mode"].as_str().unwrap_or("axis").to_owned();
        if mode=="radial"&&values["sectors"]==2&&matches!(values["step"].as_f64(),Some(0.|180.)){
            params.retain(|p|p.key!="angle");
            if let Some(fields)=values.as_object_mut(){fields.remove("angle");}
        }
        if !matches!(mode.as_str(),"radial"|"kaleidoscope"){
            params.retain(|p|p.key!="sectors");
            if let Some(fields)=values.as_object_mut(){fields.remove("sectors");}
        }
        let mut panel=ParameterPanel::new(params,&values)?;
        if let Some(panel)=panel.as_mut(){
            panel.title=Some(if placing(ctx){"New symmetry guide".into()}
                else if let Some(o)=selected(ctx){format!("Symmetry guide {}",guide_number(o))}
                else{"Symmetry".into()});
        }
        Ok(panel)
    }
    fn row_panel(&self,ctx:&ToolRead<'_>)->Result<Option<RowPanel>>{
        let active=selected(ctx).map(|o|o.id).filter(|_|!placing(ctx));
        let mut rows=vec![];
        let mut all=objects(ctx);
        all.sort_by_key(|o|guide_number(o));
        for o in all {
            let g=Guide::from_object(o)?;
            let mode=match g.options.mode{
                Mode::Axis=>"Reflect",Mode::Point=>"Half-turn",Mode::Radial if g.options.half_turn()=>"Half-turn",
                Mode::Radial=>"Rotate",Mode::Kaleidoscope=>"Rotate + reflect",
            };
            let enabled=g.options.enabled;
            let parent=g.parent.and_then(|id|ctx.document.object(id).filter(|p|p.type_id==TYPE));
            let suffix=parent.map_or_else(String::new,|o|format!(" → {}",guide_number(o)));
            let label=if enabled{format!("{}  ·  {}{}",g.number,mode,suffix)}else{format!("{}  ·  {}{} (off)",g.number,mode,suffix)};
            let editable=ctx.document.editable_object(o.id).is_some();
            rows.push(ActionRow{key:json!(g.number),label,selected:active==Some(o.id),
                primary:Some(json!({"op":"select","id":o.id})),
                actions:vec![
                    row_action(if enabled{"Disable guide"}else{"Enable guide"},"M 12 3 V 11 M 7 6 A 7 7 0 1 0 17 6",json!({"op":"toggle","id":o.id}),editable,enabled),
                    row_action("Remove guide","M 4 6 H 20 M 9 6 V 4 H 15 V 6 M 6 6 L 7 20 H 17 L 18 6",json!({"op":"remove","id":o.id}),editable,false),
                ]});
        }
        let add=if placing(ctx){row_action("Cancel new guide","M 5 5 L 19 19 M 5 19 L 19 5",json!({"op":"cancel"}),true,false)}
            else{row_action("Add guide","M 12 4 V 20 M 4 12 H 20",json!({"op":"add"}),next_number(ctx).is_ok(),false)};
        let mut actions=vec![add];
        if let Some(id)=active.filter(|_|next_number(ctx).is_ok()){
            actions.push(row_action("Add repeated guide","M 5 12 H 19 M 12 5 V 19",json!({"op":"add","parent":id}),true,false));
        }
        Ok(Some(RowPanel{title:"Symmetry guides".into(),actions,rows,reorder:None}))
    }
    fn overlay(&self,ctx:&ToolRead<'_>,out:&mut Vec<Primitive>)->Result<()>{
        render_editing(&visible_guides(ctx)?,selected(ctx).map(|o|o.id).filter(|_|!placing(ctx)),ctx,out)
    }
    fn interaction_status(&self,ctx:&ToolRead<'_>)->Result<Option<InteractionStatus>>{
        let adding=placing(ctx);
        let current=selected(ctx);
        let hint=if adding{
            if parse_options(&option_values(ctx)?)?.half_turn(){"Tap to place the new pivot".into()}
            else{"Tap to place the new pivot · drag to aim the axis".into()}
        }else if let Some(o)=current{
            if Guide::from_object(o)?.options.half_turn(){
                format!("Guide {} · drag to move · hold to edit",guide_number(o))
            }else{
                format!("Guide {} · drag to move · hold to edit · outer handle rotates",guide_number(o))
            }
        }else{
            if parse_options(&option_values(ctx)?)?.half_turn(){"Tap to place the pivot".into()}
            else{"Tap to place the pivot · drag to aim the axis".into()}
        };
        let secondary=if adding{Some(MenuChoice{label:"Cancel add".into(),input:json!({"op":"cancel"})})}
            else if current.is_some()&&next_number(ctx).is_ok(){Some(MenuChoice{label:"Add guide".into(),input:json!({"op":"add"})})}else{None};
        Ok(Some(InteractionStatus{hint,pending:false,cancel:None,back:None,confirm:None,
            accept_adjustment:None,secondary}))
    }
    fn hold_settings(&self,ctx:&ToolRead<'_>,at:Point)->Result<Option<Value>>{
        if placing(ctx){return Ok(None);}
        let guides=visible_guides(ctx)?;
        Ok(hit_badge(at,&guides,ctx)?.map(|(id,_,_)|json!({"op":"select","id":id})))
    }
    fn diagnostic_action(&self,input:&Value)->bool{
        input.get("settings").is_some()||matches!(input["op"].as_str(),Some("add"|"cancel"|"select"|"toggle"|"remove"))
    }
    fn apply(&self,ctx:&mut ToolContext<'_>,input:Value)->Result<()>{
        if let Some(patch)=input.get("settings"){
            if let Some(index)=patch["guide"].as_u64(){
                let id=objects(&ctx.read()).into_iter().find(|o|u64::from(guide_number(o))==index)
                    .map(|o|o.id).ok_or("unknown symmetry guide")?;
                let state=state(ctx);
                state.insert("selected".into(),json!(id));
                state.remove("draft");
                state.remove("draft_parent");
                return Ok(());
            }
            if let Some(value)=patch["repeat_with"].as_str(){
                let parent=if value.is_empty(){None}else{Some(value.parse::<u64>()?)};
                let read=ctx.read();
                let child=selected(&read).filter(|_|!placing(&read));
                if parent.is_some_and(|p|!parent_allowed(p,child.map(|c|c.id),&read)){
                    return Err("choose a different parent guide".into());
                }
                let radius=(110./read.view.scale).clamp(1.,MAX_RADIUS);
                if let Some(o)=child{
                    let id=o.id;
                    let mut guide=Guide::from_object(o)?;
                    guide.parent=parent;
                    if parent.is_some()&&guide.options.radius==0.{guide.options.radius=radius;}
                    return action(Some(id),guide,ctx);
                }
                if placing(&read){
                    let mut opts=parse_options(&option_values(&read)?)?;
                    if parent.is_some()&&opts.radius==0.{opts.radius=radius;}
                    let state=state(ctx);
                    state.insert("draft_parent".into(),json!(parent));
                    state.insert("draft".into(),serde_json::to_value(opts)?);
                    return Ok(());
                }
                return Err("place a guide before assigning its parent".into());
            }
            let params=parameters();
            let current=option_values(&ctx.read())?;
            let next=update_parameter_overrides(&params,&current,patch)?;
            let resolved=resolve_parameters(&params,&next)?;
            if placing(&ctx.read()){
                state(ctx).insert("draft".into(),resolved);
            }else if let Some(o)=selected(&ctx.read()){
                let id=o.id;
                let mut guide=Guide::from_object(o)?;
                guide.options=parse_options(&resolved)?;
                action(Some(id),guide,ctx)?;
            }else{
                state(ctx).insert("defaults".into(),resolved);
            }
            return Ok(());
        }
        match input["op"].as_str(){
            Some("add")=>{
                let read=ctx.read();
                next_number(&read)?;
                let first=selected(&read).is_none();
                let parent=input["parent"].as_u64();
                if parent.is_some_and(|p|!parent_allowed(p,None,&read)){return Err("unknown parent guide".into());}
                let mut options=parse_options(&option_values(&read)?)?;
                if !first{
                    options.radius=(120./read.view.scale).clamp(1.,MAX_RADIUS);
                    options.enabled=true;options.show=true;
                }
                let state=state(ctx);
                state.insert("draft_parent".into(),json!(parent));
                state.insert("draft".into(),serde_json::to_value(options)?);
                Ok(())
            },
            Some("cancel")=>{let state=state(ctx);state.remove("draft");state.remove("draft_parent");Ok(())},
            Some("select"|"toggle"|"remove")=>{
                let id=input["id"].as_u64().ok_or("missing symmetry guide id")?;
                let o=ctx.document.object(id).filter(|o|o.type_id==TYPE).ok_or("unknown symmetry guide")?;
                match input["op"].as_str(){
                    Some("select")=>{
                        let state=state(ctx);
                        state.insert("selected".into(),json!(id));
                        state.remove("draft");
                        state.remove("draft_parent");
                        Ok(())
                    },
                    Some("toggle")=>{
                        let mut guide=Guide::from_object(o)?;
                        guide.options.enabled=!guide.options.enabled;
                        action(Some(id),guide,ctx)
                    },
                    _=>{
                        for (child,mut guide) in decode_peers(&objects(&ctx.read()))?{
                            if guide.parent==Some(id){
                                guide.parent=None;
                                if ctx.document.editable_object(child).is_some(){ctx.document.set_payload(child,serde_json::to_value(guide)?)?;}
                            }
                        }
                        ctx.document.remove(id)
                    },
                }
            },
            Some("place")=>action(input["id"].as_u64(),decode(1,&input["guide"])?,ctx),
            _=>Err("unknown symmetry command".into()),
        }
    }
}

fn angle_between(a:Point,b:Point)->Option<f64>{
    let d=b-a;
    (d.hypot()>1e-9).then(||d.y.atan2(d.x).to_degrees().rem_euclid(360.))
}
fn hit_badge<'a>(point:Point,guides:&'a [(u64,Guide)],ctx:&ToolRead<'_>)->Result<Option<(u64,&'a Guide,Transform)>>{
    let peers:Vec<_>=guides.iter().map(|(_,g)|g).collect();
    let mut hit:Option<(f64,u64,&Guide,Transform)>=None;
    for (id,g) in guides{
        for (i,chart) in parent_charts(*id,guides)?.into_iter().enumerate(){
            let at=if i==0{badge_position(g,&peers,ctx)}else{chart.apply(g.center)};
            let distance=(point-at).hypot();
            if distance<=ctx.control_tolerance(12.)&&hit.as_ref().is_none_or(|(best,_,_,_)|distance<*best){
                hit=Some((distance,*id,g,chart));
            }
        }
    }
    Ok(hit.map(|(_,id,g,chart)|(id,g,chart)))
}
impl GestureTool for SymmetryTool {
    fn input(&self,samples:&[PointerSample],ctx:&ToolRead<'_>)->Result<Option<Value>>{
        let (Some(first),Some(last))=(samples.first(),samples.last())else{return Ok(None);};
        let a=ctx.view.to_document(first.position);
        let b=ctx.view.to_document(last.position);
        let moved=(b-a).hypot()>ctx.control_tolerance(4.);
        let selected=selected(ctx).map(|o|o.id).filter(|_|!placing(ctx));
        let guides=visible_guides(ctx)?;
        let badge_hit=if placing(ctx){None}else{hit_badge(a,&guides,ctx)?};
        if let Some((id,g,chart))=badge_hit{
            if !moved{return Ok(Some(json!({"op":"select","id":id})));}
            let inv=chart.inverse().ok_or("invalid symmetry instance")?;
            let mut g=g.clone();g.center+=inv.apply(b)-inv.apply(a);
            g.validate()?;
            return Ok(Some(json!({"op":"place","id":id,"guide":g})));
        }
        let old=selected.and_then(|id|guides.iter().find(|(x,_)|*x==id));
        let (id,mut guide)=match old{
            Some((id,g))=>(Some(*id),g.clone()),
            None=>(None,Guide{number:next_number(ctx)?,parent:draft_parent(ctx),center:a,options:parse_options(&option_values(ctx)?)?}),
        };
        let grabbed_knob=old.is_some()&&!guide.options.half_turn()&&(a-guide.knob(ctx)).hypot()<=ctx.control_tolerance(12.);
        if grabbed_knob{
            if !moved{return Ok(None);}
            if let Some(angle)=angle_between(guide.center,b){guide.options.angle=angle;}
        }else{
            // An empty-canvas tap is not an edit to the current guide.
            // Placement is explicit after the first guide already exists.
            if selected.is_some(){return Ok(None);}
            guide.center=a;
            if moved&&!guide.options.half_turn(){
                if let Some(angle)=angle_between(a,b){guide.options.angle=angle;}
            }
        }
        guide.validate()?;
        Ok(Some(json!({"op":"place","id":id,"guide":guide})))
    }
    fn preview(&self,ctx:&ToolRead<'_>,input:&Value)->Result<GesturePreview>{
        let mut p=GesturePreview::new(ctx.view);
        p.replace_overlay=true;
        let mut guides=visible_guides(ctx)?;
        let mut current=input["id"].as_u64();
        if input["op"]=="place"{
            let g=decode(1,&input["guide"])?;
            if let Some((_,old))=guides.iter_mut().find(|(id,_)|Some(*id)==current){*old=g;}
            else{guides.push((0,g));current=Some(0);}
        }
        render_editing(&guides,current,ctx,&mut p.paths)?;
        Ok(p)
    }
}
pub fn register(r:&mut phenix_plugin::Registrar)->std::result::Result<(),phenix_plugin::Failure>{
    r.add(ObjectContribution(Box::new(SymmetryGuide)))?;
    r.add(ToolContribution(Box::new(SymmetryTool)))?;
    Ok(())
}


#[cfg(test)]
mod minimum_parameters_tests {
    use super::*;
    #[test]
    fn legacy_point_guide_and_even_two_sector_rotation_have_identical_ink_transforms()->Result<()>{
        let legacy=json!({"center":{"x":14.,"y":21.},"options":{
            "mode":"point","angle":97.,"sectors":9,"step":26.,"enabled":true,"show":true
        }});
        let saved=decode(1,&legacy)?;
        assert!(saved.options.half_turn());
        assert_eq!(saved.placements(),vec![Transform([-1.,0.,0.,-1.,28.,42.])]);
        let two=parse_options(&resolve_parameters(&parameters(),&json!({"mode":"radial","sectors":2}))?)?;
        let current=Guide{options:two,..saved.clone()};
        assert_eq!(current.placements(),saved.placements());
        assert_eq!(serde_json::to_value(current)?["options"]["mode"],"radial");
        assert!(resolve_parameters(&parameters(),&json!({"mode":"point"})).is_err());
        Ok(())
    }
}
