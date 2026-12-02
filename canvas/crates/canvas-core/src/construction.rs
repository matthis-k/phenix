//! Optional construction adapter. Plugins define geometry, not pointer lifecycles.
use super::*;
use serde_json::json;

/// Closed input vocabulary, not a list of shapes. Endpoint strokes may also
/// be entered with two taps; tangent strokes preserve the raw direction.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Capture { Point, Endpoints, Tangent }
impl Capture { fn arity(self)->usize {if self==Self::Point{1}else{2}} }

#[derive(Clone,Debug,Serialize,Deserialize)]
pub struct ObjectDraft {pub payload:Value,pub transform:Transform}
impl ObjectDraft {
    pub fn local(payload:Value)->Self{Self{payload,transform:Transform::default()}}

}
/// Reusable geometric interpretation of a first axis capture. The
/// provider selects center-to-extent or end-to-end semantics; all
/// subsequent perpendicular captures use the same local coordinate frame.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum AxisCaptureOrigin{Center,Diameter,Base}
#[derive(Clone,Copy,Debug)]
pub struct CapturedAxis{pub frame:Transform,pub extent:f64,pub origin:AxisCaptureOrigin}
impl CapturedAxis{
    pub fn new(a:Point,b:Point,origin:AxisCaptureOrigin)->Result<Self>{
        let center=if origin==AxisCaptureOrigin::Diameter{Point::new(a.x/2.+b.x/2.,a.y/2.+b.y/2.)}else{a};
        let d=b-center;let extent=d.hypot();
        if !extent.is_finite()||extent<=0.{return Err("invalid captured axis".into());}
        let frame=Transform::axis_frame(center,Point::new(d.x,d.y)).ok_or("invalid captured axis")?;
        Ok(Self{frame,extent,origin})
    }
    pub fn center(&self)->Point{self.frame.apply(Point::new(0.,0.))}
    pub fn signed_extent(&self,p:Point)->f64{self.frame.rigid_local(p).y}
    pub fn perpendicular_mapping(&self,format:MeasurementFormat)->CaptureSnap{
        CaptureSnap::extent(self.center(),Point::new(self.frame.0[2],self.frame.0[3]),format)
    }
    /// Uniform two-stage feedback: first axis, then the actual signed
    /// perpendicular extent, not the unconstrained pointer trajectory.
    pub fn guides(&self,a:Point,b:Point,q:Option<Point>,v:Viewport)->Vec<Primitive>{
        let stroke=|commands,width|Primitive::Path{commands,fill:None,stroke:Some(Stroke{color:Color(70,140,230),width,opacity:1.})};
        let mut out=vec![stroke(vec![PathCommand::Move(a),PathCommand::Line(b)],2./v.scale)];
        if let Some(q)=q{
            let h=self.signed_extent(q);let d=(7./v.scale).min(h.abs()/2.);let sign=h.signum();
            let x=if self.origin==AxisCaptureOrigin::Base{self.extent/2.}else{0.};
            let at=|x,y|self.frame.apply(Point::new(x,y));
            out.push(stroke(vec![PathCommand::Move(at(x,0.)),PathCommand::Line(at(x,h)),PathCommand::Move(at(x-d,h-sign*d)),PathCommand::Line(at(x,h)),PathCommand::Line(at(x+d,h-sign*d))],1./v.scale));
        }
        out
    }
}
/// Open behavior. No shape registry or privileged builtin implementation.
pub trait Construction: Send + Sync {
    fn object(&self)->&dyn ObjectType;
    /// A draft may remain editable after its initial capture. Controls use the
    /// same point/segment vocabulary as ordinary object editing.
    fn confirm_required(&self,_settings:&Value)->bool{false}
    fn draft_rotation_bounds(&self,_points:&[Point],_settings:&Value)->Option<[f64;4]>{None}
    fn draft_controls(&self,_points:&[Point],_settings:&Value,_view:Viewport)->Vec<CanvasControl>{vec![]}
    fn edit_draft(&self,_points:&[Point],_key:&str,_delta:Point,_settings:&Value)->Result<Vec<Point>>{Err("unknown draft control".into())}
    /// Method-specific capture guides in document coordinates; default to raw capture marks.
    fn capture_guides(&self,_points:&[Point],_settings:&Value,_view:Viewport)->Option<Vec<Primitive>>{None}
    /// Explicit lossless representation alternatives, with plugin-owned labels and settings.
    fn representations(&self)->Vec<(&'static str,Value)>{vec![]}
    /// Static vector assets in the same order as representations.
    fn representation_icons(&self)->Vec<ChoiceIcon>{vec![]}
    fn construction_parameters(&self)->Vec<Parameter>{vec![]}
    /// Gesture preferences do not become part of the persisted construction representation.
    fn capture_parameters(&self)->Vec<Parameter>{vec![]}
    /// Plugin-owned profile defaults for optional gesture-specific parameters.
    fn interaction_defaults(&self,_profile:InteractionProfile,_parameters:&mut [Parameter]){}
    /// Select a mathematical property mapping for this capture. A provider
    /// can supply data for a standard mapping or its own open implementation.
    /// Existing geometry targets take precedence over scalar quantization.
    fn capture_mapping(&self,_index:usize,_prior:&[Point],_settings:&Value,_format:MeasurementFormat)->Option<CaptureSnap>{None}
    /// Gesture-local tangent constraint. The snapped anchor is independent
    /// of whether a persistent position attachment is requested.
    fn constrain_tangent(&self,_index:usize,anchor:Point,raw:Point,_target:Option<&GeometryAnchor>,_samples:&[PointerSample],_ctx:&ToolRead<'_>,_settings:&Value)->Result<Point>{let _=anchor;Ok(raw)}
    /// Valid capture coordinates for a representation, owned by the shape.
    /// The adapter expands these into every supported capture gesture/device.
    /// None leaves the cells visibly missing rather than inventing geometry.
    fn scenario_points(&self,_settings:&Value)->Option<Vec<Point>>{None}
    /// Opt in only when all capture behavior, including tangent constraints,
    /// ignores pressure, tilt and timing. Unknown providers retain dynamics.
    fn scenario_position_only(&self)->bool{false}
    fn tool_id(&self)->&'static str;
    fn label(&self)->&'static str;
    fn icon(&self)->Option<&'static str>{None}
    fn group(&self)->Option<ToolGroup>{None}
    fn captures(&self,settings:&Value)->&'static [Capture];
    /// Optional semantic instruction per capture; generic wording is the fallback.
    fn capture_hint(&self,_step:usize,_settings:&Value)->Option<&'static str>{None}
    fn build(&self,points:&[Point],settings:&Value)->Result<ObjectDraft>;
    /// Map captured point indices to persistent receiver handles. A shape
    /// opts in only where a captured point has well-defined edit semantics.
    fn attachment_handles(&self,_settings:&Value)->Vec<(usize,&'static str)>{vec![]}
    /// Optional point factory for independent defining positions. The
    /// plugin names a registered point provider and supplies its codec;
    /// the core owns identity allocation, incidence, and transactions.
    fn defining_point_type(&self)->Option<&'static str>{None}
    /// A provider may opt into materializing a locked crossing without
    /// requiring every free capture to become a separate point object.
    fn intersection_point_type(&self)->Option<&'static str>{self.defining_point_type()}
    /// Optional paired reference codec for a quick shape. The visual
    /// provider, not the core or a brush, owns its appearance.
    fn linked_reference_type(&self)->Option<&'static str>{None}
    /// Optional outline controls, not a requirement for arbitrary objects.
    fn outline_color(&self)->Option<[u8;3]>{None}
    fn shows_references(&self)->bool{false}
    /// Completed references normally accept on an outside tap. A drag
    /// remains a new capture, allowing chained geometry without extra taps.
    fn accept_on_outside_tap(&self)->bool{self.shows_references()&&self.object().geometry().and_then(|g|g.independent_point_handle()).is_none()}
    /// Reuse semantic anchor snapping for rigid translation of guides.
    fn snap_translation_anchors(&self)->bool{self.shows_references()}
}
/// Reusable adapter: an ordinary shape definition can instead be placed
/// as a reference, with its own contribution IDs and no visible paint.
pub struct ReferenceConstruction<S>{
    pub shape:S,pub object_id:&'static str,pub tool_id:&'static str,pub label:&'static str,
}
impl<S:Construction> ObjectType for ReferenceConstruction<S>{
    fn id(&self)->&'static str{self.object_id}
    fn reference_only(&self)->bool{true}
    fn validate(&self,s:u32,v:&Value)->Result<()>{self.shape.object().validate(s,v)}
    fn render(&self,_:u32,_:&Value,_:&mut Vec<Primitive>)->Result<()>{Ok(())}
    fn geometry(&self)->Option<&dyn GeometryProvider>{self.shape.object().geometry()}
    fn editing(&self)->Option<&dyn PayloadEditing>{self.shape.object().editing()}
    fn present(&self,s:PresentationSubject<'_>,out:&mut Presentation)->Result<()>{self.shape.object().present(s,out)}
    fn reference_paths(&self,s:u32,v:&Value)->Result<Option<Vec<Primitive>>>{
        let mut paths=vec![];self.shape.object().render(s,v,&mut paths)?;Ok(Some(paths))
    }
}
impl<S:Construction> Construction for ReferenceConstruction<S>{
    fn object(&self)->&dyn ObjectType{self}
    fn confirm_required(&self,s:&Value)->bool{self.shape.confirm_required(s)}
    fn draft_rotation_bounds(&self,p:&[Point],s:&Value)->Option<[f64;4]>{self.shape.draft_rotation_bounds(p,s)}
    fn draft_controls(&self,p:&[Point],s:&Value,v:Viewport)->Vec<CanvasControl>{self.shape.draft_controls(p,s,v)}
    fn edit_draft(&self,p:&[Point],k:&str,d:Point,s:&Value)->Result<Vec<Point>>{self.shape.edit_draft(p,k,d,s)}
    fn capture_guides(&self,p:&[Point],s:&Value,v:Viewport)->Option<Vec<Primitive>>{self.shape.capture_guides(p,s,v)}
    fn representations(&self)->Vec<(&'static str,Value)>{self.shape.representations()}
    fn representation_icons(&self)->Vec<ChoiceIcon>{self.shape.representation_icons()}
    fn construction_parameters(&self)->Vec<Parameter>{self.shape.construction_parameters()}
    fn capture_parameters(&self)->Vec<Parameter>{self.shape.capture_parameters()}
    fn interaction_defaults(&self,profile:InteractionProfile,parameters:&mut [Parameter]){self.shape.interaction_defaults(profile,parameters)}
    fn capture_mapping(&self,index:usize,prior:&[Point],s:&Value,format:MeasurementFormat)->Option<CaptureSnap>{self.shape.capture_mapping(index,prior,s,format)}
    fn constrain_tangent(&self,index:usize,anchor:Point,raw:Point,target:Option<&GeometryAnchor>,samples:&[PointerSample],ctx:&ToolRead<'_>,s:&Value)->Result<Point>{self.shape.constrain_tangent(index,anchor,raw,target,samples,ctx,s)}
    fn scenario_points(&self,s:&Value)->Option<Vec<Point>>{self.shape.scenario_points(s)}
    fn scenario_position_only(&self)->bool{self.shape.scenario_position_only()}
    fn captures(&self,s:&Value)->&'static [Capture]{self.shape.captures(s)}
    fn capture_hint(&self,step:usize,s:&Value)->Option<&'static str>{self.shape.capture_hint(step,s)}
    fn build(&self,p:&[Point],s:&Value)->Result<ObjectDraft>{self.shape.build(p,s)}
    fn attachment_handles(&self,s:&Value)->Vec<(usize,&'static str)>{self.shape.attachment_handles(s)}
    fn defining_point_type(&self)->Option<&'static str>{self.shape.defining_point_type()}
    fn intersection_point_type(&self)->Option<&'static str>{self.shape.intersection_point_type()}
    fn tool_id(&self)->&'static str{self.tool_id}
    fn label(&self)->&'static str{self.label}
    fn icon(&self)->Option<&'static str>{self.shape.icon()}
    fn group(&self)->Option<ToolGroup>{Some(ToolGroup{id:"canvas.construction.references",label:"Construction guides"})}
    fn shows_references(&self)->bool{true}
}
/// Contributions use the same registry as all other object and tool types.
pub fn register_reference<S:Construction+'static>(r:&mut phenix_plugin::Registrar,make:impl Fn()->S,object_id:&'static str,tool_id:&'static str,label:&'static str)->std::result::Result<(),phenix_plugin::Failure>{
    r.add(ObjectContribution(Box::new(ReferenceConstruction{shape:make(),object_id,tool_id,label})))?;
    r.add(ToolContribution(Box::new(ConstructionTool(ReferenceConstruction{shape:make(),object_id,tool_id,label}))))
}
/// Pure payload editing. Unlike document-context actions, a control here
/// computes a replacement payload from an absolute object-local position.
/// Both use the same presentation and hit-test vocabulary.
/// Numeric object properties are instance values, not insertion defaults.
#[derive(Clone,Debug,Serialize)]
pub struct GeometryProperty{
    pub key:&'static str,pub label:&'static str,pub value:f64,pub unit:&'static str,
    pub read_only_reason:Option<&'static str>,
    #[serde(skip_serializing_if="Vec::is_empty")]
    pub references:Vec<PropertyReference>,
}
#[derive(Clone,Debug,Serialize)]
pub struct PropertyReference{pub key:&'static str,pub label:&'static str}
impl GeometryProperty{
    pub fn number(key:&'static str,label:&'static str,value:f64,unit:&'static str,editable:bool)->Self{
        Self{key,label,value,unit,read_only_reason:(!editable).then_some("Constrained by defining geometry"),references:vec![]}
    }
    pub fn references(mut self,choices:Vec<PropertyReference>)->Self{
        self.references=choices;self
    }
}
/// Resolved authoritative object, world placement, measurement units and
/// independently movable handles. Providers own property mathematics.
pub struct PropertySubject<'a>{
    pub object:&'a Object,pub format:MeasurementFormat,pub movable:BTreeSet<String>,
}
impl PropertySubject<'_>{
    pub fn can_move(&self,key:&str)->bool{self.movable.contains(key)}
}
#[derive(Clone,Debug,Serialize,Deserialize)]
pub struct PropertyChange{
    pub key:String,pub value:f64,
    /// Optional handle retained by a dimension edit, e.g. start or end.
    #[serde(default)] pub reference:Option<String>,
}
/// An editing representation changes the editable degrees of freedom,
/// not the underlying supporting geometry or the existing bindings.
#[derive(Clone,Copy,Debug)]
pub struct EditingRepresentation{pub id:&'static str,pub label:&'static str}
/// Derived oriented extents and their reusable editing controls. Plugins
/// own conversion to and from their authoritative payload. No geometry
/// is persisted or independently mutated by constructing this view.
#[derive(Clone,Copy,Debug)]
pub struct ExtentFrame{pub frame:Transform,pub x:f64,pub y:f64}
impl ExtentFrame{
    pub fn from_corners(a:Point,b:Point)->Self{
        let center=Point::new(a.x/2.+b.x/2.,a.y/2.+b.y/2.);
        Self{frame:Transform::translation(center),x:(b.x-a.x).abs()/2.,y:(b.y-a.y).abs()/2.}
    }
    pub fn at(self,x:f64,y:f64)->Point{self.frame.apply(Point::new(x,y))}
    pub fn modes()->Vec<EditingRepresentation>{
        use EditingRepresentation as Mode;
        vec![Mode{id:"symmetric-extents",label:"Symmetric extents"},Mode{id:"center-axes",label:"Center + axes"},Mode{id:"corners",label:"Opposite corners"},Mode{id:"four-boundaries",label:"Four boundaries"}]
    }
    pub fn controls(self,mode:&str)->Vec<CanvasControl>{
        let x=Point::new(self.frame.0[0],self.frame.0[1]);let y=Point::new(self.frame.0[2],self.frame.0[3]);
        match mode{
            "center-axes"=>vec![CanvasControl::handle("view-center",self.at(0.,0.)),CanvasControl::axis_handle("view-positive-x",self.at(self.x,0.),x),CanvasControl::axis_handle("view-positive-y",self.at(0.,self.y),y)],
            "corners"=>vec![CanvasControl::handle("view-corner-a",self.at(-self.x,-self.y)),CanvasControl::handle("view-corner-b",self.at(self.x,self.y))],
            "four-boundaries"=>vec![CanvasControl::axis_handle("view-left",self.at(-self.x,0.),x),CanvasControl::axis_handle("view-right",self.at(self.x,0.),x),CanvasControl::axis_handle("view-top",self.at(0.,-self.y),y),CanvasControl::axis_handle("view-bottom",self.at(0.,self.y),y)],
            "symmetric-extents"=>vec![CanvasControl::axis_handle("view-positive-x",self.at(self.x,0.),x),CanvasControl::axis_handle("view-positive-y",self.at(0.,self.y),y)],
            _=>vec![],
        }
    }
    pub fn edited(self,key:&str,p:Point)->Result<Self>{
        let q=self.frame.rigid_local(p);
        let(mut l,mut r,mut t,mut b)=(-self.x,self.x,-self.y,self.y);
        match key{
            "view-center"=>{l+=q.x;r+=q.x;t+=q.y;b+=q.y;},
            "view-positive-x"=>{r=q.x.abs();l=-r;},
            "view-positive-y"=>{b=q.y.abs();t=-b;},
            // Clamp at a small positive span rather than silently switching
            // the identity of the dragged boundary and its opposite.
            "view-corner-a"=>{l=q.x.min(r-self.x*1e-9);t=q.y.min(b-self.y*1e-9);},
            "view-corner-b"=>{r=q.x.max(l+self.x*1e-9);b=q.y.max(t+self.y*1e-9);},
            "view-left"=>l=q.x.min(r-self.x*1e-9),"view-right"=>r=q.x.max(l+self.x*1e-9),
            "view-top"=>t=q.y.min(b-self.y*1e-9),"view-bottom"=>b=q.y.max(t+self.y*1e-9),
            _=>return Err("unknown rounded geometry editing handle".into()),
        }
        let x=(r-l).abs()/2.;let y=(b-t).abs()/2.;
        if !x.is_finite()||!y.is_finite()||x<=0.||y<=0.{return Err("rounded geometry needs positive extents".into());}
        let center=self.at(l/2.+r/2.,t/2.+b/2.);
        let frame=Transform::axis_frame(center,Point::new(self.frame.0[0],self.frame.0[1])).ok_or("invalid edited frame")?;
        Ok(Self{frame,x,y})
    }
    pub fn guides(self,mode:&str)->Option<Vec<(Point,Point)>>{
        match mode{
            "center-axes"=>Some(vec![(self.at(0.,0.),self.at(self.x,0.)),(self.at(0.,0.),self.at(0.,self.y))]),
            "corners"=>Some(vec![(self.at(-self.x,-self.y),self.at(self.x,self.y))]),
            "four-boundaries"=>{
                let [a,b,c,d]=[self.at(-self.x,-self.y),self.at(self.x,-self.y),self.at(self.x,self.y),self.at(-self.x,self.y)];
                Some(vec![(a,b),(b,c),(c,d),(d,a)])
            }
            "symmetric-extents"=>Some(vec![(self.at(-self.x,0.),self.at(self.x,0.)),(self.at(0.,-self.y),self.at(0.,self.y))]),
            _=>None,
        }
    }
}
pub trait PayloadEditing:Send+Sync{
    fn editing_representations(&self)->Vec<EditingRepresentation>{vec![]}
    /// Providers may choose the initial mode from their construction
    /// definition rather than the order in which options are listed.
    fn default_editing_representation(&self,_schema:u32,_payload:&Value,_method:Option<&Value>)->Option<&'static str>{
        self.editing_representations().first().map(|m|m.id)
    }
    fn active_editing_representation(&self,s:u32,payload:&Value,method:Option<&Value>)->Option<&'static str>{
        let modes=self.editing_representations();
        method.and_then(|m|m.get("editing_representation")).and_then(Value::as_str)
            .and_then(|id|modes.iter().find(|m|m.id==id).map(|m|m.id))
            .or_else(||self.default_editing_representation(s,payload,method))
    }
    fn validates_representation_constraints(&self,method:Option<&Value>)->bool{
        method.and_then(|m|m.get("editing_representation")).is_some()
    }
    /// Derive the active editing controls from authoritative geometry and
    /// any previously edited representation parameters. The provider owns
    /// initialization defaults (for example a local axis or symmetric
    /// angular spacing). Showing or selecting a representation must not
    /// materialize missing parameters, change payloads, or create objects.
    /// Commit only the actual edits through edit_in_representation.
    fn representation_handles(&self,s:u32,payload:&Value,_method:Option<&Value>,_transform:Transform)->Result<Vec<CanvasControl>>{
        self.handles(s,payload)
    }
    fn edit_in_representation(&self,s:u32,payload:&Value,_method:Option<&Value>,_transform:Transform,key:&str,position:Point)->Result<Value>{
        self.edit(s,payload,key,position)
    }
    fn properties(&self,_subject:&PropertySubject<'_>)->Result<Vec<GeometryProperty>>{Ok(vec![])}
    fn edit_property(&self,_subject:&PropertySubject<'_>,_change:&PropertyChange)->Result<Value>{Err("unsupported object property".into())}
    fn handles(&self,schema:u32,payload:&Value)->Result<Vec<CanvasControl>>;
    fn edit(&self,schema:u32,payload:&Value,key:&str,position:Point)->Result<Value>;
    /// Optional batch receiver capability. Apply all local attachment points
    /// together, without relying on the order of single-handle edits.
    fn apply_geometry_points(&self,_schema:u32,_payload:&Value,_points:&BTreeMap<String,Point>)->Result<Option<Value>>{Ok(None)}
    /// Method-aware local guides; absent method information uses the ordinary editing guides.
    fn method_guides(&self,schema:u32,payload:&Value,_method:Option<&Value>)->Result<Vec<(Point,Point)>>{self.guide_lines(schema,payload)}
    /// Optional local construction lines, visible only during editing.
    fn guide_lines(&self,_schema:u32,_payload:&Value)->Result<Vec<(Point,Point)>>{Ok(vec![])}
}

fn dist(a:Point,b:Point)->f64{(a.x-b.x).hypot(a.y-b.y)}
fn delta(a:Point,b:Point)->Point{Point::new(b.x-a.x,b.y-a.y)}
fn finite(p:Point)->bool{p.x.is_finite()&&p.y.is_finite()}
fn points(ctx:&ToolRead<'_>)->Result<Vec<Point>>{
    if let Some(p)=ctx.settings.get("points"){Ok(serde_json::from_value(p.clone())?)}else{Ok(vec![])}
}
fn stroke(color:Color,width:f64,commands:Vec<PathCommand>)->Primitive{
    Primitive::Path{commands,fill:None,stroke:Some(Stroke{color,width,opacity:1.})}
}
fn dot(p:Point,view:Viewport,color:Color)->Primitive{
    stroke(color,8./view.scale,vec![PathCommand::Move(p),PathCommand::Line(Point::new(p.x+0.001/view.scale,p.y))])
}
fn guides(points:&[Point],captures:&[Capture],view:Viewport,out:&mut Vec<Primitive>){
    let color=Color(115,115,125);
    let mut i=0;
    for capture in captures{
        let n=capture.arity();
        let end=(i+n).min(points.len());
        if i>=end{break;}
        for &p in &points[i..end]{out.push(dot(p,view,color));}
        if end-i==2{out.push(stroke(color,1./view.scale,vec![PathCommand::Move(points[i]),PathCommand::Line(points[i+1])]));}
        i=end;
    }
}
/// Capture records are transient until the enclosing construction
/// commits. An intersection has two native curve locations, not a
/// single anchor and not merely the position observed during a gesture.
#[derive(Clone,Debug,Serialize,Deserialize)]
#[serde(untagged)]
enum CapturedTarget{
    Anchor(GeometryAnchor),
    Crossing{relation:CurveIntersection,point:Point},
}
type CapturedAnchors=Vec<(usize,CapturedTarget)>;
fn captured_anchors(settings:&Value)->Result<CapturedAnchors>{
    match settings.get("anchors"){Some(v)=>Ok(serde_json::from_value(v.clone())?),None=>Ok(Vec::new())}
}
fn collect(tolerance:f64,captures:&[Capture],mut points:Vec<Point>,mut anchors:CapturedAnchors,handles:&[(usize,&str)],samples:&[PointerSample],ctx:&ToolRead<'_>,constraint:impl Fn(usize,&[Point],Point)->Result<Point>,tangent:impl Fn(usize,Point,Point,Option<&GeometryAnchor>)->Result<Point>)->Result<(Vec<Point>,Option<SnapHit>,CapturedAnchors)>{
    let a=ctx.view.to_document(samples.first().ok_or("empty gesture")?.position);
    let b=ctx.view.to_document(samples.last().ok_or("empty gesture")?.position);
    if !finite(a)||!finite(b){return Err("invalid pointer".into());}
    let tap=dist(a,b)*ctx.view.scale<=3.;
    let mut feedback=None;
    let mut snap=|p,index,prior:&[Point],need_target:bool|->Result<(Point,Option<GeometryAnchor>)>{
        if tolerance<=0.{feedback=None;return Ok((constraint(index,prior,p)?,None));}
        let lock=handles.iter().any(|(i,_)|*i==index);
        let target=if lock||need_target{
            let hit=ctx.snap_match(p,tolerance)?;
            feedback=hit.as_ref().map(|h|h.hit);
            let target=hit.as_ref().and_then(|h|h.target.clone());
            if lock{
                anchors.retain(|(i,_)|*i!=index);
                if let Some(target)=&target{
                    anchors.push((index,CapturedTarget::Anchor(target.clone())));
                }else if let Some(h)=hit{
                    if let Some(relation)=h.intersection{
                        anchors.push((index,CapturedTarget::Crossing{relation,point:h.hit.point}));
                    }
                }
            }
            target
        }else{feedback=ctx.snap_hit(p,tolerance)?;None};
        Ok((if let Some(hit)=feedback{hit.point}else{constraint(index,prior,p)?},target))
    };
    let mut start=0;
    for c in captures{
        let end=start+c.arity();
        if points.len()<end{
            match c{
                Capture::Point=>{let index=points.len();let (point,_)=snap(b,index,&points,false)?;points.push(point);},
                Capture::Endpoints=>{
                    let has_start=points.len()>start;
                    if !has_start{let index=points.len();let (point,_)=snap(a,index,&points,false)?;points.push(point); }
                    // A tap supplies only the first endpoint; a following tap
                    // or drag supplies the second one.
                    if has_start||!tap{let index=points.len();let (point,_)=snap(b,index,&points,false)?;points.push(point); }
                }
                Capture::Tangent=>{
                    let index=points.len();
                    let (anchor,target)=snap(a,index,&points,true)?;
                    points.push(anchor);
                    points.push(tangent(index,anchor,Point::new(anchor.x+b.x-a.x,anchor.y+b.y-a.y),target.as_ref())?);
                }
            }
            return Ok((points,feedback,anchors));
        }
        start=end;
    }
    Err("construction already complete".into())
}
#[derive(Clone,Debug,Serialize,Deserialize)]
#[serde(tag="kind",rename_all="snake_case")]
enum Command { Capture{points:Vec<Point>,#[serde(default)] snap:Option<SnapHit>,#[serde(default)] anchors:CapturedAnchors,#[serde(default,skip_serializing_if="Option::is_none")] intersection:Option<CurveIntersection>}, ReusePoint{id:u64}, Unlock{id:u64,handle:String}, RotateDraft{transform:Transform}, Convert{id:u64,method:Value}, Adjust{edit:Adjustment,#[serde(default)] feedback:AdjustmentFeedback}, Select{id:u64}, Remove{id:u64}, Back, Accept, Cancel, Confirm }

pub struct ConstructionTool<S:Construction>(pub S);
impl<S:Construction> ConstructionTool<S>{
    // The gallery fixture must really be outside the mathematical shape,
    // including unbounded curves. Never use an arbitrary AABB corner.
    fn scenario_acceptance_point(&self,shape:&ObjectDraft)->Result<Option<Point>>{
        if !self.0.accept_on_outside_tap(){return Ok(None);}
        let Some(g)=self.0.object().geometry()else{return Ok(None);};
        let curves=g.curves(1,&shape.payload)?;
        let anchors=g.anchors(1,&shape.payload)?;
        Ok([Point::new(220.,150.),Point::new(20.,155.),Point::new(220.,20.),Point::new(155.,190.)].into_iter().find(|p|
            anchors.iter().all(|a|dist(*p,shape.transform.apply(*a))>24.)&&
            curves.iter().all(|c|c.project(*p,shape.transform).is_some_and(|q|q.distance>24.))))
    }
    fn selected_reference_accepts(&self,ctx:&ToolRead<'_>,samples:&[PointerSample])->Result<bool>{
        if !self.0.accept_on_outside_tap(){return Ok(false);}
        let (a,_)=gesture_points(samples,ctx)?;
        // A loop returning to its origin is a stroke, not a tap.
        if samples.iter().any(|s|dist(a,ctx.view.to_document(s.position))*ctx.view.scale>8.*ctx.input_precision){return Ok(false);}
        let mut selected=false;
        for &id in ctx.selection{
            let Some(o)=editable(ctx,id)else{continue;};
            if !self.editable_target(ctx,o)?||!is_editable_reference(ctx,o)?{continue;}
            selected=true;
            let tolerance=ctx.control_tolerance(8.);
            if handle_positions(ctx,o)?.iter().any(|h|h.contact_with_precision(o.transform,a,ctx.view,ctx.input_precision).is_some()){
                return Ok(false);
            }
            if let Some(g)=provider(ctx,o).and_then(|p|p.geometry()){
                if g.anchors(o.schema,&o.payload)?.iter().any(|p|dist(a,o.transform.apply(*p))<=tolerance)||
                   g.curves(o.schema,&o.payload)?.iter().any(|c|c.project(a,o.transform).is_some_and(|p|p.distance<=tolerance)){
                    return Ok(false);
                }
            }else{return Ok(false);}
        }
        Ok(selected)
    }
    fn scenario_variants(&self)->Result<Vec<(ScenarioMethod,Value,Vec<u8>)>>{
        let mut methods=self.0.representations();
        if methods.is_empty(){methods.push(("Default",json!({})));}
        let default=resolve_parameters(&self.0.construction_parameters(),&Value::Null)?;
        if !methods.iter().any(|(_,s)|resolve_parameters(&self.0.construction_parameters(),s).ok().as_ref()==Some(&default)){
            methods.insert(0,("Default",default));
        }
        let mut out=vec![];
        for (label,settings) in methods{
            let settings=resolve_parameters(&self.0.construction_parameters(),&settings)?;
            let full=resolve_parameters(&self.parameters_for(InteractionProfile::Normal),&settings)?;
            let captures=self.0.captures(&full);
            let mut combinations=vec![Vec::new()];
            for capture in captures{
                let modes:&[u8]=if *capture==Capture::Endpoints{&[0,1,2]}else{&[0]};
                combinations=combinations.into_iter().flat_map(|prior|modes.iter().map(move|mode|{let mut p=prior.clone();p.push(*mode);p})).collect();
            }
            for modes in combinations{
                let gestures=captures.iter().zip(&modes).map(|(c,m)|match(c,m){
                    (Capture::Point,_)=>"point-tap",
                    (Capture::Tangent,_)=>"tangent-drag",
                    (Capture::Endpoints,0)=>"endpoint-drag",
                    (Capture::Endpoints,1)=>"endpoint-taps",
                    _=>"endpoint-tap-drag",
                }).collect::<Vec<_>>().join("+");
                let method=ScenarioMethod::pointer(format!("{label}/{gestures}{}",if self.0.confirm_required(&full){"+confirm"}else{""}));
                out.push((method,settings.clone(),modes));
            }
        }
        Ok(out)
    }
    fn parameters(&self)->Vec<Parameter>{let mut p=self.0.construction_parameters();p.extend(self.0.capture_parameters());if !self.0.attachment_handles(&Value::Null).is_empty()||self.0.representations().iter().any(|(_,method)|!self.0.attachment_handles(method).is_empty()){p.push(Parameter::toggle("lock_snaps","Lock snaps",false).describe("Keep snapped geometry attached when its target moves."));}if let Some(c)=self.0.outline_color(){p.extend(OutlineStyle::parameters(c));}if self.0.shows_references(){p.push(Parameter::toggle("angle_radians","Angles in radians",false));}p}
    fn profile(&self,profile:InteractionProfile)->InteractionProfile{
        // Choosing an explicit reference tool is itself construction intent.
        if self.0.shows_references(){InteractionProfile::Construction}else{profile}
    }
    fn parameters_for(&self,profile:InteractionProfile)->Vec<Parameter>{
        let profile=self.profile(profile);
        let mut p=self.parameters();
        for parameter in &mut p{
            match parameter.key{
                "snap_property"=>{
                    let choices=match &parameter.kind{ParameterKind::Choice{choices}|ParameterKind::IconChoice{choices,..}=>choices,_=>continue};
                    let value=if profile.is_construction()&&choices.iter().any(|(_,v)|v=="angle"){"angle"}else{"off"};
                    if choices.iter().any(|(_,v)|v==value){parameter.default=json!(value);}
                }
                "lock_snaps"=>parameter.default=json!(profile.is_construction()),
                "rotation_step"=>parameter.default=json!(profile.angle_step()),
                "rotation_guide_angle"=>parameter.default=json!(profile.alignment_angle()),
                _=>{}
            }
        }
        self.0.interaction_defaults(profile,&mut p);
        p.push(alignment_parameter(profile));
        p.push(Parameter::number("geometry_snap_distance","Geometry capture distance (px)",profile.snap_distance(),0.,32.,&[0.,3.,5.,8.,12.,20.]).advanced());
        p
    }
    fn editable_target(&self,ctx:&ToolRead<'_>,o:&Object)->Result<bool>{
        if o.type_id==self.0.object().id(){return Ok(true);}
        // A selected shape from a previous tool must remain available as
        // a snap target, not hijack the first stroke of the new tool.
        // Cross-tool edits require selection by this tool explicitly.
        Ok(self.0.shows_references()&&ctx.settings["edit_reference"].as_u64()==Some(o.id)&&is_editable_reference(ctx,o)?)
    }
    fn settings_for(&self,s:&Value,profile:InteractionProfile)->Result<Value>{resolve_parameters(&self.parameters_for(profile),s.get("style").unwrap_or(&Value::Null))}
    fn radians(&self,s:&Value)->bool{s["style"]["angle_radians"].as_bool().unwrap_or(false)}
    fn captures(&self,s:&Value,profile:InteractionProfile)->Result<&'static [Capture]>{Ok(self.0.captures(&self.settings_for(s,profile)?))}
    fn outline(&self,settings:&Value,profile:InteractionProfile)->Result<Option<OutlineStyle>>{
        if self.0.outline_color().is_none(){return Ok(None);}
        // Resolve the complete tool schema; outline decoding ignores the
        // construction-specific keys rather than treating them as invalid.
        Ok(Some(serde_json::from_value(self.settings_for(settings,profile)?)?))
    }
    fn needs_confirm(&self,s:&Value,profile:InteractionProfile)->Result<bool>{Ok(self.0.confirm_required(&self.settings_for(s,profile)?))}
    fn draft_transform(&self,s:&Value)->Transform{serde_json::from_value(s["draft_transform"].clone()).unwrap_or_default()}
    fn rotation_frame(&self,p:&[Point],ctx:&ToolRead<'_>,t:Transform)->Result<Option<SelectionFrame>>{Ok(self.0.draft_rotation_bounds(p,&self.settings_for(ctx.settings,ctx.profile)?).map(|bounds|SelectionFrame{bounds,transform:t}))}
    fn draft_controls(&self,p:&[Point],ctx:&ToolRead<'_>,t:Transform)->Result<Vec<CanvasControl>>{
        let mut controls=self.0.draft_controls(p,&self.settings_for(ctx.settings,ctx.profile)?,ctx.view);
        for c in &mut controls{c.radius*=ctx.input_precision;c.position=t.apply(c.position);if let ControlTarget::Segment{end}=c.target{c.target=ControlTarget::Segment{end:t.apply(end)};}if let ControlGesture::DragAlong{axis}=c.gesture{c.gesture=ControlGesture::DragAlong{axis:delta(t.apply(Point::new(0.,0.)),t.apply(axis))};}}
        Ok(controls)
    }
    fn draw_capture_guides(&self,p:&[Point],ctx:&ToolRead<'_>,out:&mut Vec<Primitive>)->Result<()>{
        if let Some(paths)=self.0.capture_guides(p,&self.settings_for(ctx.settings,ctx.profile)?,ctx.view){out.extend(paths);}else{guides(p,self.captures(ctx.settings,ctx.profile)?,ctx.view,out);}
        Ok(())
    }
    fn count(&self,s:&Value,profile:InteractionProfile)->Result<usize>{Ok(self.captures(s,profile)?.iter().map(|c|c.arity()).sum())}
    fn shape(&self,points:&[Point],s:&Value,profile:InteractionProfile)->Result<ObjectDraft>{
        let mut shape=self.0.build(points,&self.settings_for(s,profile)?)?;
        shape.transform=shape.transform.then(self.draft_transform(s));
        self.0.object().validate(1,&shape.payload)?;
        if !shape.transform.0.iter().all(|v|v.is_finite()){return Err("invalid shape transform".into());}
        Ok(shape)
    }
    fn insert(&self,ctx:&mut ToolContext<'_>,shape:ObjectDraft,select:bool,anchors:CapturedAnchors,intersection:Option<CurveIntersection>)->Result<()>{
        self.0.object().validate(1,&shape.payload)?;
        let settings=self.settings_for(ctx.settings,ctx.profile)?;
        let reference_type=if select&&!self.0.shows_references(){self.0.linked_reference_type()}else{None};
        let mut bindings=Vec::new();
        if select{
            let lock=settings["lock_snaps"].as_bool().unwrap_or(false);
            let handles=self.0.attachment_handles(&settings);
            let factory=if self.0.shows_references()||reference_type.is_some(){self.0.defining_point_type()}else{None};
            let controls=if factory.is_some(){
                self.0.object().editing().ok_or("defining points require editable handles")?.handles(1,&shape.payload)?
            }else{vec![]};
            for (index,handle) in handles{
                let captured=anchors.iter().find(|(i,_)|lock&&*i==index).map(|(_,target)|target);
                let mut bound=false;
                match captured{
                    Some(CapturedTarget::Anchor(target))=>{
                        let target=if self.0.shows_references()||reference_type.is_some(){canonical_point_target(ctx.contributions,ctx.document,target)?}else{target.clone()};
                        bindings.push((handle,target));bound=true;
                    }
                    Some(CapturedTarget::Crossing{relation,point})=>{
                        if let Some(type_id)=self.0.intersection_point_type(){
                            let target=insert_independent_point(ctx.contributions,ctx.document,ctx.layer,type_id,*point)?;
                            ctx.document.bind_intersection(target.object_id,relation.clone())?;
                            bindings.push((handle,target));bound=true;
                        }
                    }
                    None=>{}
                }
                if !bound{if let Some(type_id)=factory{
                    let control=controls.iter().find(|c|c.key==handle).ok_or("missing defining point control")?;
                    let world=shape.transform.apply(control.position);
                    // Insert dependencies first, keeping the constructed
                    // shape last in stacking and scenario expectations.
                    let target=insert_independent_point(ctx.contributions,ctx.document,ctx.layer,type_id,world)?;
                    bindings.push((handle,target));
                }}
            }
        }
        let source=if let Some(type_id)=reference_type{
            let provider=ctx.contributions.objects.get(type_id).ok_or("missing paired reference provider")?;
            provider.0.validate(1,&shape.payload)?;
            if self.0.object().apply_source_geometry(1,&shape.payload,type_id,1,&shape.payload)?.is_none(){
                return Err("appearance does not consume paired geometry".into());
            }
            let source=ctx.document.insert(ctx.layer,type_id,1,shape.payload.clone())?;
            ctx.document.set_transform(source,shape.transform)?;
            Some(source)
        }else{None};
        let id=ctx.document.insert(ctx.layer,self.0.object().id(),1,shape.payload)?;
        ctx.document.set_transform(id,shape.transform)?;
        if select{
            let method:serde_json::Map<String,Value>=self.0.construction_parameters().into_iter().map(|p|(p.key.to_string(),settings[p.key].clone())).collect();
            ctx.document.set_construction(id,Value::Object(method.clone()))?;
            if let Some(source)=source{
                ctx.document.set_construction(source,Value::Object(method))?;
                ctx.document.bind_path_source(id,source)?;
            }
            for (handle,target) in bindings{ctx.document.bind_geometry(source.unwrap_or(id),handle,target)?;}
        }
        if let Some(relation)=intersection{
            if !self.0.shows_references()||self.0.object().geometry().and_then(|g|g.independent_point_handle()).is_none(){
                return Err("intersection requires a construction point receiver".into());
            }
            ctx.document.bind_intersection(id,relation)?;
        }
        if let Some(style)=self.outline(ctx.settings,ctx.profile)?{ctx.document.set_outline(id,style)?;}
        if let Some(settings)=ctx.settings.as_object_mut(){settings.remove("points");settings.remove("draft_transform");settings.remove("anchors");}
        if select{ctx.selection.clear();ctx.selection.insert(id);if let Some(s)=ctx.settings.as_object_mut(){s.remove("edit_reference");}}
        Ok(())
    }
}
impl<S:Construction> Tool for ConstructionTool<S>{
    fn id(&self)->&'static str{self.0.tool_id()}
    fn label(&self)->&'static str{self.0.label()}
    fn icon(&self)->Option<&'static str>{self.0.icon()}
    fn group(&self)->Option<ToolGroup>{self.0.group()}
    fn gesture(&self)->Option<&dyn GestureTool>{Some(self)}
    fn scenario_methods(&self)->Result<Vec<ScenarioMethod>>{
        let mut rows=vec![];
        let mut acceptance_added=false;
        for (method,settings,modes) in self.scenario_variants()?{
            if modes.iter().all(|m|*m==0){
                let full=resolve_parameters(&self.parameters_for(InteractionProfile::Normal),&settings)?;
                if self.0.confirm_required(&full){
                    for operation in ["cancel-draft","back-and-recapture"]{rows.push(ScenarioMethod::pointer(format!("{}/{}",method.id,operation)));}
                    // Providers explicitly expose rotatable pre-commit drafts.
                    if let Some(points)=self.0.scenario_points(&full){
                        if self.0.draft_rotation_bounds(&points,&full).is_some(){rows.push(ScenarioMethod::pointer(format!("{}/rotate-draft",method.id)));}
                    }
                }else if self.0.captures(&full).len()>1{
                    for operation in ["cancel-partial","back-and-recapture-partial"]{
                        rows.push(ScenarioMethod::pointer(format!("{}/{}",method.id,operation)));
                    }
                }
            }
            if !acceptance_added&&modes.iter().all(|m|*m==0)&&self.0.accept_on_outside_tap(){
                let full=resolve_parameters(&self.parameters_for(InteractionProfile::Normal),&settings)?;
                if let Some(points)=self.0.scenario_points(&full){
                    if self.scenario_acceptance_point(&self.0.build(&points,&full)?)?.is_some(){
                        rows.push(ScenarioMethod::pointer(format!("{}/outside-acceptance",method.id)));
                        acceptance_added=true;
                    }
                }
            }
            rows.push(method);
        }
        Ok(rows)
    }
    fn scenarios(&self)->Result<Vec<ToolScenario>>{
        let mut cases=vec![];
        let mut acceptance_added=false;
        for (method,settings,modes) in self.scenario_variants()?{
            let full=resolve_parameters(&self.parameters_for(InteractionProfile::Normal),&settings)?;
            let Some(points)=self.0.scenario_points(&full)else{continue;};
            let captures=self.0.captures(&full);
            if points.len()!=captures.iter().map(|c|c.arity()).sum::<usize>(){return Err(format!("invalid scenario point count: {}",method.id).into());}
            let expected=self.0.build(&points,&full)?;
            let acceptance=if !acceptance_added&&modes.iter().all(|m|*m==0){self.scenario_acceptance_point(&expected)?}else{None};
            if acceptance.is_some(){acceptance_added=true;}
            let linked=!self.0.shows_references()&&self.0.linked_reference_type().is_some();
            let committed_objects=1+(if linked{1}else{0})+if (self.0.shows_references()||linked)&&self.0.defining_point_type().is_some(){self.0.attachment_handles(&full).len()}else{0};
            for device in &method.devices{
                let fixture_device=if self.0.scenario_position_only(){"mouse"}else{device.as_str()};
                let mut steps=vec![ScenarioStep::Action{tool:None,input:json!({"settings":settings})}];
                let mut i=0;
                for (capture,mode) in captures.iter().zip(&modes){
                    let a=points[i];
                    match capture{
                        Capture::Point=>steps.push(scenario_gesture(fixture_device,&[a])),
                        Capture::Endpoints if *mode!=0=>{
                            let b=points[i+1];
                            steps.push(scenario_gesture(fixture_device,&[a]));
                            steps.push(ScenarioStep::Expect(ScenarioExpectation{objects:Some(0),pending:Some(true),..Default::default()}));
                            if *mode==1{steps.push(scenario_gesture(fixture_device,&[b]));}
                            else{steps.push(scenario_gesture(fixture_device,&[a,b]));}
                        }
                        _=>steps.push(scenario_gesture(fixture_device,&[a,points[i+1]])),
                    }
                    i+=capture.arity();
                }
                if self.0.confirm_required(&full){
                    if modes.iter().all(|m|*m==0){
                        let mut canceled=steps.clone();
                        canceled.push(ScenarioStep::Action{tool:None,input:json!({"construction":Command::Cancel})});
                        canceled.push(ScenarioStep::Expect(ScenarioExpectation{objects:Some(0),pending:Some(false),..Default::default()}));
                        cases.push(ToolScenario{method:format!("{}/cancel-draft",method.id),device:device.clone(),steps:canceled});
                        let mut back=steps.clone();
                        back.push(ScenarioStep::Action{tool:None,input:json!({"construction":Command::Back})});
                        back.push(ScenarioStep::Expect(ScenarioExpectation{objects:Some(0),..Default::default()}));
                        let n=captures.last().ok_or("empty construction")?.arity();
                        back.push(scenario_gesture(fixture_device,&points[points.len()-n..]));
                        back.push(ScenarioStep::Confirm);
                        back.push(ScenarioStep::Expect(ScenarioExpectation{objects:Some(committed_objects),payload:Some(expected.payload.clone()),transform:Some(expected.transform),pending:Some(false),..Default::default()}));
                        cases.push(ToolScenario{method:format!("{}/back-and-recapture",method.id),device:device.clone(),steps:back});
                        if let Some(bounds)=self.0.draft_rotation_bounds(&points,&full){
                            let frame=SelectionFrame{bounds,transform:Transform::default()};
                            let a=frame.rotation_handle(Viewport::default());let pivot=frame.pivot();
                            let b=Point::new(pivot.x-(a.y-pivot.y),pivot.y+(a.x-pivot.x));
                            let angle=Transform::angle_between(pivot,a,b).ok_or("invalid scenario rotation")?;
                            let mut rotate=steps.clone();
                            rotate.push(scenario_gesture(fixture_device,&[a,b]));
                            rotate.push(ScenarioStep::Confirm);
                            rotate.push(ScenarioStep::Expect(ScenarioExpectation{objects:Some(committed_objects),payload:Some(expected.payload.clone()),transform:Some(expected.transform.then(Transform::rotation_about(pivot,angle))),pending:Some(false),..Default::default()}));
                            cases.push(ToolScenario{method:format!("{}/rotate-draft",method.id),device:device.clone(),steps:rotate});
                        }
                    }
                    steps.push(ScenarioStep::Expect(ScenarioExpectation{objects:Some(0),pending:Some(true),..Default::default()}));
                    steps.push(ScenarioStep::Confirm);
                }
                // Non-confirming multi-stage tools (e.g. Bézier and rotated
                // shapes) must also be reversible before the final gesture.
                if !self.0.confirm_required(&full)&&captures.len()>1&&modes.iter().all(|m|*m==0){
                    let first=steps[..2].to_vec();
                    let pending=ScenarioStep::Expect(ScenarioExpectation{objects:Some(0),pending:Some(true),..Default::default()});
                    let cleared=ScenarioStep::Expect(ScenarioExpectation{objects:Some(0),pending:Some(false),..Default::default()});
                    let mut canceled=first.clone();
                    canceled.push(pending.clone());
                    canceled.push(ScenarioStep::Action{tool:None,input:json!({"construction":Command::Cancel})});
                    canceled.push(cleared.clone());
                    cases.push(ToolScenario{method:format!("{}/cancel-partial",method.id),device:device.clone(),steps:canceled});
                    let mut back=first;
                    back.push(pending);
                    back.push(ScenarioStep::Action{tool:None,input:json!({"construction":Command::Back})});
                    back.push(cleared);
                    back.extend(steps[1..].iter().cloned());
                    back.push(ScenarioStep::Expect(ScenarioExpectation{objects:Some(committed_objects),payload:Some(expected.payload.clone()),transform:Some(expected.transform),pending:Some(false),..Default::default()}));
                    cases.push(ToolScenario{method:format!("{}/back-and-recapture-partial",method.id),device:device.clone(),steps:back});
                }
                steps.push(ScenarioStep::Expect(ScenarioExpectation{objects:Some(committed_objects),object_type:Some(self.0.object().id().into()),construction:Some(settings.clone()),payload:Some(expected.payload.clone()),transform:Some(expected.transform),pending:Some(false),..Default::default()}));
                if let Some(at)=acceptance{
                    let mut accept=steps.clone();
                    accept.push(ScenarioStep::Expect(ScenarioExpectation{selection:Some(1),..Default::default()}));
                    accept.push(scenario_gesture(fixture_device,&[at]));
                    accept.push(ScenarioStep::Expect(ScenarioExpectation{objects:Some(committed_objects),selection:Some(0),pending:Some(false),payload:Some(expected.payload.clone()),transform:Some(expected.transform),..Default::default()}));
                    cases.push(ToolScenario{method:format!("{}/outside-acceptance",method.id),device:device.clone(),steps:accept});
                }
                cases.push(ToolScenario{method:method.id.clone(),device:device.clone(),steps});
            }
        }
        Ok(cases)
    }
    fn has_menu(&self)->bool{true}
    fn parameter_panel(&self,ctx:&ToolRead<'_>)->Result<Option<ParameterPanel>>{
        let Some(mut panel)=ParameterPanel::new(self.parameters_for(ctx.profile),ctx.settings.get("style").unwrap_or(&Value::Null))?else{return Ok(None);};
        let representations=self.0.representations();
        let icons=self.0.representation_icons();
        if !icons.is_empty()&&icons.len()==representations.len(){
            let spec=self.0.construction_parameters();
            for ((label,settings),icon) in representations.into_iter().zip(icons){
                let settings=resolve_parameters(&spec,&settings)?;
                let selected=spec.iter().all(|p|panel.values[p.key]==settings[p.key]);
                panel.construction_modes.push(ConstructionMode{label,settings,icon,selected});
            }
            // The mode strip replaces the underlying representation controls.
            // Keep their values and descriptors available to other clients.
        }
        Ok(Some(panel))
    }
    fn menu(&self,ctx:&ToolRead<'_>)->Result<Option<ToolMenu>>{
        let mut choices=parameter_choices(&self.parameters_for(ctx.profile),ctx.settings.get("style").unwrap_or(&Value::Null))?;
        if points(ctx)?.is_empty(){
            for &id in ctx.selection{if let Some(o)=editable(ctx,id){if self.editable_target(ctx,o)?{
                let source=ctx.document.object(geometry_edit_target(ctx.contributions,ctx.document,id)?).ok_or("missing geometry target")?;
                for handle in source.geometry_bindings.keys(){choices.push(MenuChoice{label:format!("Unlock {handle}"),input:json!({"construction":Command::Unlock{id,handle:handle.clone()}})});}
                // Representation conversion remains owned by the active
                // shape provider; removing a binding is generic.
                if o.type_id==self.0.object().id(){
                    for (label,method) in self.0.representations(){let method=resolve_parameters(&self.0.construction_parameters(),&method)?;if o.construction.as_ref()!=Some(&method){choices.push(MenuChoice{label:format!("Convert selected {}: {}",self.0.label(),label),input:json!({"construction":Command::Convert{id,method}})});}}
                }
            }}}}
        choices.push(MenuChoice{label:"Cancel pending construction / selection".into(),input:json!({"construction":Command::Cancel})});
        Ok(Some(ToolMenu{title:format!("{} construction",self.0.label()),choices}))
    }
    fn interaction_status(&self,ctx:&ToolRead<'_>)->Result<Option<InteractionStatus>>{
        let points=points(ctx)?;
        let mut offset=0;
        for (step,capture) in self.captures(ctx.settings,ctx.profile)?.iter().enumerate(){
            let end=offset+capture.arity();
            if points.len()<end{
                let hint=if *capture==Capture::Endpoints&&points.len()>offset{"Choose second point"}else{
                    self.0.capture_hint(step,&self.settings_for(ctx.settings,ctx.profile)?).unwrap_or(match capture{
                        Capture::Point=>"Choose point",Capture::Endpoints=>"Drag between two points",Capture::Tangent=>"Drag from anchor in tangent direction"
                    })
                };
                let pending=!points.is_empty();
                return Ok(Some(InteractionStatus{hint:format!("{} · {}",step+1,hint),pending,
                    cancel:pending.then(||json!({"construction":Command::Cancel})),
                    back:pending.then(||json!({"construction":Command::Back})),confirm:None}));
            }
            offset=end;
        }
        if !points.is_empty()&&self.needs_confirm(ctx.settings,ctx.profile)?{return Ok(Some(InteractionStatus{hint:"Adjust draft, then confirm".into(),pending:true,cancel:Some(json!({"construction":Command::Cancel})),back:Some(json!({"construction":Command::Back})),confirm:self.shape(&points,ctx.settings,ctx.profile).ok().map(|_|json!({"construction":Command::Confirm}))}));}
        Ok(None)
    }
    fn selection_pivot_frame(&self,ctx:&ToolRead<'_>)->Result<Option<SelectionFrame>>{
        if self.0.shows_references()||!points(ctx)?.is_empty()||ctx.selection.len()!=1{return Ok(None);}
        let Some(o)=ctx.selection.iter().find_map(|id|editable(ctx,*id))else{return Ok(None);};
        if !self.editable_target(ctx,o)?{return Ok(None);}
        object_frame(ctx,o)
    }
    fn touch_target(&self,ctx:&ToolRead<'_>,at:Point)->Result<bool>{let p=points(ctx)?;let t=self.draft_transform(ctx.settings);Ok(self.rotation_frame(&p,ctx,t)?.is_some_and(|f|dist(at,f.rotation_handle(ctx.view))<=ctx.control_tolerance(8.))||draft_control_at_with_precision(&self.draft_controls(&p,ctx,t)?,at,ctx.view,ctx.input_precision).is_some())}
    fn pointer_hover(&self,ctx:&ToolRead<'_>,sample:PointerSample,out:&mut Vec<Primitive>)->Result<()>{
        // Hover uses the same document-space semantic query and tolerance
        // as capture. Selected edit controls take precedence over capture.
        let prior=points(ctx)?;
        if prior.is_empty()&&!self.0.shows_references(){
            for &id in ctx.selection{
                if let Some(o)=editable(ctx,id){
                    if !self.editable_target(ctx,o)?{continue;}
                    let handles=handle_positions(ctx,o)?;
                    if let Some((_,at))=handles.iter().filter_map(|h|h.contact_with_precision(o.transform,sample.position,ctx.view,ctx.input_precision)).min_by(|a,b|a.0.total_cmp(&b.0)){
                        SnapHit{point:at,distance:dist(at,sample.position),kind:SnapKind::Anchor}.draw(ctx.view,out);
                        return Ok(());
                    }
                }
            }
        }
        let tolerance=self.settings_for(ctx.settings,ctx.profile)?["geometry_snap_distance"].as_f64().unwrap_or(self.profile(ctx.profile).snap_distance())/ctx.view.scale;
        if self.0.shows_references()&&prior.is_empty(){
            if let Some(id)=ctx.nearest_editable_reference(sample.position,8./ctx.view.scale)?{
                if let Some(o)=editable(ctx,id){highlight_reference(ctx,o,Color(61,155,205),2.5,out)?;}
            }
        }
        // Capture candidates remain separate from the reference highlight.
        if tolerance>0.{if let Some(hit)=ctx.snap_hit(sample.position,tolerance)?{hit.draw(ctx.view,out);}}
        Ok(())
    }
    fn overlay(&self,ctx:&ToolRead<'_>,out:&mut Vec<Primitive>)->Result<()>{
        let points=points(ctx)?;
        let complete=!points.is_empty()&&points.len()==self.count(ctx.settings,ctx.profile)?&&self.needs_confirm(ctx.settings,ctx.profile)?;
        if self.profile(ctx.profile).is_construction()&&!complete{ctx.reference_overlay(out)?;}
        if points.is_empty(){
            for &id in ctx.selection{
                if let Some(o)=editable(ctx,id){
                    if !self.editable_target(ctx,o)?{continue;}
                    if !self.0.shows_references(){adjustment_overlay(ctx,id,out)?;}
                    if self.profile(ctx.profile).is_construction(){if let Some(p)=provider(ctx,o){present_details(p,PresentationSubject{schema:o.schema,payload:&o.payload,transform:o.transform},ctx,self.radians(ctx.settings),out)?;}}
                }
            }
        }else if complete{
            let p=self.preview(ctx,&json!({"construction":Command::Capture{points,snap:None,anchors:Vec::new(),intersection:None}}))?;
            for (t,paths) in p.groups{for primitive in paths{if let Primitive::Path{commands,fill,stroke}=primitive{out.push(Primitive::Path{commands:commands.iter().map(|p|p.transformed(t)).collect(),fill,stroke});}}}
            out.extend(p.paths);
        }else{self.draw_capture_guides(&points,ctx,out)?;}
        Ok(())
    }
    fn context_menu(&self,_ctx:&ToolRead<'_>,_at:Point)->Result<Option<ToolMenu>>{Ok(None)}
    fn apply(&self,ctx:&mut ToolContext<'_>,input:Value)->Result<()>{
        if let Some(settings)=input.get("settings"){
            let old=self.settings_for(ctx.settings,ctx.profile)?;
            let spec=self.parameters_for(ctx.profile);
            let overrides=update_parameter_overrides(&spec,ctx.settings.get("style").unwrap_or(&Value::Null),settings)?;
            let style=resolve_parameters(&spec,&overrides)?;
            let mode_changed=self.0.construction_parameters().iter().any(|p|old[p.key]!=style[p.key]);
            if ctx.settings.is_null(){*ctx.settings=json!({});}
            if mode_changed{ctx.settings.as_object_mut().unwrap().remove("points");ctx.settings.as_object_mut().unwrap().remove("draft_transform");ctx.settings.as_object_mut().unwrap().remove("anchors");}
            if style["lock_snaps"].as_bool()==Some(false){ctx.settings.as_object_mut().unwrap().remove("anchors");}
            ctx.settings["style"]=overrides;
            return Ok(());
        }
        if let Some(command)=input.get("construction"){
            match serde_json::from_value::<Command>(command.clone())?{
                Command::Unlock{id,handle}=>{
                    {
                        let read=ctx.read();
                        let Some(o)=editable(&read,id)else{return Err("not a selected compatible object".into());};
                        if !points(&read)?.is_empty()||!read.selection.contains(&id)||!self.editable_target(&read,o)?{return Err("not a selected compatible object".into());}
                    }
                    detach_geometry_handle(ctx,id,&handle)
                }
                Command::Convert{id,method}=>{
                    if !points(&ctx.read())?.is_empty()||!ctx.selection.contains(&id)||!ctx.document.objects().iter().any(|o|o.id==id&&o.type_id==self.0.object().id()){return Err("not a selected compatible object".into());}
                    let spec=self.0.construction_parameters();let method=resolve_parameters(&spec,&method)?;
                    if !self.0.representations().into_iter().any(|(_,m)|resolve_parameters(&spec,&m).ok().as_ref()==Some(&method)){return Err("unsupported representation".into());}
                    let target=geometry_edit_target(ctx.contributions,ctx.document,id)?;
                    ctx.document.set_construction(target,method)
                }
                Command::RotateDraft{transform}=>{
                    let p=points(&ctx.read())?;if !self.needs_confirm(ctx.settings,ctx.profile)?||self.rotation_frame(&p,&ctx.read(),transform)?.is_none()||transform.inverse().is_none(){return Err("invalid draft rotation".into());}
                    ctx.settings["draft_transform"]=serde_json::to_value(transform)?;ctx.settings.as_object_mut().unwrap().remove("anchors");Ok(())
                }
                Command::Confirm=>{let p=points(&ctx.read())?;if !self.needs_confirm(ctx.settings,ctx.profile)?||p.len()!=self.count(ctx.settings,ctx.profile)?{return Err("no complete draft".into());}let shape=self.shape(&p,ctx.settings,ctx.profile)?;let anchors=captured_anchors(ctx.settings)?;self.insert(ctx,shape,true,anchors,None)}
                Command::Accept|Command::Cancel=>{if let Some(s)=ctx.settings.as_object_mut(){s.remove("points");s.remove("draft_transform");s.remove("anchors");s.remove("edit_reference");}ctx.selection.clear();Ok(())}
                Command::Back=>{
                    let mut prior=points(&ctx.read())?;
                    let mut offset=0;
                    for capture in self.captures(ctx.settings,ctx.profile)?{
                        let end=offset+capture.arity();
                        if prior.len()<=end{prior.truncate(offset);break;}
                        offset=end;
                    }
                    let mut anchors=captured_anchors(ctx.settings)?;anchors.retain(|(index,_)|*index<prior.len());
                    if let Some(s)=ctx.settings.as_object_mut(){
                        if prior.is_empty(){s.remove("points");s.remove("draft_transform");s.remove("anchors");}else{s.insert("points".into(),serde_json::to_value(prior)?);s.insert("anchors".into(),serde_json::to_value(anchors)?);}
                    }
                    Ok(())
                }
                Command::ReusePoint{id}=>{
                    let o=ctx.document.editable_object(id).ok_or("point not editable")?;
                    if o.type_id!=self.0.object().id()||self.0.object().geometry().and_then(|g|g.independent_point_handle()).is_none(){return Err("not a reusable point".into());}
                    ctx.selection.clear();ctx.selection.insert(id);
                    if let Some(s)=ctx.settings.as_object_mut(){s.remove("edit_reference");}
                    Ok(())
                }
                Command::Select{id}|Command::Remove{id}=>{
                    {
                        let read=ctx.read();
                        let Some(o)=editable(&read,id)else{return Err("not an editable reference".into());};
                        if !self.0.shows_references()||!is_editable_reference(&read,o)?{return Err("not an editable reference".into());}
                    }
                    if matches!(serde_json::from_value::<Command>(command.clone())?,Command::Remove{..}){ctx.document.remove(id)?;ctx.selection.clear();if let Some(s)=ctx.settings.as_object_mut(){s.remove("edit_reference");}}
                    else{
                        ctx.selection.clear();ctx.selection.insert(id);
                        if ctx.settings.is_null(){*ctx.settings=json!({});}
                        ctx.settings["edit_reference"]=json!(id);
                    }
                    Ok(())
                }
                Command::Adjust{edit,..}=>{
                    {
                        let read=ctx.read();
                        let Some(o)=editable(&read,edit.id)else{return Err("wrong adjustment type".into());};
                        if !self.editable_target(&read,o)?{return Err("wrong adjustment type".into());}
                    }
                    apply_adjustment(ctx,&edit)
                }
                Command::Capture{points,anchors,intersection,..}=>{
                    if points.len()>self.count(ctx.settings,ctx.profile)?||points.is_empty()||!points.iter().copied().all(finite){return Err("invalid capture".into());}
                    if points.len()==self.count(ctx.settings,ctx.profile)?&&!self.needs_confirm(ctx.settings,ctx.profile)?{let shape=self.shape(&points,ctx.settings,ctx.profile)?;self.insert(ctx,shape,true,anchors,intersection)}
                    else{if ctx.settings.is_null(){*ctx.settings=json!({});}ctx.settings["points"]=serde_json::to_value(points)?;ctx.settings["anchors"]=serde_json::to_value(anchors)?;ctx.settings.as_object_mut().unwrap().remove("edit_reference");ctx.selection.clear();Ok(())}
                }
            }
        }else{
            // Programmatic insertion uses the exact same object codec.
            let shape=if input.get("payload").is_some()&&input.get("transform").is_some(){serde_json::from_value(input)?}else{ObjectDraft::local(input)};
            self.insert(ctx,shape,false,Vec::new(),None)
        }
    }
}
impl<S:Construction> GestureTool for ConstructionTool<S>{
    fn input(&self,samples:&[PointerSample],ctx:&ToolRead<'_>)->Result<Option<Value>>{
        let prior=points(ctx)?;
        if prior.len()==self.count(ctx.settings,ctx.profile)?&&self.needs_confirm(ctx.settings,ctx.profile)?{
            let(a,b)=gesture_points(samples,ctx)?;let t=self.draft_transform(ctx.settings);
            if let Some(frame)=self.rotation_frame(&prior,ctx,t)?{if dist(a,frame.rotation_handle(ctx.view))<=ctx.control_tolerance(8.){
                let pivot=frame.pivot();let angle=snapped_rotation(ctx,frame,a,b,None,&self.settings_for(ctx.settings,ctx.profile)?)?;
                return Ok(Some(json!({"construction":Command::RotateDraft{transform:t.then(Transform::rotation_about(pivot,angle))}})));
            }}
            let controls=self.draft_controls(&prior,ctx,t)?;
            // A completed draft can be accepted with a tap away from its
            // adjustment affordances, without requiring the confirm button.
            if self.profile(ctx.profile).is_construction()&&dist(a,b)*ctx.view.scale<=8.
                &&draft_control_at_with_precision(&controls,a,ctx.view,ctx.input_precision).is_none()
                &&self.shape(&prior,ctx.settings,ctx.profile).is_ok(){
                return Ok(Some(json!({"construction":Command::Confirm})));
            }
            let mut snap=None;
            let next=if let Some((control,anchor))=draft_control_at_with_precision(&controls,a,ctx.view,ctx.input_precision){
                if let Some(mut motion)=control.command(Transform::default(),anchor,a,b,ctx.view){
                    match (control.gesture,control.target){
                        (ControlGesture::DragAlong{axis},ControlTarget::Segment{end})=>{
                            let shift=Transform::translation(motion);
                            let tolerance=self.settings_for(ctx.settings,ctx.profile)?["geometry_snap_distance"].as_f64().unwrap_or(self.profile(ctx.profile).snap_distance())/ctx.view.scale;
                            if let Some((correction,hit))=if tolerance>0.{ctx.snap_segment_along(shift.apply(control.position),shift.apply(end),axis,tolerance)?}else{None}{
                                motion=Point::new(motion.x+correction.x,motion.y+correction.y);snap=Some(hit);
                            }
                        }
                        (ControlGesture::Drag,_)=>{
                            let target=Point::new(anchor.x+motion.x,anchor.y+motion.y);
                            let tolerance=self.settings_for(ctx.settings,ctx.profile)?["geometry_snap_distance"].as_f64().unwrap_or(self.profile(ctx.profile).snap_distance())/ctx.view.scale;
                            snap=if tolerance>0.{ctx.snap_hit(target,tolerance)?}else{None};
                            if let Some(hit)=snap{motion=delta(anchor,hit.point);}
                        }
                        _=>{}
                    }
                    {let inv=t.inverse().ok_or("invalid draft transform")?;let local=delta(inv.apply(Point::new(0.,0.)),inv.apply(motion));self.0.edit_draft(&prior,&control.key,local,&self.settings_for(ctx.settings,ctx.profile)?)?}
                }else{prior}
            }else{prior};return Ok(Some(json!({"construction":Command::Capture{points:next,snap,anchors:Vec::new(),intersection:None}})));
        }
        if prior.is_empty()&&self.selected_reference_accepts(ctx,samples)?{
            return Ok(Some(json!({"construction":Command::Accept})));
        }
        let point_creator=self.0.shows_references()&&self.0.object().geometry().and_then(|g|g.independent_point_handle()).is_some();
        if prior.is_empty()&&point_creator{
            let (_,at)=gesture_points(samples,ctx)?;
            let settings=self.settings_for(ctx.settings,ctx.profile)?;
            let tolerance=settings["geometry_snap_distance"].as_f64().unwrap_or(self.profile(ctx.profile).snap_distance())/ctx.view.scale;
            let lock=settings["lock_snaps"].as_bool().unwrap_or(false);
            if tolerance>0.{
                if let Some(m)=ctx.snap_match(at,tolerance)?{
                    if let Some(target)=&m.target{
                        let target=canonical_point_target(ctx.contributions,ctx.document,target)?;
                        if target.feature.coordinate.is_null()&&ctx.document.editable_object(target.object_id).is_some_and(|o|o.type_id==self.0.object().id()){
                            return Ok(Some(json!({"construction":Command::ReusePoint{id:target.object_id}})));
                        }
                    }
                    if lock&&m.hit.kind==SnapKind::Intersection{
                        let relation=m.intersection.ok_or("intersection curve has no persistent feature identity")?;
                        return Ok(Some(json!({"construction":Command::Capture{points:vec![m.hit.point],snap:Some(m.hit),anchors:Vec::new(),intersection:Some(relation)}})));
                    }
                }
            }
        }
        if prior.is_empty()&&!self.0.shows_references(){
            let (a,b)=gesture_points(samples,ctx)?;
            let only_type=Some(self.0.object().id());
            if let Some((edit,feedback))=adjustment_with_feedback_mode(ctx,a,b,only_type,self.0.snap_translation_anchors(),self.settings_for(ctx.settings,ctx.profile)?["geometry_snap_distance"].as_f64().unwrap_or(self.profile(ctx.profile).snap_distance()))?{return Ok(Some(json!({"construction":Command::Adjust{edit,feedback}})));}
        }
        let settings=self.settings_for(ctx.settings,ctx.profile)?;
        let handles=if settings["lock_snaps"].as_bool()==Some(true){self.0.attachment_handles(&settings)}else{vec![]};
        let anchors=if handles.is_empty(){Vec::new()}else{captured_anchors(ctx.settings)?};
        let tolerance=settings["geometry_snap_distance"].as_f64().unwrap_or(self.profile(ctx.profile).snap_distance())/ctx.view.scale;
        let (points,snap,anchors)=collect(tolerance,self.captures(ctx.settings,ctx.profile)?,prior,anchors,&handles,samples,ctx,|index,prior,raw|{
            if settings["snap_property"].as_str().is_none_or(|p|p=="off"){return Ok(raw);}
            let format=ctx.measurement_format_at(prior.first().copied().unwrap_or(raw),false)?;
            Ok(self.0.capture_mapping(index,prior,&settings,format).map_or(raw,|mapping|mapping.apply(raw,&settings)))
        },|index,anchor,raw,target|self.0.constrain_tangent(index,anchor,raw,target,samples,ctx,&settings))?;
        Ok(Some(json!({"construction":Command::Capture{points,snap,anchors,intersection:None}})))
    }
    fn preview(&self,ctx:&ToolRead<'_>,input:&Value)->Result<GesturePreview>{
        let command:Command=serde_json::from_value(input["construction"].clone())?;
        let mut draft_transform=self.draft_transform(ctx.settings);
        let command=match command{Command::RotateDraft{transform}=>{draft_transform=transform;Command::Capture{points:points(ctx)?,snap:None,anchors:Vec::new(),intersection:None}},other=>other};
        let mut preview=GesturePreview::new(ctx.view);preview.replace_overlay=true;
        match command{
            Command::Adjust{edit,feedback}=>{
                let mut p=preview_adjustment_with_references(ctx,&edit,self.profile(ctx.profile).is_construction())?;
                feedback.draw(ctx.view,&mut p.paths);
                if self.profile(ctx.profile).is_construction(){if let Some(o)=ctx.document.objects().iter().find(|o|o.id==edit.id){
                    if let Some(provider)=provider(ctx,o){present_details(provider,PresentationSubject{schema:o.schema,payload:edit.payload.as_ref().unwrap_or(o.payload.as_ref()),transform:edit.transform},ctx,self.radians(ctx.settings),&mut p.paths)?;}
                }}return Ok(p);
            },
            Command::Accept|Command::Cancel=>{
                if self.profile(ctx.profile).is_construction(){ctx.reference_overlay(&mut preview.paths)?;}
            }
            Command::Unlock{..}|Command::Convert{..}|Command::RotateDraft{..}|Command::Back|Command::Confirm|Command::Select{..}|Command::ReusePoint{..}|Command::Remove{..}=>{},
            Command::Capture{points,snap,..}=>{
                if points.len()==self.count(ctx.settings,ctx.profile)?{
                    // Invalid intermediate geometry (e.g. zero radius) still
                    // displays the construction guides and can be corrected.
                    if let Ok(mut shape)=self.shape(&points,ctx.settings,ctx.profile){
                        let inv=self.draft_transform(ctx.settings).inverse().ok_or("invalid draft transform")?;
                        shape.transform=shape.transform.then(inv).then(draft_transform);
                        let mut paths=vec![];
                        if let Some(reference)=reference_world_paths(self.0.object(),1,&shape.payload,shape.transform,ctx.view,ctx.screen_extent,0.65)?{
                            preview.paths.extend(reference);
                        }else{self.0.object().render(1,&shape.payload,&mut paths)?;}
                        if let Some(style)=self.outline(ctx.settings,ctx.profile)?{style.apply(&mut paths);}
                        preview.groups.push((shape.transform,paths));
                        if self.profile(ctx.profile).is_construction()||self.needs_confirm(ctx.settings,ctx.profile)?{present_details(self.0.object(),PresentationSubject{schema:1,payload:&shape.payload,transform:shape.transform},ctx,self.radians(ctx.settings),&mut preview.paths)?;}
                    }
                }
                if self.profile(ctx.profile).is_construction(){ctx.reference_overlay(&mut preview.paths)?;}
                let controls=self.draft_controls(&points,ctx,draft_transform)?;
                if let Some(frame)=self.rotation_frame(&points,ctx,draft_transform)?{frame.draw(ctx.view,&mut preview.paths);}
                if controls.is_empty(){if self.profile(ctx.profile).is_construction()||self.captures(ctx.settings,ctx.profile)?.len()>1{self.draw_capture_guides(&points,ctx,&mut preview.paths)?;}}else{draw_draft_controls(&controls,ctx.view,&mut preview.paths);}
                if let Some(hit)=snap{hit.draw(ctx.view,&mut preview.paths);}
            }
        }
        Ok(preview)
    }
}
pub fn gesture_points(samples:&[PointerSample],ctx:&ToolRead<'_>)->Result<(Point,Point)>{
    Ok((ctx.view.to_document(samples.first().ok_or("empty gesture")?.position),ctx.view.to_document(samples.last().ok_or("empty gesture")?.position)))
}

/// Generic edit description, independent of the plugin's semantic payload.
#[derive(Clone,Debug,Serialize,Deserialize)]
pub struct Adjustment{pub id:u64,pub transform:Transform,pub payload:Option<Value>}
#[derive(Clone,Debug,Default,Serialize,Deserialize)]
pub struct AdjustmentFeedback{pub guides:Vec<(Point,Point)>,pub snap:Option<SnapHit>}
impl AdjustmentFeedback{
    pub fn draw(&self,view:Viewport,out:&mut Vec<Primitive>){draw_alignment_guides(&self.guides,view,out);if let Some(hit)=self.snap{hit.draw(view,out);}}
}
fn editable<'a>(ctx:&'a ToolRead<'_>,id:u64)->Option<&'a Object>{
    ctx.document.objects().iter().find(|o|o.id==id&&!o.geometry_unavailable&&ctx.document.layers().iter().any(|l|l.id==o.layer&&l.visible&&!l.locked))
}
fn provider<'a>(ctx:&'a ToolRead<'_>,o:&Object)->Option<&'a dyn ObjectType>{
    ctx.contributions.objects.get(o.type_id.as_str()).map(|p|p.0.as_ref())
}
fn is_editable_reference(ctx:&ToolRead<'_>,o:&Object)->Result<bool>{
    let Some(p)=provider(ctx,o)else{return Ok(false);};
    Ok(p.editing().is_some()&&p.reference_paths(o.schema,&o.payload)?.is_some())
}
/// A selection-owned, transient pivot anchored in the first selected root's
/// local coordinates. It follows group transformations and is reset when
/// membership changes; no document payload or undo entry is required.
#[derive(Clone,Debug)]
pub(crate) struct SelectionPivot{
    selection:BTreeSet<u64>,anchor:u64,local:Point,
}
fn rotation_pivot_for(ctx:&ToolRead<'_>,frame:SelectionFrame,proposed:Option<&Object>)->Point{
    if let Some(p)=ctx.selection_pivot.filter(|p|&p.selection==ctx.selection){
        if let Some(o)=proposed.filter(|o|o.id==p.anchor).or_else(||editable(ctx,p.anchor)){
            return o.transform.apply(p.local);
        }
    }
    frame.pivot()
}
pub fn selection_rotation_pivot(ctx:&ToolRead<'_>,frame:SelectionFrame)->Point{
    rotation_pivot_for(ctx,frame,None)
}
/// The ring is a distinct hit region; keep its interior available for
/// translating the selection or editing a semantic handle.
pub(crate) fn selection_pivot_drag(ctx:&ToolRead<'_>,frame:SelectionFrame,a:Point,b:Point)->Result<Option<SelectionPivot>>{
    let pivot=selection_rotation_pivot(ctx,frame);
    let radius=dist(a,pivot)*ctx.view.scale;
    if !(7.0..=13.0).contains(&radius)||!finite(b){return Ok(None);}
    let Some(anchor)=ctx.selection_roots(ctx.selection).iter().copied().find(|id|editable(ctx,*id).is_some())else{return Ok(None);};
    let inverse=editable(ctx,anchor).and_then(|o|o.transform.inverse()).ok_or("invalid pivot anchor")?;
    let local=inverse.apply(Point::new(pivot.x+b.x-a.x,pivot.y+b.y-a.y));
    if !finite(local){return Err("invalid selection pivot".into());}
    Ok(Some(SelectionPivot{selection:ctx.selection.clone(),anchor,local}))
}
pub fn draw_selection_pivot(p:Point,view:Viewport,out:&mut Vec<Primitive>){
    let r=10./view.scale;
    let commands=(0..=32).map(|i|{
        let angle=i as f64*std::f64::consts::TAU/32.;
        let q=Point::new(p.x+r*angle.cos(),p.y+r*angle.sin());
        if i==0{PathCommand::Move(q)}else{PathCommand::Line(q)}
    }).chain(std::iter::once(PathCommand::Close)).collect();
    out.push(stroke(Color(223,153,68),1.5/view.scale,commands));
}
/// Oriented frame is expressed in its local coordinates. The rotation
/// affordance is offset in screen units, even on scaled placements.
#[derive(Clone,Copy,Debug)]
pub struct SelectionFrame{pub bounds:[f64;4],pub transform:Transform}
impl SelectionFrame{
    pub fn pivot(self)->Point{
        let[x,y,r,b]=self.bounds;self.transform.apply(Point::new((x+r)/2.,(y+b)/2.))
    }
    fn top(self)->Point{let[x,y,r,_]=self.bounds;self.transform.apply(Point::new((x+r)/2.,y))}
    pub fn rotation_handle(self,view:Viewport)->Point{
        let top=self.top();let pivot=self.pivot();
        let d=delta(pivot,top);let l=d.x.hypot(d.y);
        let n=if l>1e-9{Point::new(d.x/l,d.y/l)}else{let t=self.transform.0;let n=t[2].hypot(t[3]);if n>0.{Point::new(-t[2]/n,-t[3]/n)}else{Point::new(0.,-1.)}};
        Point::new(top.x+n.x*24./view.scale,top.y+n.y*24./view.scale)
    }
    pub fn contains(self,p:Point)->bool{
        let Some(inv)=self.transform.inverse()else{return false;};
        let p=inv.apply(p);let[x,y,r,b]=self.bounds;
        p.x>=x&&p.x<=r&&p.y>=y&&p.y<=b
    }
    pub fn draw_outline(self,view:Viewport,out:&mut Vec<Primitive>){
        let[x,y,r,b]=self.bounds;let p=|x,y|self.transform.apply(Point::new(x,y));let blue=Color(70,140,230);
        out.push(stroke(blue,1./view.scale,vec![PathCommand::Move(p(x,y)),PathCommand::Line(p(r,y)),PathCommand::Line(p(r,b)),PathCommand::Line(p(x,b)),PathCommand::Close]));
    }
    pub fn draw(self,view:Viewport,out:&mut Vec<Primitive>){
        self.draw_outline(view,out);let blue=Color(70,140,230);
        let rotate=self.rotation_handle(view);
        out.push(stroke(blue,1./view.scale,vec![PathCommand::Move(self.top()),PathCommand::Line(rotate)]));
        out.push(dot(rotate,view,Color(223,153,68)));
    }
}
/// Selection presentation is independent of the AABB broad phase.
pub fn selection_frame_parameter()->Parameter{
    Parameter::choice("selection_frame","Selection frame",json!("local"),vec![
        ("Tight",json!("tight")),("Object aligned",json!("local")),("Axis aligned",json!("axis"))
    ]).describe("Fit a minimum-area oriented rectangle, preserve object axes, or align to canvas axes.")
}
fn frame_mode(ctx:&ToolRead<'_>)->&'static str{
    match ctx.settings["selection_frame"].as_str(){
        Some("tight")=>"tight",
        Some("axis")=>"axis",
        _=>"local",
    }
}
fn hull_frame<'a>(ctx:&ToolRead<'_>,objects:impl IntoIterator<Item=&'a Object>,axis:bool)->Result<Option<SelectionFrame>>{
    let mut objects=objects.into_iter();
    let Some(first)=objects.next()else{return Ok(None);};
    let objects=std::iter::once(first).chain(objects);
    if axis{
        // Axis-aligned bounds require only four extrema, not a materialized
        // world-space point buffer. Reuse each cached local hull directly.
        let mut bounds:Option<[f64;4]>=None;
        for o in objects{
            for p in ctx.contributions.selection_hull(o)?.iter(){
                let p=o.transform.apply(*p);
                if !p.x.is_finite()||!p.y.is_finite(){continue;}
                bounds=Some(match bounds{
                    None=>[p.x,p.y,p.x,p.y],
                    Some(b)=>[b[0].min(p.x),b[1].min(p.y),b[2].max(p.x),b[3].max(p.y)],
                });
            }
        }
        return Ok(bounds.map(|bounds|SelectionFrame{bounds,transform:Transform::default()}));
    }
    let mut points=vec![];
    for o in objects{
        points.extend(ctx.contributions.selection_hull(o)?.iter().map(|p|o.transform.apply(*p)));
    }
    let t=first.transform.0;
    Ok(enclosing_frame(&convex_hull(points),Point::new(t[0],t[1])))
}
pub fn object_frame(ctx:&ToolRead<'_>,o:&Object)->Result<Option<SelectionFrame>>{
    if o.geometry_unavailable{return Ok(None);}
    match frame_mode(ctx){
        "tight"=>return hull_frame(ctx,std::iter::once(o),false),
        "axis"=>return hull_frame(ctx,std::iter::once(o),true),
        _=>{}
    }
    let mut local=o.clone();local.transform=Transform::default();
    let bounds=match ctx.object_bounds(&local)?{
        Some(b)=>Some(b),
        None=>provider(ctx,o).map(|p|p.reference_paths(o.schema,&o.payload)).transpose()?.flatten().and_then(|paths|crate::interaction::conservative_bounds(&paths,Transform::default()))
    };
    Ok(bounds.map(|bounds|SelectionFrame{bounds,transform:o.transform}))
}
pub fn group_frame(ctx:&ToolRead<'_>)->Result<Option<SelectionFrame>>{
    let ids=ctx.selection_roots(ctx.selection);
    let Some(first)=ids.iter().find_map(|id|editable(ctx,*id))else{return Ok(None);};
    if ids.len()==1{return object_frame(ctx,first);}
    if matches!(frame_mode(ctx),"tight"|"axis"){
        let objects=ids.iter().filter_map(|id|editable(ctx,*id));
        return hull_frame(ctx,objects,frame_mode(ctx)=="axis");
    }
    let t=first.transform.0;
    let frame=Transform::axis_frame(Point::new(0.,0.),Point::new(t[0],t[1])).unwrap_or_default();
    let inv=frame.inverse().ok_or("invalid selection frame")?;
    let mut bounds:Option<[f64;4]>=None;
    for id in ids{
        if let Some(o)=editable(ctx,id){
            let mut o=o.clone();o.transform=o.transform.then(inv);
            if let Some(b)=ctx.object_bounds(&o)?.or(provider(ctx,&o).map(|p|p.reference_paths(o.schema,&o.payload)).transpose()?.flatten().and_then(|paths|crate::interaction::conservative_bounds(&paths,o.transform))){bounds=Some(match bounds{None=>b,Some(a)=>[a[0].min(b[0]),a[1].min(b[1]),a[2].max(b[2]),a[3].max(b[3])]});}
        }
    }
    Ok(bounds.map(|bounds|SelectionFrame{bounds,transform:frame}))
}
/// Shared rotation settings, used by the rotation tool and any plugin
/// that offers an oriented frame. Step zero permits free rotation.
pub fn alignment_parameter(profile:InteractionProfile)->Parameter{Parameter::number("alignment_distance","Object alignment distance (px)",profile.snap_distance(),0.,32.,&[0.,3.,5.,8.,12.,20.]).advanced()}
pub fn rotation_parameters()->Vec<Parameter>{rotation_parameters_for(InteractionProfile::Normal)}
pub fn rotation_parameters_for(profile:InteractionProfile)->Vec<Parameter>{
    vec![
        Parameter::number("rotation_step","Rotation step (°)",profile.angle_step(),0.,180.,&[0.,0.1,0.5,1.,5.,10.,15.,45.,90.])
            .describe("Snap the absolute frame orientation to the nearest increment. Zero disables increments."),
        Parameter::toggle("rotation_follow_guides","Snap rotation to guides",true)
            .describe("Align a frame edge with nearby geometry before applying the angle increment."),
        Parameter::number("rotation_guide_angle","Guide capture angle (°)",profile.alignment_angle(),0.,45.,&[1.,3.,5.,10.,20.]).advanced()
            .visible_when("rotation_follow_guides",json!(true)),
        Parameter::number("rotation_guide_distance","Guide capture distance (px)",12.,1.,64.,&[4.,8.,12.,20.,32.]).advanced()
            .visible_when("rotation_follow_guides",json!(true)),
    ]
}
/// Absolute frame orientation rather than a rounded relative displacement:
/// a previously rotated object still reaches exact grid directions.
pub fn quantized_rotation(base:f64,delta:f64,step:f64)->f64{
    let value=(base+delta).to_degrees();
    let snap=ScalarSnap{step,targets:vec![],tolerance:0.,period:Some(360.)};
    snap.snap(value).to_radians()-base
}
/// Resolve an angle using shared geometry. Probe the prospective edge
/// midpoints and corners, excluding the moving selection itself. Magnetic
/// alignment takes precedence over quantization and preserves exact tangents.
pub fn snapped_rotation(ctx:&ToolRead<'_>,frame:SelectionFrame,a:Point,b:Point,exclude:Option<u64>,settings:&Value)->Result<f64>{
    snapped_rotation_about(ctx,frame,frame.pivot(),a,b,exclude,settings)
}
pub fn snapped_rotation_about(ctx:&ToolRead<'_>,frame:SelectionFrame,pivot:Point,a:Point,b:Point,exclude:Option<u64>,settings:&Value)->Result<f64>{
    if dist(a,b)*ctx.view.scale<=3.{return Ok(0.);}
    let Some(raw)=Transform::angle_between(pivot,a,b)else{return Ok(0.);};
    let [x,y,u,w,_,_]=frame.transform.0;
    let base=y.atan2(x);
    if settings["rotation_follow_guides"].as_bool().unwrap_or(true){
        let tolerance=settings["rotation_guide_distance"].as_f64().unwrap_or(12.)/ctx.view.scale;
        let limit=settings["rotation_guide_angle"].as_f64().unwrap_or(ctx.profile.alignment_angle()).to_radians();
        let [l,t,r,b]=frame.bounds;
        let cx=(l+r)/2.;let cy=(t+b)/2.;
        let pose=frame.transform.then(Transform::rotation_about(pivot,raw));
        let mut best:Option<(f64,f64)>=None;
        let mut excluded=ctx.selection.clone();
        excluded.extend(exclude);
        let excluded=ctx.geometry_snap_exclusions(&excluded);
        for p in [Point::new(l,t),Point::new(r,t),Point::new(r,b),Point::new(l,b),Point::new(cx,t),Point::new(cx,b),Point::new(l,cy),Point::new(r,cy)]{
            for (distance,direction) in ctx.nearby_tangents(pose.apply(p),tolerance,|id|!excluded.contains(&id))?{
                for axis in [base,w.atan2(u)]{
                    let correction=(direction.y.atan2(direction.x)-axis-raw+std::f64::consts::FRAC_PI_2).rem_euclid(std::f64::consts::PI)-std::f64::consts::FRAC_PI_2;
                    if correction.abs()<=limit&&best.is_none_or(|(c,d)|correction.abs()<c.abs()||(correction.abs()==c.abs()&&distance<d)){
                        best=Some((correction,distance));
                    }
                }
            }
        }
        if let Some((correction,_))=best{return Ok(raw+correction);}
    }
    Ok(quantized_rotation(base,raw,settings["rotation_step"].as_f64().unwrap_or(ctx.profile.angle_step())))
}
#[test]
fn rotation_quantizes_absolute_orientation(){
    let rad=|n:f64|n.to_radians();
    for (base,delta,step,expected) in [(0.,17.6,1.,18.),(12.3,5.1,1.,17.),(0.,17.6,5.,20.),(12.3,5.1,0.,17.4),(-10.,-8.2,1.,-18.)]{
        let out=(rad(base)+quantized_rotation(rad(base),rad(delta),step)).to_degrees();
        assert!((out-expected).abs()<1e-9,"{out} != {expected}");
    }
}
/// Common group rotation/translation uses one transform about a common pivot.
pub fn group_adjustment(ctx:&ToolRead<'_>,a:Point,b:Point,rotate_anywhere:bool)->Result<Option<(SelectionFrame,Transform)>>{Ok(group_adjustment_with_feedback(ctx,a,b,rotate_anywhere)?.map(|(frame,change,_)|(frame,change)))}
pub fn group_adjustment_with_feedback(ctx:&ToolRead<'_>,a:Point,b:Point,rotate_anywhere:bool)->Result<Option<(SelectionFrame,Transform,AdjustmentFeedback)>>{
    if ctx.selection.len()<2{return Ok(None);}
    let Some(frame)=group_frame(ctx)?else{return Ok(None);};
    let rotating=rotate_anywhere||dist(a,frame.rotation_handle(ctx.view))<=ctx.control_tolerance(8.);
    if !rotating&&!frame.contains(a){return Ok(None);}
    let mut feedback=AdjustmentFeedback::default();
    let change=if dist(a,b)*ctx.view.scale<=3.{Transform::default()}else if rotating{
        let pivot=selection_rotation_pivot(ctx,frame);Transform::rotation_about(pivot,snapped_rotation_about(ctx,frame,pivot,a,b,None,ctx.settings.get("style").unwrap_or(ctx.settings))?)
    }else{let aligned=ctx.translation_alignment(&ctx.selection_roots(ctx.selection),delta(a,b))?;feedback.guides=aligned.guides;Transform::translation(aligned.delta)};
    Ok(Some((frame,change,feedback)))
}
/// Resolve the authority of an editable shape without redirecting ordinary
/// path consumers whose providers do not offer reverse editing.
fn geometry_edit_target(c:&Contributions,doc:&Document,mut id:u64)->Result<u64>{
    loop{
        let o=doc.editable_object(id).ok_or("object not editable")?;
        let Some(source_id)=o.path_source else{return Ok(id);};
        let source=doc.object(source_id).ok_or("missing appearance source")?;
        let provider=c.objects.get(&o.type_id).ok_or("missing appearance provider")?;
        if provider.0.edit_source_geometry(o.schema,&o.payload,&source.type_id,source.schema,&source.payload)?.is_none(){return Ok(id);}
        id=source_id;
    }
}
/// Switch editing coordinates without rewriting shape payloads or
/// detaching constraints. Linked appearances inherit source metadata.
pub fn set_geometry_editing_representation(ctx:&mut ToolContext<'_>,id:u64,mode:&str)->Result<()>{
    let (modes,_)=ctx.read().geometry_editing_representations(id)?;
    if !modes.iter().any(|m|m.id==mode){return Err("unknown editing representation".into());}
    let target=geometry_edit_target(ctx.contributions,ctx.document,id)?;
    let o=ctx.document.editable_object(target).ok_or("object not editable")?;
    let mut method=o.construction.clone().unwrap_or_else(||json!({}));
    method.as_object_mut().ok_or("invalid construction metadata")?.insert("editing_representation".into(),json!(mode));
    ctx.document.set_construction(target,method)?;
    ctx.selection.clear();ctx.selection.insert(id);Ok(())
}
/// Detach an incidence without losing the defining position. Shared or
/// constrained targets become new independent points where supported.
pub fn detach_geometry_handle(ctx:&mut ToolContext<'_>,id:u64,handle:&str)->Result<()>{
    let id=geometry_edit_target(ctx.contributions,ctx.document,id)?;
    let receiver=ctx.document.object(id).ok_or("missing receiver")?;
    let binding=receiver.geometry_bindings.get(handle).cloned().ok_or("missing geometry binding")?;
    let type_id=if let Some(provider)=ctx.contributions.objects.get(&receiver.type_id){
        if provider.0.reference_paths(receiver.schema,&receiver.payload)?.is_some(){
            provider.0.geometry().and_then(|g|g.defining_point_type())
        }else{None}
    }else{None};
    if let Some(type_id)=type_id{
        let world=ctx.read().resolve_geometry_anchor(&binding)?.ok_or("unavailable defining position")?;
        let layer=receiver.layer;
        // A sole, already independent defining point needs
        // no replacement. Shared or constrained targets do.
        let independent=independent_binding_target(ctx.contributions,ctx.document,&binding).is_some();
        let references=ctx.document.objects().iter().flat_map(|o|o.geometry_bindings.values()).filter(|b|b.object_id==binding.object_id).take(2).count();
        if independent&&references==1{return Ok(());}
        let target=insert_independent_point(ctx.contributions,ctx.document,layer,type_id,world)?;
        ctx.document.bind_geometry(id,handle,target)?;
    }else{ctx.document.unbind_geometry(id,handle)?;}
    Ok(())
}
impl ToolRead<'_>{
    /// Only a context action receives the generous selection halo. Normal
    /// hit testing, drag initiation, and other objects keep their tolerances.
    pub fn selected_context_hit(&self,at:Point,pixels:f64)->Result<bool>{
        if self.selection.len()!=1||!finite(at)||!pixels.is_finite()||pixels<=0.{return Ok(false);}
        let id=*self.selection.first().unwrap();
        let Some(o)=self.document.editable_object(id)else{return Ok(false);};
        let Some(p)=provider(self,o)else{return Ok(false);};
        let tolerance=pixels/self.view.scale;
        if let Some(g)=p.geometry(){
            for curve in g.curves(o.schema,&o.payload)?{
                if curve.project(at,o.transform).is_some_and(|h|h.distance<=tolerance){return Ok(true);}
            }
            if g.anchors(o.schema,&o.payload)?.iter().any(|q|dist(at,o.transform.apply(*q))<=tolerance){return Ok(true);}
        }
        if p.reference_only(){
            if let Some(paths)=reference_world_paths(p,o.schema,&o.payload,o.transform,self.view,self.screen_extent,1.)?{
                return Ok(crate::interaction::reference_path_distance(&paths,Transform::default(),at).is_some_and(|d|d<=tolerance));
            }
        }
        Ok(self.hits_along_where(&[at],tolerance,|o|o.id==id)?.contains(&id))
    }
    pub fn geometry_editing_representations(&self,id:u64)->Result<(Vec<EditingRepresentation>,Option<String>)>{
        let target=geometry_edit_target(self.contributions,self.document,id)?;
        let o=self.document.editable_object(target).ok_or("object not editable")?;
        let Some(editing)=provider(self,o).and_then(|p|p.editing())else{return Ok((vec![],None));};
        let modes=editing.editing_representations();
        let active=editing.active_editing_representation(o.schema,&o.payload,o.construction.as_ref()).map(str::to_owned);
        Ok((modes,active))
    }
    pub fn geometry_binding_handles(&self,id:u64)->Result<Vec<String>>{
        let id=geometry_edit_target(self.contributions,self.document,id)?;
        Ok(self.document.object(id).ok_or("missing geometry target")?.geometry_bindings.keys().cloned().collect())
    }
    fn property_subject(&self,id:u64)->Result<(PropertySubject<'_>,&dyn PayloadEditing)>{
        let id=geometry_edit_target(self.contributions,self.document,id)?;
        let object=self.document.editable_object(id).ok_or("object not editable")?;
        let p=provider(self,object).ok_or("missing object provider")?;
        let editing=p.editing().ok_or("object has no geometric editing capability")?;
        let handles=editing.handles(object.schema,&object.payload)?;
        let mut movable=BTreeSet::new();
        if object.intersection.is_none()&&object.attachment.is_none(){
            for h in &handles{
                let free=match object.geometry_bindings.get(&h.key){
                    None=>true,
                    Some(binding)=>p.reference_only()&&independent_binding_target(self.contributions,self.document,binding).is_some(),
                };
                if free{movable.insert(h.key.clone());}
            }
        }
        let origin=handles.first().map_or_else(||object.transform.apply(Point::new(0.,0.)),|h|object.transform.apply(h.position));
        let format=self.measurement_format_at(origin,false)?;
        Ok((PropertySubject{object,format,movable},editing))
    }
    pub fn geometry_properties(&self,id:u64)->Result<Vec<GeometryProperty>>{
        let (subject,editing)=self.property_subject(id)?;
        editing.properties(&subject)
    }
    /// Read-only metadata is available for any object, including providers
    /// that do not yet contribute a geometric property catalog.
    pub fn object_property_panel(&self,id:u64)->Result<Value>{
        let object=self.document.object(id).ok_or("object no longer exists")?;
        let source=geometry_edit_target(self.contributions,self.document,id);
        let (fields,reason)=match self.geometry_properties(id){
            Ok(fields)=>(fields,None),
            Err(e)=>(vec![],Some(e.to_string())),
        };
        Ok(json!({"object":id.to_string(),"type":object.type_id,
            "source":source.ok().map(|id|id.to_string()),"fields":fields,"reason":reason}))
    }
    pub fn geometry_property_adjustment(&self,id:u64,change:&PropertyChange)->Result<Adjustment>{
        if !change.value.is_finite(){return Err("invalid property value".into());}
        let (subject,editing)=self.property_subject(id)?;
        let o=subject.object;
        let fields=editing.properties(&subject)?;
        let field=fields.iter().find(|f|f.key==change.key).ok_or("unknown property")?;
        if let Some(reason)=field.read_only_reason{return Err(reason.into());}
        let payload=editing.edit_property(&subject,change)?;
        provider(self,o).ok_or("missing property provider")?.validate(o.schema,&payload)?;
        // Do not trust a provider to respect a constrained handle merely
        // because the property was declared editable.
        let before=editing.handles(o.schema,&o.payload)?;
        let after=editing.handles(o.schema,&payload)?;
        for h in before.iter().filter(|h|!subject.can_move(&h.key)){
            let new=after.iter().find(|a|a.key==h.key).ok_or("property edit removed a constrained handle")?;
            if dist(o.transform.apply(h.position),o.transform.apply(new.position))>1e-8{
                return Err("property edit would move a constrained handle".into());
            }
        }
        Ok(Adjustment{id:o.id,transform:o.transform,payload:Some(payload)})
    }
}
/// Plan a transform against the original snapshot. A source-owned
/// appearance redirects to its geometry; shared free defining points
/// are included exactly once, even when both guides and points are selected.
pub fn geometry_transform_plan(ctx:&ToolRead<'_>,ids:&BTreeSet<u64>,change:Transform)->Result<BTreeMap<u64,Transform>>{
    let mut targets=BTreeSet::new();
    for id in ctx.selection_roots(ids){
        let id=geometry_edit_target(ctx.contributions,ctx.document,id)?;
        let o=ctx.document.editable_object(id).ok_or("object not editable")?;
        // A derived intersection is never independently transformed.
        if o.intersection.is_some(){continue;}
        targets.insert(id);
        if !o.geometry_bindings.is_empty(){
            if let Some(provider)=ctx.contributions.objects.get(&o.type_id){
                if provider.0.reference_paths(o.schema,&o.payload)?.is_some(){
                    targets.extend(o.geometry_bindings.values().filter_map(|binding|independent_binding_target(ctx.contributions,ctx.document,binding)));
                }
            }
        }
    }
    targets.into_iter().map(|id|{
        let o=ctx.document.editable_object(id).ok_or("transform target not editable")?;
        Ok((id,o.transform.then(change)))
    }).collect()
}
pub fn apply_group_adjustment(ctx:&mut ToolContext<'_>,change:Transform)->Result<()>{
    let plan=geometry_transform_plan(&ctx.read(),ctx.selection,change)?;
    for (id,transform) in plan{ctx.document.set_transform(id,transform)?;}
    Ok(())
}
pub fn preview_group_adjustment(ctx:&ToolRead<'_>,mut frame:SelectionFrame,change:Transform)->Result<GesturePreview>{
    let mut p=GesturePreview::new(ctx.view);p.replace_overlay=true;
    p.object_transforms=geometry_transform_plan(ctx,ctx.selection,change)?;
    let pivot=change.apply(selection_rotation_pivot(ctx,frame));
    if frame_mode(ctx)=="axis"{
        let objects:Vec<_>=ctx.selection_roots(ctx.selection).iter().filter_map(|id|editable(ctx,*id).cloned()).map(|mut o|{o.transform=o.transform.then(change);o}).collect();
        if let Some(next)=hull_frame(ctx,&objects,true)?{frame=next;}
    }else{frame.transform=frame.transform.then(change);}
    frame.draw(ctx.view,&mut p.paths);draw_selection_pivot(pivot,ctx.view,&mut p.paths);Ok(p)
}
fn handle_positions(ctx:&ToolRead<'_>,o:&Object)->Result<Vec<CanvasControl>>{
    match provider(ctx,o).and_then(|p|p.editing()){
        Some(e)=>{let mut handles=e.representation_handles(o.schema,&o.payload,o.construction.as_ref(),o.transform)?;for h in &mut handles{h.radius*=ctx.input_precision;}Ok(handles)},None=>Ok(vec![])
    }
}
/// Hit precedence: rotation, semantic handles, selected interior, then the
/// caller may interpret a gesture as new construction or ordinary selection.
pub fn adjustment_at(ctx:&ToolRead<'_>,a:Point,b:Point,only_type:Option<&str>)->Result<Option<Adjustment>>{Ok(adjustment_with_feedback(ctx,a,b,only_type)?.map(|(edit,_)|edit))}
pub fn adjustment_with_feedback(ctx:&ToolRead<'_>,a:Point,b:Point,only_type:Option<&str>)->Result<Option<(Adjustment,AdjustmentFeedback)>>{
    adjustment_with_feedback_mode(ctx,a,b,only_type,false,0.)
}
/// Resolve rigid translation against every contributed anchor, not just
/// the pointer or a hard-coded pair of line endpoints. Existing binding
/// constraints remain authoritative; do not promise a snap they may undo.
pub fn anchor_translation(ctx:&ToolRead<'_>,o:&Object,raw:Point,tolerance:f64)->Result<Option<(Point,SnapHit)>>{
    if tolerance<=0.{return Ok(None);}
    let Some(geometry)=provider(ctx,o).and_then(|p|p.geometry())else{return Ok(None);};
    let mut excluded=BTreeSet::from([o.id]);
    // Free defining points move with the guide. Do not snap against them
    // or other consumers of those same moving points.
    let mut moving_points=BTreeSet::new();
    for binding in o.geometry_bindings.values(){
        let Some(point)=independent_binding_target(ctx.contributions,ctx.document,binding)else{return Ok(None);};
        moving_points.insert(point);
    }
    excluded.extend(moving_points.iter().copied());
    if !moving_points.is_empty(){
        for dependent in ctx.document.objects(){
            if dependent.geometry_bindings.values().any(|b|moving_points.contains(&b.object_id)){excluded.insert(dependent.id);}
        }
    }
    let mut best:Option<(Point,SnapHit)>=None;
    for anchor in geometry.anchors(o.schema,&o.payload)?{
        let at=o.transform.then(Transform::translation(raw)).apply(anchor);
        if let Some(hit)=ctx.snap_hit_excluding(at,tolerance,&excluded)?{
            if best.as_ref().is_none_or(|(_,old)|hit.distance<old.distance){
                best=Some((Point::new(raw.x+hit.point.x-at.x,raw.y+hit.point.y-at.y),hit));
            }
        }
    }
    Ok(best)
}
fn adjustment_with_feedback_mode(ctx:&ToolRead<'_>,a:Point,b:Point,only_type:Option<&str>,snap_anchors:bool,anchor_pixels:f64)->Result<Option<(Adjustment,AdjustmentFeedback)>>{
    if !finite(a)||!finite(b){return Err("invalid adjustment points".into());}
    for &id in ctx.selection{
        let Some(o)=editable(ctx,id)else{continue;};
        if only_type.is_some_and(|ty|ty!=o.type_id){continue;}
        if snap_anchors&&only_type.is_none()&&!is_editable_reference(ctx,o)?{continue;}
        let reference=is_editable_reference(ctx,o)?;
        let snap_anchors=snap_anchors||reference;
        let anchor_pixels=if reference&&only_type.is_none(){ctx.settings["alignment_distance"].as_f64().unwrap_or(ctx.profile.snap_distance())}else{anchor_pixels};
        let Some(frame)=object_frame(ctx,o)?else{continue;};
        if o.intersection.is_some(){
            if let Some(g)=provider(ctx,o).and_then(|p|p.geometry()){
                if g.anchors(o.schema,&o.payload)?.iter().any(|p|dist(a,o.transform.apply(*p))<=ctx.control_tolerance(8.)){
                    return Ok(Some((Adjustment{id,transform:o.transform,payload:None},AdjustmentFeedback::default())));
                }
            }
            continue;
        }
        let pivot=selection_rotation_pivot(ctx,frame);let rotation=frame.rotation_handle(ctx.view);
        let tolerance=ctx.control_tolerance(6.);
        let mut edit=Adjustment{id,transform:o.transform,payload:None};
        let mut feedback=AdjustmentFeedback::default();
        let moving=dist(a,b)*ctx.view.scale>3.;
        if dist(a,rotation)<=tolerance{
            if moving{edit.transform=o.transform.then(Transform::rotation_about(pivot,snapped_rotation_about(ctx,frame,pivot,a,b,Some(id),ctx.settings.get("style").unwrap_or(ctx.settings))?));}
            return Ok(Some((edit,feedback)));
        }
        let handles=handle_positions(ctx,o)?;
        if let Some((h,anchor))=handles.iter().filter_map(|h|h.contact_with_precision(o.transform,a,ctx.view,ctx.input_precision).map(|(s,at)|(s,h,at))).min_by(|x,y|x.0.total_cmp(&y.0)).map(|(_,h,at)|(h,at)){
            if let Some(d)=h.command(o.transform,anchor,a,b,ctx.view){
                let inverse=o.transform.inverse().ok_or("noninvertible transform")?;
                let target=inverse.apply(anchor);
                // Payload editing consumes absolute local positions; the same
                // gesture resolver supplies the local displacement.
                let local=Point::new(target.x+d.x,target.y+d.y);
                let p=provider(ctx,o).ok_or("missing provider")?;
                let editing=p.editing().ok_or("missing editing capability")?;
                let mode=o.construction.as_ref();
                let edit_payload=|position|->Result<Value>{
                    let payload=editing.edit_in_representation(o.schema,&o.payload,mode,o.transform,&h.key,position)?;
                    if editing.validates_representation_constraints(mode){
                        let (subject,source_editing)=ctx.property_subject(o.id)?;
                        let source=subject.object;
                        let before=source_editing.handles(source.schema,&source.payload)?;
                        let after=editing.handles(o.schema,&payload)?;
                        for old in before.iter().filter(|h|!subject.can_move(&h.key)){
                            let new=after.iter().find(|h|h.key==old.key).ok_or("edit removed a constrained handle")?;
                            if dist(source.transform.apply(old.position),o.transform.apply(new.position))>1e-8{
                                return Err("editing representation would move constrained geometry".into());
                            }
                        }
                    }
                    Ok(payload)
                };
                let mut payload=edit_payload(local)?;
                // A provider may project a handle onto a shape-specific axis.
                // Accept a snap only when the resulting handle actually meets
                // the target; invalid or unattainable snaps fall back to raw.
                let distance=ctx.settings["style"]["geometry_snap_distance"].as_f64()
                    .or_else(||ctx.settings["alignment_distance"].as_f64()).unwrap_or(ctx.profile.snap_distance());
                if distance>0.&&matches!(h.target,ControlTarget::Point)&&!o.geometry_bindings.contains_key(&h.key){
                    // Evaluate the real unconstrained handle location first:
                    // semantic edits may clamp or otherwise project the pointer.
                    let raw_handle=editing.representation_handles(o.schema,&payload,mode,o.transform)?.into_iter().find(|control|control.key==h.key);
                    if let Some(raw_handle)=raw_handle{
                        let world=o.transform.apply(raw_handle.position);
                        let exclude=BTreeSet::from([id]);
                        let tolerance=distance/ctx.view.scale;
                        let candidate=match h.gesture{
                            ControlGesture::Drag=>ctx.snap_hit_excluding(world,tolerance,&exclude)?.map(|hit|(hit.point,hit.point,Some(hit))),
                            ControlGesture::DragAlong{axis}=>{
                                let axis=delta(o.transform.apply(Point::new(0.,0.)),o.transform.apply(axis));
                                ctx.snap_axis_alignment(world,axis,tolerance,&exclude)?.map(|(projected,reference)|(projected,reference,None))
                            }
                            _=>None
                        };
                        if let Some((target,reference,hit))=candidate{
                            if let Ok(proposed)=edit_payload(inverse.apply(target)){
                                if p.validate(o.schema,&proposed).is_ok(){
                                    let resolved=editing.representation_handles(o.schema,&proposed,mode,o.transform)?.into_iter().find(|control|control.key==h.key);
                                    if resolved.is_some_and(|control|dist(o.transform.apply(control.position),target)<=1e-6/ctx.view.scale){
                                        payload=proposed;feedback.snap=hit;
                                        if hit.is_none(){
                                            if dist(target,reference)>1e-6/ctx.view.scale{feedback.guides.push((target,reference));}
                                            else{feedback.snap=Some(SnapHit{point:target,distance:dist(world,target),kind:SnapKind::Anchor});}
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                p.validate(o.schema,&payload)?;
                if payload!=*o.payload{edit.payload=Some(payload);}
            }
            return Ok(Some((edit,feedback)));
        }
        // A reference's axis-aligned frame can contain vast empty regions
        // (e.g. a diagonal line). Only its actual curve or defining point
        // is a translation target. Ordinary selection retains frame hits.
        let body_hit=if snap_anchors{
            if let Some(g)=provider(ctx,o).and_then(|p|p.geometry()){
                g.curves(o.schema,&o.payload)?.iter().any(|c|c.project(a,o.transform).is_some_and(|p|p.distance<=tolerance))
                ||g.anchors(o.schema,&o.payload)?.iter().any(|p|dist(a,o.transform.apply(*p))<=tolerance)
            }else{frame.contains(a)}
        }else{frame.contains(a)};
        if body_hit{
            if moving{
                let raw=delta(a,b);
                if let Some((shift,hit))=if snap_anchors{anchor_translation(ctx,o,raw,anchor_pixels/ctx.view.scale)?}else{None}{
                    feedback.snap=Some(hit);edit.transform=o.transform.then(Transform::translation(shift));
                }else{
                    let aligned=ctx.translation_alignment(&BTreeSet::from([id]),raw)?;
                    feedback.guides=aligned.guides;edit.transform=o.transform.then(Transform::translation(aligned.delta));
                }
            }
            return Ok(Some((edit,feedback)));
        }
    }
    Ok(None)
}
/// Route edits of reference handles to independent point identities.
/// Other bindings (curve coordinates, derived or locked points) retain
/// their existing constraint semantics. Preview and commit use the same
/// path, with the editor transaction owning reconciliation and rollback.
fn apply_geometry_adjustment(c:&Contributions,doc:&mut Document,edit:&Adjustment)->Result<()>{
    let receiver=doc.editable_object(edit.id).ok_or("object not editable")?.clone();
    if receiver.intersection.is_some(){
        if edit.transform!=receiver.transform||edit.payload.as_ref().is_some_and(|p|p!=receiver.payload.as_ref()){
            return Err("intersection position is derived; edit its parents or detach".into());
        }
        return Ok(());
    }
    // A selected point on a named curve has one degree of freedom.
    // Reparameterize its original binding, then let reconciliation update
    // all dependent shapes. Never move or detach its source implicitly.
    if receiver.geometry_bindings.len()==1&&receiver.attachment.is_none()&&receiver.path_source.is_none(){
        if let Some(provider)=c.objects.get(&receiver.type_id){
            if let Some(key)=provider.0.geometry().and_then(|g|g.independent_point_handle()){
                if let Some(binding)=receiver.geometry_bindings.get(key){
                    let editing=provider.0.editing().ok_or("point not editable")?;
                    let handles=editing.handles(receiver.schema,edit.payload.as_ref().unwrap_or(&receiver.payload))?;
                    let position=handles.iter().find(|h|h.key==key).ok_or("missing point handle")?.position;
                    let world=edit.transform.apply(position);
                    if let Some(next)=crate::geometry::project_binding_coordinate(c,doc,binding,world)?{
                        if &next!=binding{doc.bind_geometry(receiver.id,key,next)?;}
                        return Ok(());
                    }
                }
            }
        }
    }
    if let Some(source_id)=receiver.path_source{
        let source=doc.object(source_id).ok_or("missing appearance source")?;
        let p=c.objects.get(&receiver.type_id).ok_or("missing appearance provider")?;
        let edited=edit.payload.as_ref().unwrap_or(&receiver.payload);
        if let Some(payload)=p.0.edit_source_geometry(receiver.schema,edited,&source.type_id,source.schema,&source.payload)?{
            let transform=edit.transform;
            let source_edit=Adjustment{id:source_id,transform,payload:Some(payload)};
            return apply_geometry_adjustment(c,doc,&source_edit);
        }
    }
    let mut moves=BTreeMap::<u64,Point>::new();
    if !receiver.geometry_bindings.is_empty(){
        let provider=c.objects.get(&receiver.type_id).ok_or("missing receiver provider")?;
        if provider.0.reference_paths(receiver.schema,&receiver.payload)?.is_some(){
            if let Some(editing)=provider.0.editing(){
                let before=editing.handles(receiver.schema,&receiver.payload)?;
                let after=if let Some(payload)=&edit.payload{editing.handles(receiver.schema,payload)?}else{before.clone()};
                for (handle,binding) in &receiver.geometry_bindings{
                    let Some(point)=independent_binding_target(c,doc,binding)else{continue;};
                    let Some(old)=before.iter().find(|h|h.key==*handle)else{continue;};
                    let Some(new)=after.iter().find(|h|h.key==*handle)else{continue;};
                    let old=receiver.transform.apply(old.position);
                    let new=edit.transform.apply(new.position);
                    if dist(old,new)<=1e-9{continue;}
                    if let Some(prior)=moves.insert(point,new){
                        if dist(prior,new)>1e-8{return Err("conflicting edits to shared point".into());}
                    }
                }
            }
        }
    }
    for (id,world) in moves{
        let point=doc.object(id).ok_or("missing shared point")?;
        let p=c.objects.get(&point.type_id).ok_or("missing point provider")?;
        let key=p.0.geometry().and_then(|g|g.independent_point_handle()).ok_or("missing point handle")?;
        let inverse=point.transform.inverse().ok_or("invalid point transform")?;
        let payload=p.0.editing().ok_or("point not editable")?.edit(point.schema,&point.payload,key,inverse.apply(world))?;
        p.0.validate(point.schema,&payload)?;
        doc.set_payload(id,payload)?;
    }
    if let Some(payload)=&edit.payload{doc.set_payload(edit.id,payload.clone())?;}
    doc.set_transform(edit.id,edit.transform)
}
pub fn apply_adjustment(ctx:&mut ToolContext<'_>,edit:&Adjustment)->Result<()>{
    apply_geometry_adjustment(ctx.contributions,ctx.document,edit)?;
    ctx.selection.clear();ctx.selection.insert(edit.id);Ok(())
}
// Reference selection uses its semantic shape, including view-clipped
// infinite curves. No shape-specific bounding-box or hit-test policy.
fn highlight_reference(ctx:&ToolRead<'_>,o:&Object,color:Color,width:f64,out:&mut Vec<Primitive>)->Result<bool>{
    if o.geometry_unavailable{return Ok(false);}
    let Some(provider)=provider(ctx,o)else{return Ok(false);};
    let Some(mut paths)=reference_world_paths(provider,o.schema,&o.payload,o.transform,ctx.view,ctx.screen_extent,1.)?else{return Ok(false);};
    for path in &mut paths{
        if let Primitive::Path{stroke:Some(stroke),..}=path{
            stroke.color=color;stroke.width=width/ctx.view.scale;
        }
    }
    out.extend(paths);Ok(true)
}
/// Draw provisional selection membership using the same semantic shape
/// as the committed single-object adjustment overlay. Artwork keeps its
/// selected frame; construction references use their actual visible path.
pub fn draw_selection_outline(ctx:&ToolRead<'_>,o:&Object,out:&mut Vec<Primitive>)->Result<()>{
    if !highlight_reference(ctx,o,Color(70,140,230),3.,out)?{
        if let Some(frame)=object_frame(ctx,o)?{frame.draw_outline(ctx.view,out);}
    }
    Ok(())
}
fn draw_adjustment(ctx:&ToolRead<'_>,o:&Object,frame:SelectionFrame,out:&mut Vec<Primitive>)->Result<()>{
    let blue=Color(70,140,230);
    let constrained=Color(205,128,34);
    if let Some(relation)=&o.intersection{
        // A crossing itself has no free degree of motion. Show its two
        // parent features, not an apparently draggable free point.
        for source in &relation.curves{
            crate::geometry::draw_constraint_locus(ctx,source.object_id,&source.feature,constrained,out)?;
        }
        if let Some(g)=provider(ctx,o).and_then(|p|p.geometry()){
            for p in g.anchors(o.schema,&o.payload)?{
                let p=o.transform.apply(p);
                SnapHit{point:p,distance:0.,kind:SnapKind::Intersection}.draw(ctx.view,out);
                let at=Point::new(p.x,p.y-17./ctx.view.scale);
                out.push(Primitive::OverlayLabel{position:at,text:"Derived crossing: move parents".into(),size:11./ctx.view.scale,color:constrained});
            }
        }
        return Ok(());
    }
    // A standalone point bound to a curve can change its native coordinate,
    // but remains attached to that exact feature and parameter domain.
    if let Some(g)=provider(ctx,o).and_then(|p|p.geometry()){
        if let Some(key)=g.independent_point_handle(){
            if let Some(binding)=o.geometry_bindings.get(key).filter(|b|!b.feature.coordinate.is_null()){
                if let Some(local)=g.anchors(o.schema,&o.payload)?.first(){
                    let at=o.transform.apply(*local);
                    if crate::geometry::project_binding_coordinate(ctx.contributions,ctx.document,binding,at)?.is_some(){
                        crate::geometry::draw_constraint_locus(ctx,binding.object_id,&binding.feature.feature,constrained,out)?;
                        SnapHit{point:at,distance:0.,kind:SnapKind::Curve}.draw(ctx.view,out);
                        out.push(Primitive::OverlayLabel{position:Point::new(at.x,at.y-17./ctx.view.scale),text:"Move along guide".into(),size:11./ctx.view.scale,color:constrained});
                        return Ok(());
                    }
                }
            }
        }
    }
    if !highlight_reference(ctx,o,blue,3.,out)?{
        frame.draw(ctx.view,out);
        draw_selection_pivot(rotation_pivot_for(ctx,frame,Some(o)),ctx.view,out);
    }else{
        // Keep the existing rotation affordance until dedicated rotation
        // tool routing is introduced, but omit the rectangle.
        let rotate=frame.rotation_handle(ctx.view);
        out.push(dot(rotate,ctx.view,Color(223,153,68)));
        draw_selection_pivot(rotation_pivot_for(ctx,frame,Some(o)),ctx.view,out);
    }
    if let Some(edit)=provider(ctx,o).and_then(|p|p.editing()){
        for (a,b) in edit.method_guides(o.schema,&o.payload,o.construction.as_ref())?{
            let a=o.transform.apply(a);let b=o.transform.apply(b);let len=dist(a,b);
            let dash=5./ctx.view.scale;
            let count=(len/dash).ceil().min(2048.) as usize;
            if len>0.&&count>0{
                let mut commands=vec![];
                for i in (0..count).step_by(2){
                    let at=|t:f64|Point::new(a.x+(b.x-a.x)*t,a.y+(b.y-a.y)*t);
                    commands.push(PathCommand::Move(at(i as f64/count as f64)));
                    commands.push(PathCommand::Line(at((i+1).min(count) as f64/count as f64)));
                }
                out.push(stroke(blue,1./ctx.view.scale,commands));
            }
        }
    }
    for h in handle_positions(ctx,o)?{crate::layout::draw_control_at(&h,o.transform.apply(h.position),ctx.view,out);}
    Ok(())
}
pub fn adjustment_overlay(ctx:&ToolRead<'_>,id:u64,out:&mut Vec<Primitive>)->Result<()>{
    if let Some(o)=editable(ctx,id){if let Some(frame)=object_frame(ctx,o)?{draw_adjustment(ctx,o,frame,out)?;}}
    Ok(())
}
pub fn preview_adjustment(ctx:&ToolRead<'_>,edit:&Adjustment)->Result<GesturePreview>{
    preview_adjustment_with_references(ctx,edit,false)
}
fn preview_adjustment_with_references(ctx:&ToolRead<'_>,edit:&Adjustment,show_references:bool)->Result<GesturePreview>{
    let mut p=GesturePreview::new(ctx.view);p.replace_overlay=true;
    if geometry_edit_relevant(ctx.document,&BTreeSet::from([edit.id])){
        let mut next=ctx.document.clone();
        apply_geometry_adjustment(ctx.contributions,&mut next,edit)?;
        reconcile_layout(ctx.contributions,ctx.document,&mut next,None,ctx.active_layer)?;
        reconcile_geometry_bindings(ctx.contributions,ctx.document,&mut next)?;
        preview_geometry_delta(ctx.contributions,ctx.document,&next,&mut p,true,ctx.screen_extent)?;
        let read=ToolRead{profile:ctx.profile,spatial:None,input_precision:ctx.input_precision,screen_extent:ctx.screen_extent,document:&next,contributions:ctx.contributions,view:ctx.view,selection:ctx.selection,active_layer:ctx.active_layer,settings:ctx.settings,focus:ctx.focus,control_state:ctx.control_state,selection_pivot:ctx.selection_pivot,clipboard:ctx.clipboard};
        if show_references{
            // The delta already includes the proposed paths of hidden
            // (replaced) objects; use the reconciled document for the rest.
            let mut retained=vec![];
            read.reference_overlay_except(&mut retained,&p.hidden_objects)?;
            retained.append(&mut p.paths);p.paths=retained;
        }
        if let Some(o)=next.object(edit.id){if let Some(frame)=object_frame(&read,o)?{draw_adjustment(&read,o,frame,&mut p.paths)?;}}
        return Ok(p);
    }
    let mut o=editable(ctx,edit.id).ok_or("object not editable")?.clone();
    o.transform=edit.transform;
    if let Some(payload)=&edit.payload{
        o.payload=std::sync::Arc::new(payload.clone());
        let provider=provider(ctx,&o).ok_or("missing provider")?;
        let mut paths=vec![];render_object(provider,&o,&mut paths)?;
        p.hidden_objects.insert(o.id);
        p.groups.push((o.transform,paths));
    }else{p.object_transforms.insert(o.id,o.transform);}
    if show_references{
        ctx.reference_overlay_except(&mut p.paths,&BTreeSet::from([edit.id]))?;
    }
    // Bounds of edited payload must be computed from the same proposed object.
    if let Some(provider)=provider(ctx,&o){
        if let Some(paths)=reference_world_paths(provider,o.schema,&o.payload,o.transform,ctx.view,ctx.screen_extent,1.)?{p.reference_overrides.insert(o.id);p.paths.extend(paths);}
    }
    if let Some(frame)=object_frame(ctx,&o)?{draw_adjustment(ctx,&o,frame,&mut p.paths)?;}
    Ok(p)
}
