//! Circle and ellipse trims. Endpoint bearings are measured about the local
//! centre rather than exposing the ellipse's eccentric parameter to the user.
use canvas_core::{
    CanvasControl, Capture, CaptureFlow, Color, Construction, Curve, EllipticArc, GeometryProperty,
    GeometryProvider, ObjectDraft, ObjectType, Parameter, PathCommand, PayloadEditing, Point,
    Primitive, PropertyChange, PropertySubject, Result, Stroke, Transform,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::f64::consts::{FRAC_PI_2, TAU};

pub const CIRCULAR_TOOL: &str = "phenix.geometry.construct.arc";
pub const ELLIPTICAL_TOOL: &str = "phenix.geometry.construct.elliptical-arc";
const CIRCULAR: &str = "phenix.geometry.guide.arc";
const ELLIPTICAL: &str = "phenix.geometry.guide.elliptical-arc";
const START: &str = "start";
const END: &str = "end";
const SWEEP: &str = "sweep_direction";
const ICON: &str = "M 3 16 A 10 8 0 0 1 21 9 M 3 16 h .01 M 21 9 h .01";
const ANGLE_ICON: &str = "M 5 19 H 20 M 5 19 L 16 6 M 11 19 Q 11 15 9 14";
const CLOCKWISE_ICON: &str = "M 6 16 A 7 7 0 1 1 18 17 L 18 12 M 18 17 H 13";
const COUNTERCLOCKWISE_ICON: &str = "M 18 16 A 7 7 0 1 0 6 17 L 6 12 M 6 17 H 11";
const MIN_SWEEP: f64 = 1e-7;

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
struct Trim {
    center: Point,
    x_radius: f64,
    y_radius: f64,
    start: f64,
    end: f64,
    clockwise: bool,
}
impl Trim {
    fn directed_travel(self) -> f64 {
        // Canvas +Y points down. Positive local bearings are clockwise.
        let (a, b) = if self.clockwise {(self.start, self.end)} else {(self.end, self.start)};
        (b-a).rem_euclid(360.)
    }
    fn eccentric_angle(self, bearing: f64) -> f64 {
        let (s, c) = bearing.to_radians().sin_cos();
        // Scale the direction into the unit circle without changing its bearing.
        (self.x_radius*s).atan2(self.y_radius*c)
    }
    fn interval(self) -> (f64, f64) {
        let a = self.eccentric_angle(self.start);
        let b = self.eccentric_angle(self.end);
        let sweep = if self.clockwise {(b-a).rem_euclid(TAU)} else {-(a-b).rem_euclid(TAU)};
        (a, sweep)
    }
    fn support(self, start: f64, sweep: f64) -> Result<EllipticArc> {
        EllipticArc::new(self.center, Point::new(self.x_radius,0.), Point::new(0.,self.y_radius), start, sweep)
    }
    fn curve(self) -> Result<EllipticArc> {
        let (start,sweep) = self.interval();
        Ok(self.support(start,sweep)?.with_support_coordinates())
    }
    fn valid(self, circular: bool) -> Result<()> {
        let c = self.center;
        if ![c.x,c.y,self.x_radius,self.y_radius,self.start,self.end,
                c.x-self.x_radius,c.x+self.x_radius,c.y-self.y_radius,c.y+self.y_radius]
                .iter().all(|v| v.is_finite())
            || self.x_radius <= 0. || self.y_radius <= 0.
            || (circular && self.x_radius != self.y_radius)
            || !(0. ..360.).contains(&self.start) || !(0. ..360.).contains(&self.end)
            || !(MIN_SWEEP..360.-MIN_SWEEP).contains(&self.directed_travel()) {
            return Err("Arc needs positive radii and two different angular bounds".into());
        }
        let (_,sweep)=self.interval();
        if sweep==0.||sweep.abs()>=TAU{return Err("Arc bounds are too close for this ellipse".into());}
        self.curve()?;
        Ok(())
    }
    fn with_angle(mut self, key: &str, angle: f64) -> Result<Self> {
        if !angle.is_finite(){return Err("Enter a finite angle".into());}
        match key {
            START => self.start = angle.rem_euclid(360.),
            END => self.end = angle.rem_euclid(360.),
            _ => return Err("Unknown arc bound".into()),
        }
        Ok(self)
    }
    fn to_value(self,circular:bool)->Result<Value>{
        self.valid(circular)?;
        Ok(serde_json::to_value(self)?)
    }
    fn at(self, angle: f64) -> Point {
        let (s,c)=angle.sin_cos();
        Point::new(self.center.x+self.x_radius*c,self.center.y+self.y_radius*s)
    }
    fn derivative(self, angle: f64) -> kurbo::Vec2 {
        let (s,c)=angle.sin_cos();
        kurbo::Vec2::new(-self.x_radius*s,self.y_radius*c)
    }
    fn commands(self) -> Vec<PathCommand> {
        let (start,sweep)=self.interval();
        let segments=(sweep.abs()/FRAC_PI_2).ceil() as usize;
        let delta=sweep/(segments as f64);
        let mut commands=Vec::with_capacity(segments+1);
        commands.push(PathCommand::Move(self.at(start)));
        for i in 0..segments {
            let a=start+i as f64*delta;
            let b=a+delta;
            let k=(4./3.)*(delta/4.).tan();
            let pa=self.at(a);
            let pb=self.at(b);
            let da=self.derivative(a)*k;
            let db=self.derivative(b)*k;
            commands.push(PathCommand::Cubic(pa+da,pb-db,pb));
        }
        commands
    }
    fn ghost_guides(self) -> Vec<(Point,Point)> {
        let (start,sweep)=self.interval();
        // Dashes trace the complementary support only, so they cannot
        // brighten or duplicate the selected solid arc.
        let complement = sweep.signum()*TAU-sweep;
        let spans=(complement.abs().to_degrees()/9.).ceil() as usize;
        let a = start+sweep;
        let mut guides=Vec::with_capacity(spans+2);
        for i in 0..spans{
            let lo=i as f64/spans as f64;
            let hi=(i as f64+0.63)/spans as f64;
            guides.push((self.at(a+lo*complement),self.at(a+hi*complement)));
        }
        guides.push((self.center,self.at(start)));
        guides.push((self.center,self.at(start+sweep)));
        guides
    }
}
#[derive(Clone, Copy)]
struct ArcShape { circular:bool }
impl ArcShape{
    fn payload(self,schema:u32,value:&Value)->Result<Trim>{
        if schema!=1{return Err("Unsupported arc schema".into());}
        let p:Trim=serde_json::from_value(value.clone())?;
        p.valid(self.circular)?;
        Ok(p)
    }
}
impl ObjectType for ArcShape {
    fn id(&self)->&'static str{if self.circular{CIRCULAR}else{ELLIPTICAL}}
    fn validate(&self,s:u32,p:&Value)->Result<()>{self.payload(s,p).map(|_|())}
    fn geometry(&self)->Option<&dyn GeometryProvider>{Some(self)}
    fn editing(&self)->Option<&dyn PayloadEditing>{Some(self)}
    fn render(&self,s:u32,p:&Value,out:&mut Vec<Primitive>)->Result<()>{
        out.push(Primitive::Path{commands:self.payload(s,p)?.commands(),fill:None,
            stroke:Some(Stroke{color:Color(36,107,93),width:2.,opacity:1.})});
        Ok(())
    }
}
impl GeometryProvider for ArcShape{
    fn anchor_names(&self)->&[&str]{&[START,END,"center"]}
    fn curve_names(&self)->&[&str]{&["arc"]}
    fn anchors(&self,s:u32,p:&Value)->Result<Vec<Point>>{
        let p=self.payload(s,p)?;
        let c=p.curve()?;
        Ok(vec![c.point_at(0.),c.point_at(1.),p.center])
    }
    fn curves(&self,s:u32,p:&Value)->Result<Vec<Box<dyn Curve>>>{
        Ok(vec![Box::new(self.payload(s,p)?.curve()?)])
    }
    fn snap_bounds(&self,s:u32,p:&Value)->Result<Option<[f64;4]>>{
        let t=self.payload(s,p)?;
        Ok(Some([t.center.x-t.x_radius,t.center.y-t.y_radius,t.center.x+t.x_radius,t.center.y+t.y_radius]))
    }
    fn continuation_direction(&self,s:u32,p:&Value,feature:&canvas_core::FeatureCoordinate)->Result<Option<Point>>{
        if !feature.coordinate.is_null(){return Ok(None);}
        let t=self.payload(s,p)?;
        let c=t.curve()?;
        let (parameter,sign)=match feature.feature.as_str(){START=>(0.,-1.),END=>(1.,1.),_=>return Ok(None)};
        Ok(c.tangent(parameter,Transform::default()).map(|v|Point::new(v.x*sign,v.y*sign)))
    }
}
impl PayloadEditing for ArcShape{
    fn handles(&self,s:u32,p:&Value)->Result<Vec<CanvasControl>>{
        let c=self.payload(s,p)?.curve()?;
        Ok(vec![CanvasControl::tangent_handle(START,c.point_at(0.)),
            CanvasControl::tangent_handle(END,c.point_at(1.))])
    }
    fn edit(&self,s:u32,p:&Value,key:&str,q:Point)->Result<Value>{
        let t=self.payload(s,p)?;
        let delta=q-t.center;
        if delta.x.hypot(delta.y)<=1e-10{return Ok(p.clone());}
        let new=t.with_angle(key,delta.y.atan2(delta.x).to_degrees())?;
        // Near a coincident endpoint keep the last valid arc. Don't briefly
        // make a full loop at the seam just because both handles overlap.
        if new.valid(self.circular).is_err(){return Ok(p.clone());}
        new.to_value(self.circular)
    }
    fn guide_lines(&self,s:u32,p:&Value)->Result<Vec<(Point,Point)>>{
        Ok(self.payload(s,p)?.ghost_guides())
    }
    fn properties(&self,subject:&PropertySubject<'_>)->Result<Vec<GeometryProperty>>{
        let p=self.payload(subject.object.schema,&subject.object.payload)?;
        Ok(vec![
            GeometryProperty::number(START,"Start angle",p.start,"°",subject.can_move(START)),
            GeometryProperty::number(END,"End angle",p.end,"°",subject.can_move(END)),
            GeometryProperty::choice(SWEEP,"Sweep",if p.clockwise{1.}else{-1.},
                vec![(1.,"Clockwise"),(-1.,"Counterclockwise")],true),
        ])
    }
    fn edit_property(&self,subject:&PropertySubject<'_>,change:&PropertyChange)->Result<Value>{
        let p=self.payload(subject.object.schema,&subject.object.payload)?;
        match change.key.as_str(){
            START|END=>p.with_angle(&change.key,change.value)?.to_value(self.circular),
            SWEEP if change.value==1.||change.value == -1.=>Trim{clockwise:change.value==1.,..p}.to_value(self.circular),
            _=>Err("Unknown arc property".into()),
        }
    }
}
impl Construction for ArcShape{
    fn object(&self)->&dyn ObjectType{self}
    fn tool_id(&self)->&'static str{if self.circular{CIRCULAR_TOOL}else{ELLIPTICAL_TOOL}}
    fn label(&self)->&'static str{if self.circular{"Arc"}else{"Elliptical arc"}}
    fn icon(&self)->Option<&'static str>{Some(ICON)}
    fn surfaces(&self)->&'static [&'static str]{&[canvas_core::WHEEL_SURFACE,canvas_core::SIDEBAR_SURFACE]}
    fn capture_parameters(&self)->Vec<Parameter>{
        let bound=|key,label,short,initial|
            Parameter::number(key,label,initial,0.,360.,&[])
                .marks(canvas_core::CARDINAL_ANGLE_MARKS).snap_marks().quick(ANGLE_ICON).compact_caption(short,"°")
                .describe("Clockwise bearing from the local right-hand axis. 360° and 0° are the same bearing.");
        vec![
            bound(START,"Start angle (°)","Start",0.),
            bound(END,"End angle (°)","End",90.),
            Parameter::icon_choices(SWEEP,"Sweep",json!(true),vec![
                ("Clockwise",json!(true),canvas_core::ChoiceIcon{path:CLOCKWISE_ICON,accent:None}),
                ("Counterclockwise",json!(false),canvas_core::ChoiceIcon{path:COUNTERCLOCKWISE_ICON,accent:None}),
            ]).compact_choices(&["CW","CCW"]),
        ]
    }
    fn capture_flow(&self,_:&Value)->CaptureFlow{CaptureFlow::new(&[Capture::Endpoints])}
    fn capture_hint(&self,_:usize,_:&Value)->Option<&'static str>{
        Some(if self.circular{"Drag from centre to radius · select arc to adjust ends"}
            else{"Drag opposite ellipse corners · select arc to adjust ends"})
    }
    fn scenario_points(&self,_:&Value)->Option<Vec<Point>>{
        Some(vec![Point::new(70.,65.),Point::new(142.,108.)])
    }
    fn scenario_position_only(&self)->bool{true}
    fn build(&self,p:&[Point],settings:&Value)->Result<ObjectDraft>{
        let &[a,b]=p else{return Err("Arc needs two defining points".into());};
        let (center,x_radius,y_radius)=if self.circular{
            let r=(b-a).hypot();(a,r,r)
        }else{
            (Point::new(a.x/2.+b.x/2.,a.y/2.+b.y/2.),(a.x-b.x).abs()/2.,(a.y-b.y).abs()/2.)
        };
        let trim=Trim{center,x_radius,y_radius,
            start:settings[START].as_f64().unwrap_or(0.).rem_euclid(360.),
            end:settings[END].as_f64().unwrap_or(90.).rem_euclid(360.),
            clockwise:settings[SWEEP].as_bool().unwrap_or(true)};
        Ok(ObjectDraft{payload:trim.to_value(self.circular)?,transform:Transform::default()})
    }
}
pub fn register(r:&mut phenix_plugin::Registrar)->std::result::Result<(),phenix_plugin::Failure>{
    canvas_core::register_reference(r,||ArcShape{circular:true},CIRCULAR,CIRCULAR_TOOL,"Arc")?;
    canvas_core::register_reference(r,||ArcShape{circular:false},ELLIPTICAL,ELLIPTICAL_TOOL,"Elliptical arc")
}

#[cfg(test)]
mod tests{
    use super::*;
    fn sample()->Trim{
        Trim{center:Point::new(0.,0.),x_radius:200.,y_radius:110.,start:0.,end:90.,clockwise:true}
    }
    #[test]
    fn ellipse_uses_real_center_bearings_and_moves_only_the_selected_end()->Result<()>{
        let shape=ArcShape{circular:false};
        let payload=sample().to_value(false)?;
        let p=shape.edit(1,&payload,START,Point::new(190.,190.*10_f64.to_radians().tan()))?;
        let trim=shape.payload(1,&p)?;
        let arc=trim.curve()?;
        let start=arc.point_at(0.);
        let end=arc.point_at(1.);
        assert!((trim.start-10.).abs()<1e-10);
        assert!((start.y.atan2(start.x).to_degrees()-10.).abs()<1e-10);
        assert!((start.x.powi(2)/200_f64.powi(2)+start.y.powi(2)/110_f64.powi(2)-1.).abs()<1e-10);
        assert!((end-Point::new(0.,110.)).hypot()<1e-10);
        assert!(!arc.closed());
        assert!(!trim.ghost_guides().is_empty());
        Ok(())
    }
    #[test]
    fn sweep_direction_crosses_seam_without_becoming_a_full_circle()->Result<()>{
        let trim=Trim{x_radius:100.,y_radius:100.,start:350.,end:10.,..sample()};
        let cw=trim.curve()?;
        assert!((cw.arc_length(0.,1.,Transform::default())-100.*20_f64.to_radians()).abs()<1e-8);
        assert!((cw.point_at(0.5)-Point::new(100.,0.)).hypot()<1e-8);
        let ccw=Trim{clockwise:false,..trim}.curve()?;
        assert!((ccw.arc_length(0.,1.,Transform::default())-100.*340_f64.to_radians()).abs()<1e-8);
        assert!((ccw.point_at(0.5)-Point::new(-100.,0.)).hypot()<1e-8);
        assert!(Trim{end:350.,..trim}.valid(true).is_err());
        Ok(())
    }
    #[test]
    fn saved_points_retain_support_location_across_trim()->Result<()>{
        let trim=sample();
        let initial=trim.curve()?;
        let at=initial.point_at(0.5);
        let coordinate=initial.capture_coordinate(0.5).ok_or("missing native coordinate")?;
        assert_eq!(initial.resolve_coordinate(&coordinate),Some(0.5));
        let narrower=Trim{start:10.,end:80.,..trim}.curve()?;
        let u=narrower.resolve_coordinate(&coordinate).ok_or("trim lost retained point")?;
        assert!((narrower.point_at(u)-at).hypot()<1e-8);
        let excluded=Trim{start:85.,..trim}.curve()?;
        assert!(excluded.resolve_coordinate(&coordinate).is_none());
        Ok(())
    }
    #[test]
    fn continuous_bearings_and_full_turn_seam_share_one_arc_model()->Result<()> {
        let arc=ArcShape{circular:true};
        let spec=arc.capture_parameters();
        let style=canvas_core::resolve_parameters(&spec,&json!({(START):360.,(END):37.5}))?;
        let draft=arc.build(&[Point::new(0.,0.),Point::new(100.,0.)],&style)?;
        let p=arc.payload(1,&draft.payload)?;
        assert_eq!(p.start,0.);
        assert_eq!(p.end,37.5);
        assert!(spec.iter().filter(|p|p.key==START||p.key==END)
            .all(|p|p.snap_marks&&p.marks==canvas_core::CARDINAL_ANGLE_MARKS));
        Ok(())
    }

}
