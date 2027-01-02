//! Screen-space input, document-space geometry and transactional editor state.
use super::*;
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Viewport {
    pub offset: Point,
    pub scale: f64,
    /// Clockwise rotation in radians in the Y-down canvas coordinate system.
    #[serde(default,skip_serializing_if="zero_rotation")]
    pub rotation:f64,
}
fn zero_rotation(value:&f64)->bool{*value==0.}
fn wrap_rotation(angle:f64)->f64{
    let pi=std::f64::consts::PI;
    if (-pi..pi).contains(&angle){angle}else{(angle+pi).rem_euclid(std::f64::consts::TAU)-pi}
}
impl Default for Viewport {
    fn default() -> Self { Self { offset: Point::new(0.,0.), scale: 1., rotation:0. } }
}
impl Viewport {
    pub fn to_document(self, p: Point) -> Point {
        let x=(p.x-self.offset.x)/self.scale;
        let y=(p.y-self.offset.y)/self.scale;
        if self.rotation==0.{return Point::new(x,y);}
        let (sin,cos)=self.rotation.sin_cos();
        Point::new(cos*x+sin*y,-sin*x+cos*y)
    }
    /// Forward projection paired with to_document; presentation uses
    /// logical screen units, independent of the renderer's device scale.
    pub fn to_screen(self,p:Point)->Point{
        if self.rotation==0.{return Point::new(p.x*self.scale+self.offset.x,p.y*self.scale+self.offset.y);}
        let (sin,cos)=self.rotation.sin_cos();
        Point::new((cos*p.x-sin*p.y)*self.scale+self.offset.x,
                   (sin*p.x+cos*p.y)*self.scale+self.offset.y)
    }
    /// Conservative document-space AABB of the entire visible rectangle.
    /// Two opposing corners are insufficient for a rotated viewport.
    pub fn document_bounds(self,extent:[f64;2])->[f64;4]{
        let corners=[Point::new(0.,0.),Point::new(extent[0],0.),
                     Point::new(0.,extent[1]),Point::new(extent[0],extent[1])];
        let mut bounds=[f64::INFINITY,f64::INFINITY,f64::NEG_INFINITY,f64::NEG_INFINITY];
        for corner in corners{
            let p=self.to_document(corner);
            bounds[0]=bounds[0].min(p.x);bounds[1]=bounds[1].min(p.y);
            bounds[2]=bounds[2].max(p.x);bounds[3]=bounds[3].max(p.y);
        }
        bounds
    }
    /// Convert a complete pointer observation, retaining material dynamics.
    /// Azimuth follows the inverse camera rotation; pressure and inclination
    /// do not depend on camera orientation.
    pub fn document_sample(self,mut sample:PointerSample)->PointerSample{
        sample.position=self.to_document(sample.position);
        if self.rotation!=0.{
            if let Some(tilt)=sample.tilt.as_mut(){
                tilt.azimuth=tilt.azimuth.map(|angle|wrap_rotation(angle-self.rotation));
            }
        }
        sample
    }
    /// Keep the document coordinate at the old screen anchor under the new
    /// screen anchor. Used for pan, pinch, wheel and explicit zoom tools.
    pub fn reanchor(self,from:Point,to:Point,factor:f64)->Result<Self>{
        self.reanchor_rotated(from,to,factor,0.)
    }
    /// One similarity transform for combined pan, zoom and rotation.
    pub fn reanchor_rotated(self,from:Point,to:Point,factor:f64,delta:f64)->Result<Self>{
        self.validate()?;
        if !factor.is_finite()||factor<=0.||!delta.is_finite()||
            ![from.x,from.y,to.x,to.y].iter().all(|v|v.is_finite()){return Err("invalid navigation gesture".into());}
        let scale=(self.scale*factor).clamp(0.01,100.);
        let rotation=if delta==0.{self.rotation}else{wrap_rotation(self.rotation+wrap_rotation(delta))};
        // Preserve exact offset arithmetic for pure translation and
        // clamped zoom, even when the camera is already rotated.
        if scale==self.scale&&rotation==self.rotation{
            let next=Self{offset:Point::new(self.offset.x+(to.x-from.x),self.offset.y+(to.y-from.y)),..self};
            next.validate()?;return Ok(next);
        }
        let anchor=self.to_document(from);
        let mut next=Self{scale,rotation,offset:Point::new(0.,0.)};
        let projected=next.to_screen(anchor);
        next.offset=Point::new(to.x-projected.x,to.y-projected.y);
        next.validate()?;Ok(next)
    }
    pub fn validate(self) -> Result<()> {
        if self.offset.x.is_finite() && self.offset.y.is_finite() && (0.01..=100.).contains(&self.scale)
            && (-std::f64::consts::PI..std::f64::consts::PI).contains(&self.rotation) { Ok(()) } else { Err("invalid viewport".into()) }
    }
}
#[cfg(test)]
mod viewport_rotation_tests{
    use super::*;
    fn near(a:Point,b:Point){assert!((a.x-b.x).hypot(a.y-b.y)<1e-8,"{a:?} != {b:?}");}
    #[test]
    fn inverse_and_anchored_rotation(){
        for rotation in [-2.7,-std::f64::consts::FRAC_PI_2,0.,std::f64::consts::FRAC_PI_2,2.7]{
            let v=Viewport{offset:Point::new(12.,-37.),scale:2.4,rotation};
            let world=Point::new(22.,-18.);
            near(v.to_document(v.to_screen(world)),world);
            let from=Point::new(123.,87.);let to=Point::new(-8.,27.);
            let next=v.reanchor_rotated(from,to,1.8,1.7).unwrap();
            near(next.to_screen(v.to_document(from)),to);
            let pan=next.reanchor(from,to,1.).unwrap();
            assert_eq!(pan.rotation,next.rotation);
            assert_eq!(pan.offset,Point::new(next.offset.x+(to.x-from.x),next.offset.y+(to.y-from.y)));
            assert_eq!(next.reanchor(from,from,1.).unwrap(),next);
            let limit=next.reanchor_rotated(from,to,1e9,-2.5).unwrap();
            assert_eq!(limit.scale,100.);
            near(limit.to_screen(next.to_document(from)),to);
            assert_eq!(limit.reanchor(to,to,2.).unwrap(),limit);
        }
    }
    #[test]
    fn all_screen_corners_are_covered_and_azimuth_is_unrotated(){
        let v=Viewport{rotation:std::f64::consts::FRAC_PI_2,..Viewport::default()};
        let bounds=v.document_bounds([100.,60.]);
        for (i,want) in [0.,-100.,60.,0.].into_iter().enumerate(){assert!((bounds[i]-want).abs()<1e-8);}
        let sample=PointerSample{position:Point::new(10.,20.),pressure:0.4,
            tilt:Some(PenTilt{inclination:0.6,azimuth:Some(0.)}),time_ms:Some(12.),input_speed:Some(17.)};
        let projected=v.document_sample(sample);
        near(projected.position,Point::new(20.,-10.));
        assert_eq!(projected.tilt.unwrap().azimuth,Some(-std::f64::consts::FRAC_PI_2));
        assert_eq!(projected.tilt.unwrap().inclination,0.6);
        assert_eq!(projected.pressure,sample.pressure);
        assert_eq!(projected.time_ms,sample.time_ms);
        assert_eq!(projected.input_speed,sample.input_speed);
        let unknown=PointerSample{tilt:Some(PenTilt{inclination:0.6,azimuth:None}),..sample};
        assert_eq!(v.document_sample(unknown).tilt,unknown.tilt);
        assert!(Viewport{rotation:f64::NAN,..v}.validate().is_err());
    }
    #[test]
    fn unrotated_preference_keeps_its_wire_shape(){
        let value=serde_json::json!({"offset":{"x":12.,"y":4.},"scale":2.});
        let v:Viewport=serde_json::from_value(value.clone()).unwrap();
        assert_eq!(v.rotation,0.);
        assert_eq!(serde_json::to_value(v).unwrap(),value);
    }
}
/// Device-independent inclination in radians from the surface normal.
/// Azimuth is clockwise from the negative Y axis, in canvas coordinates.
/// Unknown azimuth is not equivalent to a pen pointing up.
#[derive(Clone,Copy,Debug,PartialEq,Serialize,Deserialize)]
pub struct PenTilt{
    pub inclination:f64,
    #[serde(default,skip_serializing_if="Option::is_none")]
    pub azimuth:Option<f64>,
}
impl PenTilt{
    pub fn validate(self)->Result<()>{
        if !(0. ..=std::f64::consts::FRAC_PI_2).contains(&self.inclination)
            ||self.azimuth.is_some_and(|v|!v.is_finite()||v.abs()>std::f64::consts::PI+1e-6){
            return Err("invalid pen tilt".into());
        }
        Ok(())
    }
    /// Interpolate angles by the shortest arc, including the -pi/pi seam.
    pub fn interpolate(self,other:Self,t:f64)->Self{
        let azimuth=match (self.azimuth,other.azimuth){
            (Some(a),Some(b))=>{
                let pi=std::f64::consts::PI;let tau=std::f64::consts::TAU;
                let delta=(b-a+pi).rem_euclid(tau)-pi;
                Some((a+t*delta+pi).rem_euclid(tau)-pi)
            }
            _=>None,
        };
        Self{inclination:self.inclination+(other.inclination-self.inclination)*t,azimuth}
    }
}
/// Neutral pointer sample. Position is in the caller's coordinate frame;
/// viewport conversion maps it to document space. Pressure is normalized
/// [0,1]; devices without pressure use a platform-selected fallback.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PointerSample {
    pub position: Point,
    pub pressure: f64,
    #[serde(default,skip_serializing_if="Option::is_none")]
    pub tilt:Option<PenTilt>,
    /// Elapsed gesture time in milliseconds, when the host provides it.
    #[serde(default,skip_serializing_if="Option::is_none")]
    pub time_ms:Option<f64>,
    /// Unprojected document-space speed, in units per second.
    #[serde(default,skip_serializing_if="Option::is_none")]
    pub input_speed:Option<f64>,
}
impl PointerSample{
    pub fn new(position:Point,pressure:f64)->Self{Self{position,pressure,tilt:None,time_ms:None,input_speed:None}}
    pub fn validate(self)->Result<()>{
        if !self.position.x.is_finite()||!self.position.y.is_finite()||!(0. ..=1.).contains(&self.pressure){return Err("invalid pointer sample".into());}
        if let Some(tilt)=self.tilt{tilt.validate()?;}
        if [self.time_ms,self.input_speed].into_iter().flatten().any(|v|!v.is_finite()||v<0.){return Err("invalid pointer dynamics".into());}
        Ok(())
    }
    pub fn interpolate(self,other:Self,t:f64)->Self{
        if t<=0.{return self;}if t>=1.{return other;}
        Self{
            position:Point::new(self.position.x+(other.position.x-self.position.x)*t,self.position.y+(other.position.y-self.position.y)*t),
            pressure:self.pressure+(other.pressure-self.pressure)*t,
            tilt:match(self.tilt,other.tilt){(Some(a),Some(b))=>Some(a.interpolate(b,t)),_=>None},
            time_ms:match(self.time_ms,other.time_ms){(Some(a),Some(b))=>Some(a+(b-a)*t),_=>None},
            input_speed:match(self.input_speed,other.input_speed){(Some(a),Some(b))=>Some(a+(b-a)*t),_=>None},
        }
    }
}
pub struct ContactPreviewGroup{
    /// Replacements retain the original object's place in the scene.
    pub source:Option<u64>,
    pub transform:Transform,
    pub contacts:Vec<canvas_render::textured::Contact>,
}
pub struct GesturePreview { pub state:Option<PreviewState>, pub view: Viewport, pub paths: Vec<Primitive>, pub hidden_objects: BTreeSet<u64>, pub object_transforms:BTreeMap<u64,Transform>, pub replace_overlay:bool, pub groups:Vec<(Transform,Vec<Primitive>)>, pub contact_groups:Vec<ContactPreviewGroup>, pub replacement_sources:BTreeMap<usize,u64>, pub uniform_groups:BTreeSet<usize>, pub reference_overrides:BTreeSet<u64> }
impl GesturePreview {
    pub fn new(view: Viewport) -> Self { Self { state:None,view, paths: vec![], hidden_objects:BTreeSet::new(),object_transforms:BTreeMap::new(),replace_overlay:false,groups:vec![],contact_groups:vec![],replacement_sources:BTreeMap::new(),uniform_groups:BTreeSet::new(),reference_overrides:BTreeSet::new() } }
}

/// Every tool has one contribution and may optionally support pointer gestures.
/// The context provides mechanisms; tools decide how to change the document or view.
#[derive(Clone,Copy,Serialize)]
pub struct ToolGroup{pub id:&'static str,pub label:&'static str}
/// Read-only parameter validation can return replacement tool settings
/// without opening a general document transaction. Scene refresh is
/// conservative unless the contributing adapter knows its overlay contract.
pub struct ParameterSettingsEdit{pub settings:Value,pub refresh_scene:bool}
/// Open capability IDs, not presenter/plugin identities. A replacement
/// presenter can consume the same contributions without changes to tools.
pub const WHEEL_SURFACE: &str = "canvas.surface.wheel";
pub const SIDEBAR_SURFACE: &str = "canvas.surface.sidebar";

pub trait Tool: Send + Sync {
    fn id(&self) -> &'static str;
    fn label(&self) -> &'static str;
    /// A headless tool or a tool in discovery need not opt in to a surface.
    fn surfaces(&self) -> &'static [&'static str] { &[] }
    /// Optional 24×24 outline icon, using absolute M/L/Q/C/Z path commands.
    /// Presentation data supplied by the contribution, not an ID-to-icon table.
    fn icon(&self)->Option<&'static str>{None}
    /// Optional filled path in the icon's 24×24 space, painted with the
    /// tool's primary selected color rather than the neutral outline.
    fn icon_color_sample(&self)->Option<&'static str>{None}
    /// A color parameter that may take the application writing default.
    fn palette_foreground(&self)->Option<&'static str>{None}
    /// Optional presentation-only grouping; IDs are open, namespaced values.
    fn group(&self)->Option<ToolGroup>{None}
    fn apply(&self, ctx: &mut ToolContext<'_>, input: Value) -> Result<()>;
    /// Explicit opt-in for imported diagnostic action commands. Must only
    /// authorize self-contained document/editor mutations, never file or
    /// network access. The ordinary apply path still validates the action.
    fn diagnostic_action(&self,_input:&Value)->bool{false}
    fn gesture(&self) -> Option<&dyn GestureTool> { None }
    /// Declared interaction coverage; bundled CI requires a fixture for each cell.
    /// Override with the actual supported gestures/methods for complex tools.
    fn scenario_methods(&self)->Result<Vec<ScenarioMethod>>{
        Ok(vec![if self.gesture().is_some(){ScenarioMethod::pointer("gesture")}else{ScenarioMethod::action("action")}])
    }
    fn scenarios(&self)->Result<Vec<ToolScenario>>{Ok(vec![])}
    /// Editing tools opt into object-contributed controls; drawing tools do
    /// not accidentally resize a selected object's boundary while inking.
    fn object_controls(&self)->bool{false}
    /// A tool may accept finger gestures in a specific region even when
    /// finger drawing is disabled. Everything else remains navigation.
    fn touch_target(&self,_ctx:&ToolRead<'_>,_at:Point)->Result<bool>{Ok(false)}
    /// Freehand ink is opt-in for fingers. Other gesture tools are intentional
    /// interactions and remain usable on touch-only devices.
    fn requires_finger_ink(&self)->bool{false}
    /// The number of leading preview primitives opting into uniform coverage.
    fn uniform_preview_coverage(&self,_ctx:&ToolRead<'_>)->usize{0}
    fn selection_editor(&self)->bool{false}
    /// An explicit authoring tool may set the context that Auto selection
    /// follows. Navigation and transient operations normally leave it alone.
    fn authoring_context(&self)->Option<AuthoringContext>{None}
    fn selection_scope(&self,_ctx:&ToolRead<'_>)->Option<SelectionScope>{None}
    /// Optional flat parameter overrides for one gesture invocation.
    /// These keys are read-only invocation inputs, not persistent edits.
    /// Plugins opt in and validate the merged values.
    fn validate_gesture_settings(&self,_ctx:&ToolRead<'_>,_patch:&Value)->Result<()>{
        Err("tool does not support temporary gesture settings".into())
    }
    /// Opt in only when the corresponding selected frame is visible.
    fn selection_pivot_frame(&self,ctx:&ToolRead<'_>)->Result<Option<SelectionFrame>>{
        if self.selection_editor(){group_frame(ctx)}else{Ok(None)}
    }
    /// Editing tools may keep construction references visible without making them document paint.
    fn selection_reference_overlay(&self)->bool{false}
    fn edit_selection_after_action(&self)->bool{false}
    /// An editor requested by a completed gesture. The host can present
    /// a native text field on the canvas without knowing the tool kind.
    fn interaction_prompt(&self,_:&ToolRead<'_>)->Result<Option<InlineTextPrompt>>{Ok(None)}
    fn row_panel(&self,_:&ToolRead<'_>)->Result<Option<RowPanel>>{Ok(None)}
    fn context_menu(&self,_:&ToolRead<'_>,_at:Point)->Result<Option<ToolMenu>>{Ok(None)}
    /// Opt in a specific target to press-and-hold settings. The command
    /// selects the target before the host presents this tool's own panel.
    fn hold_settings(&self,_:&ToolRead<'_>,_at:Point)->Result<Option<Value>>{Ok(None)}
    /// Actions for the explicit selection, without hit-testing a pointer.
    fn selection_context_menu(&self,_:&ToolRead<'_>,_at:Point)->Result<Option<ToolMenu>>{Ok(None)}
    /// Opt in to context lookup outside this tool's active gesture.
    fn global_context_menu(&self)->bool{false}
    /// Whether a gesture may also start outside the sheet, as moving the view does.
    fn beyond_page(&self)->bool{false}
    /// MIME capabilities for host-mediated file import. The host chooses
    /// the appropriate picker and staging adapter from the media type,
    /// then applies that adapter's manifest to the selected provider.
    /// This does not grant filesystem access to a gesture or replay.
    fn file_input(&self) -> Option<&'static [&'static str]> { None }
    fn menu(&self,_ctx:&ToolRead<'_>)->Result<Option<ToolMenu>> {Ok(None)}
    fn parameter_panel(&self,_:&ToolRead<'_>)->Result<Option<ParameterPanel>>{Ok(None)}
    /// Optional pure-settings edit. No mutation of document, selection,
    /// viewport or control state is possible through this read-only context.
    /// Returning None retains the ordinary transactional action path.
    fn parameter_settings_edit(&self,_:&ToolRead<'_>,_:&Value)->Result<Option<ParameterSettingsEdit>>{Ok(None)}
    /// Optional per-tool override of the core-generated radial quick menu.
    fn radial_layout(&self,_:&ToolRead<'_>)->RadialLayout{RadialLayout::Automatic}
    /// Optional read-only preview; neither document nor tool settings are mutated.
    fn parameter_sweep(&self,_:&ToolRead<'_>,_key:&str,_values:&Value,_viewport:SweepViewport)->Result<Option<ParameterSweep>>{Ok(None)}
    fn has_menu(&self)->bool {false}
    fn overlay(&self, _ctx: &ToolRead<'_>, _out: &mut Vec<Primitive>) -> Result<()> { Ok(()) }
    /// Read-only pointer feedback in document coordinates, including hover tilt.
    fn pointer_hover(&self,_ctx:&ToolRead<'_>,_sample:PointerSample,_out:&mut Vec<Primitive>)->Result<()>{Ok(())}
    fn interaction_status(&self,_ctx:&ToolRead<'_>)->Result<Option<InteractionStatus>>{Ok(None)}
}
/// Optional transient guidance; actions are opaque tool commands.
#[derive(Serialize)]
pub struct InteractionStatus{
    pub hint:String,pub pending:bool,pub cancel:Option<Value>,pub back:Option<Value>,pub confirm:Option<Value>,
    /// An adjustment is actionable and can be finished without moving focus.
    #[serde(skip_serializing_if="Option::is_none")]
    pub accept_adjustment:Option<Value>,
    /// Optional secondary action for the current tool and selection.
    #[serde(skip_serializing_if="Option::is_none")]
    pub secondary:Option<MenuChoice>,
}
/// The host supplies history only within a single uninterrupted gesture.
#[derive(Clone)]
pub struct PreviewState(std::sync::Arc<dyn std::any::Any+Send+Sync>);
impl PreviewState{
    pub fn new<T:Send+Sync+'static>(value:T)->Self{Self(std::sync::Arc::new(value))}
    pub fn get<T:'static>(&self)->Option<&T>{self.0.downcast_ref()}
}
impl std::fmt::Debug for PreviewState{fn fmt(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result{f.write_str("PreviewState(..)")}}
#[derive(Clone,Debug,Default)]
pub struct PreviewHistory{pub sample_count:usize,pub hidden_objects:BTreeSet<u64>,pub state:Option<PreviewState>}
impl GesturePreview{
    pub fn history(&self,sample_count:usize)->PreviewHistory{PreviewHistory{sample_count,hidden_objects:self.hidden_objects.clone(),state:self.state.clone()}}
}
pub trait GestureTool: Send + Sync {
    fn contact_preview(&self,_ctx:&ToolRead<'_>,_samples:&[PointerSample],_previous:Option<&PreviewHistory>)->Result<Option<GesturePreview>>{Ok(None)}
    fn preview_samples(&self,ctx:&ToolRead<'_>,samples:&[PointerSample],_previous:Option<&PreviewHistory>)->Result<GesturePreview>{
        match self.input(samples,ctx)?{Some(input)=>self.preview(ctx,&input),None=>Ok(GesturePreview::new(ctx.view))}
    }
    /// None is a completed no-op gesture. Every JSON value, including null,
    /// remains available as an ordinary plugin-owned command or payload.
    fn input(&self, samples: &[PointerSample], ctx: &ToolRead<'_>) -> Result<Option<Value>>;
    fn commit_input(&self,samples:&[PointerSample],ctx:&ToolRead<'_>,_previous:Option<&PreviewHistory>)->Result<Option<Value>>{
        self.input(samples,ctx)
    }
    fn preview(&self, ctx: &ToolRead<'_>, _input: &Value) -> Result<GesturePreview> { Ok(GesturePreview::new(ctx.view)) }
}
/// Declarative command choices. The host renders the menu; the plugin owns
/// labels, input values and resulting behavior.
#[derive(Serialize)]
pub struct ToolMenu {pub title:String,pub choices:Vec<MenuChoice>}
#[derive(Serialize)]
pub struct RoutedMenu{pub sections:Vec<ContextSection>}
#[derive(Serialize)]
pub struct ContextSection{
    pub tool:String,pub menu:ToolMenu,
    #[serde(skip_serializing_if="Option::is_none")]
    pub open_settings:Option<Value>,
}
#[derive(Serialize)]
pub struct MenuChoice {pub label:String,pub input:Value}
/// Generic row-based action panel; no semantic layer IDs or operations in host.
#[derive(Serialize)]
pub struct RowPanel{pub title:String,pub actions:Vec<RowAction>,pub rows:Vec<ActionRow>,pub reorder:Option<RowReorder>}
/// Opaque command template with source/target row keys. A host never needs
/// to know what a row represents or how its ordering is stored.
#[derive(Serialize)]
pub struct RowReorder{pub input:Value,pub source_key:String,pub target_key:String}
#[derive(Serialize)]
pub struct ActionRow{pub key:Value,pub label:String,pub selected:bool,pub primary:Option<Value>,pub actions:Vec<RowAction>}
#[derive(Serialize)]
pub struct RowAction{
    pub label:String,pub icon:String,pub input:Value,pub enabled:bool,
    pub selected:bool,pub text:Option<TextPrompt>,pub confirm:Option<String>,
}
/// A temporary native editor in the local coordinates of a canvas object.
#[derive(Serialize)]
pub struct InlineTextPrompt {
    pub transform: Transform,
    pub width: f64,
    pub size: f64,
    pub color: [u8; 3],
    pub font_family: &'static str,
    pub object: Option<String>,
    pub initial: String,
    pub caret: Option<Point>,
    pub input: Value,
}
#[derive(Serialize)]
pub struct TextPrompt{
    pub key:String,
    pub initial:String,
    #[serde(skip_serializing_if="std::ops::Not::not")]
    pub multiline:bool,
    #[serde(skip_serializing_if="std::ops::Not::not")]
    pub read_only:bool,
}
impl TextPrompt{
    pub fn line(key:impl Into<String>,initial:impl Into<String>)->Self{
        Self{key:key.into(),initial:initial.into(),multiline:false,read_only:false}
    }
}

/// Interaction intent is runtime presentation state, not document geometry.
/// New profiles can reuse the same tools and capture mechanisms.
#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
pub enum InteractionProfile {
    #[default]
    Normal,
    Construction,
}
impl InteractionProfile {
    pub fn is_construction(self)->bool{self==Self::Construction}
    pub fn snap_distance(self)->f64{if self.is_construction(){8.}else{5.}}
    pub fn angle_step(self)->f64{if self.is_construction(){5.}else{0.}}
    pub fn alignment_angle(self)->f64{if self.is_construction(){5.}else{2.}}
}

/// The most recently activated content-creating tool. This is separate
/// from the document's layer stack and capture profile.
#[derive(Clone,Copy,Debug,Default,PartialEq,Eq,Serialize,Deserialize)]
#[serde(rename_all="snake_case")]
pub enum AuthoringContext{#[default] Artwork,Construction}
impl AuthoringContext{
    pub(crate) fn is_artwork(&self)->bool{*self==Self::Artwork}
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum SelectionScope{Artwork,Construction,Both}
impl SelectionScope{
    pub fn from_setting(value:&Value,context:AuthoringContext)->Self{
        match value.as_str(){
            Some("artwork")=>Self::Artwork,
            Some("construction")=>Self::Construction,
            Some("both")=>Self::Both,
            _=>match context{AuthoringContext::Artwork=>Self::Artwork,AuthoringContext::Construction=>Self::Construction},
        }
    }
    pub fn accepts(self,ctx:&ToolRead<'_>,id:u64)->bool{
        match self{Self::Artwork=>!ctx.is_reference_only(id),Self::Construction=>ctx.is_reference_only(id),Self::Both=>true}
    }
}
pub struct ToolContext<'a> {
    pub(crate) fallback_paper:Color,
    pub(crate) paper_grid:crate::paper::PaperGrid,
    pub profile:InteractionProfile,
    pub authoring_context:AuthoringContext,
    pub quick_draw:bool,
    pub input_precision:f64,
    pub screen_extent:[f64;2],
    pub document: &'a mut Document,
    pub layer: u64,
    pub view: &'a mut Viewport,
    pub selection: &'a mut BTreeSet<u64>,
    pub active_layer:&'a mut u64,
    pub settings:&'a mut Value,
    pub focus:&'a mut Option<Attachment>,
    pub control_state:&'a mut BTreeMap<u64,Value>,
    pub(crate) selection_pivot:Option<&'a SelectionPivot>,
    pub clipboard:&'a mut Option<ClipboardFragment>,
    pub(crate) initial_spatial:Option<&'a spatial::SpatialCaches>,
    pub(crate) gesture_origin:Option<Point>,
    pub(crate) clipboard_owner:Option<&'a std::sync::Arc<()>>,
    pub(crate) contributions: &'a Contributions,
}
impl ToolContext<'_> {
    pub fn read(&self) -> ToolRead<'_> {
        ToolRead { fallback_paper:self.fallback_paper,paper_grid:self.paper_grid,profile:self.profile,authoring_context:self.authoring_context,quick_draw:self.quick_draw,spatial:None,input_precision:self.input_precision,screen_extent:self.screen_extent, document: self.document, view: *self.view, selection: self.selection, contributions: self.contributions, active_layer:*self.active_layer,settings:self.settings,focus:self.focus.as_ref(),control_state:self.control_state,selection_pivot:self.selection_pivot,clipboard:self.clipboard.as_ref(),clipboard_owner:self.clipboard_owner }
    }
}
pub struct ToolRead<'a> {
    pub(crate) fallback_paper:Color,
    pub(crate) paper_grid:crate::paper::PaperGrid,
    pub profile:InteractionProfile,
    pub authoring_context:AuthoringContext,
    pub quick_draw:bool,
    pub(crate) spatial:Option<&'a spatial::SpatialCaches>,
    pub input_precision:f64,
    pub screen_extent:[f64;2],
    pub document: &'a Document,
    pub view: Viewport,
    pub selection: &'a BTreeSet<u64>,
    pub active_layer:u64,
    pub settings:&'a Value,
    pub focus:Option<&'a Attachment>,
    pub control_state:&'a BTreeMap<u64,Value>,
    pub(crate) selection_pivot:Option<&'a SelectionPivot>,
    pub clipboard:Option<&'a ClipboardFragment>,
    pub(crate) clipboard_owner:Option<&'a std::sync::Arc<()>>,
    pub(crate) contributions: &'a Contributions,
}
/// The resolved displacement and the actual visual alignments responsible for it.
/// Guide segments are transient and are never written to the document.
#[derive(Clone,Debug,Serialize,Deserialize)]
pub struct TranslationAlignment{pub delta:Point,pub guides:Vec<(Point,Point)>}
impl TranslationAlignment{
    fn free(delta:Point)->Self{Self{delta,guides:vec![]}}
}
pub fn draw_alignment_guides(guides:&[(Point,Point)],view:Viewport,out:&mut Vec<Primitive>){
    for &(a,b) in guides{
        out.push(Primitive::Path{commands:vec![PathCommand::Move(a),PathCommand::Line(b)],fill:None,stroke:Some(Stroke{color:Color(25,140,90),width:1./view.scale,opacity:0.75})});
    }
}
impl ToolRead<'_> {
    /// The lattice that tools snap to, which a contributed pattern may provide.
    pub fn paper_lattice(&self)->crate::paper::PaperGrid{self.paper_grid}
    /// Contrast-adjusted guide accent, independent of authored brush colors.
    pub fn construction_accent(&self)->Color{
        crate::construction_ink::ConstructionInk::from_document(self.document,self.fallback_paper).blue
    }
    pub fn control_tolerance(&self,pixels:f64)->f64{pixels*self.input_precision/self.view.scale}
    /// Nearby visual edge/center alignment. Resolve each axis independently
    /// without altering dimensions or creating a persistent relationship.
    /// Only semantic visible artwork participates; ink and invisible guides
    /// do not drag otherwise freehand translations onto arbitrary bounds.
    pub fn aligned_translation(&self,ids:&BTreeSet<u64>,raw:Point)->Result<Point>{Ok(self.translation_alignment(ids,raw)?.delta)}
    /// Use the same finite reference extent for a linked definition and its
    /// equivalent appearance. Ordinary artwork retains its paint bounds.
    fn alignment_bounds(&self,o:&Object)->Result<Option<[f64;4]>>{
        let source=crate::geometry::equivalent_source(self.contributions,self.document,o).unwrap_or(o);
        if let Some(provider)=self.contributions.objects.get(&source.type_id){
            if provider.0.reference_only(){
                if let Some(g)=provider.0.geometry(){
                    if g.curves(source.schema,&source.payload)?.iter().any(|c|!c.domain().min.is_finite()||!c.domain().max.is_finite()){
                        return Ok(None);
                    }
                }
                if let Some(mut paths)=provider.0.reference_paths(source.schema,&source.payload)?{
                    // Reference stroke width is display decoration, not part
                    // of the mathematical alignment extent.
                    for path in &mut paths{
                        if let Primitive::Path{stroke,..}=path{*stroke=None;}
                    }
                    return Ok(conservative_bounds(&paths,source.transform));
                }
            }
        }
        self.object_bounds(o)
    }
    pub fn translation_alignment(&self,ids:&BTreeSet<u64>,raw:Point)->Result<TranslationAlignment>{
        if ids.is_empty()||!raw.x.is_finite()||!raw.y.is_finite(){return Ok(TranslationAlignment::free(raw));}
        let distance=self.settings["alignment_distance"].as_f64().or_else(||self.settings["style"]["alignment_distance"].as_f64()).unwrap_or(self.profile.snap_distance());
        if distance<=0.{return Ok(TranslationAlignment::free(raw));}
        let tolerance=distance/self.view.scale;
        let mut bounds:Option<[f64;4]>=None;
        for &id in ids{
            let Some(o)=self.document.object(id)else{return Ok(TranslationAlignment::free(raw));};
            if self.contributions.objects.get(&o.type_id).and_then(|p|p.0.geometry()).is_none(){return Ok(TranslationAlignment::free(raw));}
            let Some(b)=self.alignment_bounds(o)?else{return Ok(TranslationAlignment::free(raw));};
            bounds=Some(match bounds{None=>b,Some(a)=>[a[0].min(b[0]),a[1].min(b[1]),a[2].max(b[2]),a[3].max(b[3])]});
        }
        let Some([l,t,r,b])=bounds else{return Ok(TranslationAlignment::free(raw));};
        let moved=[l+raw.x,t+raw.y,r+raw.x,b+raw.y];
        let pad=64./self.view.scale+tolerance;
        let query=[moved[0]-pad,moved[1]-pad,moved[2]+pad,moved[3]+pad];
        let mut best:[Option<(f64,f64,[f64;4],u64)>;2]=[None,None];
        let features=|a:[f64;4],axis:usize|[a[axis],(a[axis]+a[axis+2])*0.5,a[axis+2]];
        let excluded_ids=self.geometry_snap_exclusions(ids);
        for candidate in self.semantic_candidates(query){
            if !self.unique_snap_candidate(candidate,&excluded_ids){continue;}
            let mut parent=Some(candidate.id);
            let mut excluded=false;
            while let Some(id)=parent{
                if excluded_ids.contains(&id){excluded=true;break;}
                parent=self.document.object(id).and_then(|o|o.attachment.as_ref().map(|a|a.parent));
            }
            if excluded{continue;}
            if self.contributions.objects.get(&candidate.type_id).and_then(|p|p.0.geometry()).is_none(){continue;}
            let Some(target)=self.alignment_bounds(candidate)?else{continue;};
            if target[0]>query[2]||target[2]<query[0]||target[1]>query[3]||target[3]<query[1]{continue;}
            for axis in 0..2{
                for a in features(moved,axis){for b in features(target,axis){
                    let correction=b-a;
                    if correction.abs()<=tolerance&&best[axis].is_none_or(|(v,_,_,id)|correction.abs()<v.abs()||(correction.abs()==v.abs()&&(correction<v||(correction==v&&candidate.id<id)))){best[axis]=Some((correction,b,target,candidate.id));}
                }}
            }
        }
        let dx=best[0].map_or(0.,|x|x.0);let dy=best[1].map_or(0.,|x|x.0);
        let moved=[moved[0]+dx,moved[1]+dy,moved[2]+dx,moved[3]+dy];
        let margin=6./self.view.scale;
        let mut guides=Vec::new();
        for (axis,hit) in best.into_iter().enumerate(){
            if let Some((_,coordinate,target,_))=hit{
                let other=1-axis;
                let low=moved[other].min(target[other])-margin;
                let high=moved[other+2].max(target[other+2])+margin;
                guides.push(if axis==0{(Point::new(coordinate,low),Point::new(coordinate,high))}else{(Point::new(low,coordinate),Point::new(high,coordinate))});
            }
        }
        Ok(TranslationAlignment{delta:Point::new(raw.x+dx,raw.y+dy),guides})
    }
    /// Reference broad phase for differential tests and performance analysis.
    /// Ordinary callers inherit the index automatically.
    pub fn exhaustive(mut self)->Self{self.spatial=None;self}
    /// Visible, unlocked objects in front-to-back paint order. The fallback
    /// operates on rendered primitives, never on a concrete semantic object.
    pub fn erasable(&self,id:u64)->bool{
        self.document.object(id)
            .and_then(|o|self.contributions.objects.get(o.type_id.as_str()))
            .is_some_and(|p|!p.0.reference_only()&&(p.0.erasable()||p.0.erasable_outline()))
    }
    pub fn erasable_outline(&self,id:u64)->bool{
        self.document.object(id).filter(|o|o.outline.is_some())
            .and_then(|o|self.contributions.objects.get(o.type_id.as_str()))
            .is_some_and(|p|!p.0.reference_only()&&p.0.erasable_outline())
    }
    /// Same portable paths used by committed paint, export and hit testing.
    pub fn erased_outline_paths(&self,id:u64,style:&OutlineStyle)->Result<Vec<Primitive>>{
        let o=self.document.editable_object(id).filter(|_|self.erasable_outline(id)).ok_or("outline not erasable")?;
        let original=o.outline.as_ref().unwrap();
        if style.color!=original.color||style.width!=original.width||style.opacity!=original.opacity||
            style.stroke_pattern!=original.stroke_pattern||style.solid_fill!=original.solid_fill||!style.extends_erase_sweeps(original){return Err("erase cannot change outline style or restore erased paint".into());}
        style.validate()?;
        let mut proposed=o.clone();proposed.outline=Some(style.clone());
        let provider=self.contributions.objects.get(&o.type_id).ok_or("missing outline provider")?;
        let mut paths=Vec::new();
        render_object(provider.0.as_ref(),&proposed,&mut paths)?;
        paths.retain(|p|!matches!(p,Primitive::Path{commands,..} if commands.is_empty()));
        Ok(paths)
    }
    pub fn erase_stroke_outline(&self,id:u64,previous:Option<(&OutlineStyle,&[Primitive])>,points:&[Point],radius:f64)
        ->Result<Option<(OutlineStyle,Vec<Primitive>)>>{
        let Some(o)=self.document.editable_object(id).filter(|_|self.erasable_outline(id))else{return Ok(None);};
        let paint=if previous.is_none(){self.paths(o)?}else{None};
        let (style,paths)=match previous{
            Some(pair)=>pair,
            None=>{let Some(paths)=paint.as_deref()else{return Ok(None);};(o.outline.as_ref().unwrap(),paths.as_slice())}
        };
        if !paths.iter().any(|path|primitive_hit(path,o.transform,points,radius)){return Ok(None);}
        let mut style=style.clone();
        style.add_erase_sweep(o.transform,points,radius)?;
        let replacement=self.erased_outline_paths(id,&style)?;
        Ok((replacement!=paths).then_some((style,replacement)))
    }
    /// Match an appearance to its quick-shape guide using the same semantic
    /// equivalence declared by the provider for snapping and editing.
    pub fn paired_outline_guide(&self,paint:u64)->Option<u64>{
        let object=self.document.object(paint)?;
        let guide=self.document.object(object.path_source?)?;
        let p=self.contributions.objects.get(&object.type_id)?;
        (p.0.erasable_outline()&&p.0.equivalent_geometry_source_type()==Some(guide.type_id.as_str())
            &&self.is_reference_only(guide.id)).then_some(guide.id)
    }
    pub fn paired_outline_paints(&self,guide:u64)->impl Iterator<Item=u64>+'_{
        self.document.objects().iter().filter(move|o|o.path_source==Some(guide)&&self.paired_outline_guide(o.id)==Some(guide)).map(|o|o.id)
    }
    /// A shared guide remains complete for its surviving consumers.
    pub fn exclusive_outline_guide(&self,paint:u64)->Option<u64>{
        let guide=self.paired_outline_guide(paint)?;
        (self.document.editable_object(guide).is_some()&&!self.document.objects().iter()
            .any(|o|o.id!=paint&&o.relation_sources(|_|true).any(|(_,source)|source==guide))).then_some(guide)
    }
    pub fn erased_guide_paths(&self,guide:u64,style:&OutlineStyle)->Result<Vec<Primitive>>{
        let o=self.document.editable_object(guide).filter(|_|self.is_reference_only(guide)).ok_or("guide not editable")?;
        let p=self.contributions.objects.get(&o.type_id).ok_or("missing guide provider")?;
        let mut proposed=o.clone();proposed.outline=Some(style.clone());
        Ok(crate::geometry::reference_object_paths(p.0.as_ref(),&proposed,o.transform,self.view,self.screen_extent,0.42,
            crate::construction_ink::ConstructionInk::from_document(self.document,self.fallback_paper))?.unwrap_or_default())
    }
    /// If one eraser gesture touches an edge and its endpoint marker,
    /// treat the marker as part of the edge hit, not a second point delete.
    pub fn erase_endpoint_markers(&self,targets:impl IntoIterator<Item=u64>)->BTreeSet<u64>{
        targets.into_iter().filter_map(|id|self.document.object(self.paired_outline_guide(id).unwrap_or(id)))
            .flat_map(|o|o.geometry_bindings.values().map(|anchor|anchor.object_id))
            .filter(|&id|self.document.object(id).and_then(|o|self.contributions.objects.get(&o.type_id))
                .and_then(|p|p.0.geometry()).and_then(|g|g.independent_point_handle()).is_some())
            .collect()
    }
    /// Include private companion guides, but never cascade through a
    /// surviving unrelated path, attachment, or constraint.
    pub fn coupled_erase_ids(&self,targets:&BTreeSet<u64>)->BTreeSet<u64>{
        let mut ids=targets.clone();
        let direct_guides:Vec<_>=targets.iter().copied().filter(|id|self.is_reference_only(*id)).collect();
        for guide in direct_guides{
            ids.extend(self.paired_outline_paints(guide).filter(|id|self.document.editable_object(*id).is_some()));
        }
        let counterparts:Vec<_>=ids.iter().filter_map(|&id|self.paired_outline_guide(id))
            .filter(|&id|self.document.editable_object(id).is_some()).collect();
        ids.extend(counterparts);
        loop{
            let retained_sources:BTreeSet<_>=self.document.objects().iter().filter(|o|!ids.contains(&o.id))
                .flat_map(|o|o.relation_sources(|_|true).map(|(_,source)|source)).collect();
            let count=ids.len();
            ids.retain(|id|!self.is_reference_only(*id)||!retained_sources.contains(id));
            if ids.len()==count{return self.document.removal_closure(&ids).unwrap_or(ids);}
        }
    }
    pub fn reference_hits_along_where(&self,points:&[Point],radius:f64,mut eligible:impl FnMut(&Object)->bool)->Result<Vec<u64>>{
        if points.is_empty(){return Ok(vec![]);}
        if !radius.is_finite()||radius<0.||points.iter().any(|p|!p.x.is_finite()||!p.y.is_finite()){return Err("invalid guide hit query".into());}
        let bounds=points.iter().fold([f64::INFINITY,f64::INFINITY,f64::NEG_INFINITY,f64::NEG_INFINITY],|b,p|
            [b[0].min(p.x-radius),b[1].min(p.y-radius),b[2].max(p.x+radius),b[3].max(p.y+radius)]);
        let ink=crate::construction_ink::ConstructionInk::from_document(self.document,self.fallback_paper);
        let mut hits=vec![];
        for o in self.semantic_candidates(bounds){
            if self.document.editable_object(o.id).is_none()||!self.is_reference_only(o.id)||!eligible(o){continue;}
            let Some(provider)=self.contributions.objects.get(&o.type_id)else{continue;};
            if crate::geometry::reference_object_paths(provider.0.as_ref(),o,o.transform,self.view,self.screen_extent,0.42,ink)?
                .is_some_and(|paths|paths.iter().any(|p|primitive_hit(p,Transform::default(),points,radius))){hits.push(o.id);}
        }
        Ok(hits)
    }
    /// Shared broad phase. A mutable/speculative context always uses the
    /// exhaustive reference; an immutable editor revision shares one index.
    fn spatial_candidates(&self,bounds:[f64;4])->Result<Vec<&Object>>{
        let scope=self.document.layer_scope(self.active_layer);
        if let Some(caches)=self.spatial{
            let cache=&caches.hit;
            if let Some(index)=cache.get_or_build(self.document,self.contributions,spatial::Domain::Hit)?{
                return Ok(index.query(bounds).into_iter().map(|i|&self.document.objects()[i]).filter(|o|self.document.layer_scope(o.layer)==scope&&self.document.layer_access(o.layer,true)).collect());
            }
            cache.observe(self.document.objects().len());
        }
        let mut out=vec![];
        for layer in self.document.scoped_layers(scope).rev().filter(|l|self.document.layer_access(l.id,true)){
            for o in self.document.objects().iter().rev().filter(|o|o.layer==layer.id){
                if let Some(b)=self.contributions.hit_bounds(o)?{
                    if b[0]<=bounds[2]&&b[2]>=bounds[0]&&b[1]<=bounds[3]&&b[3]>=bounds[1]{out.push(o);}
                }
            }
        }
        Ok(out)
    }
    pub(crate) fn semantic_candidates(&self,bounds:spatial::Bounds)->Vec<&Object>{
        let scope=self.document.layer_scope(self.active_layer);
        if bounds.iter().all(|v|v.is_finite()){
            if let Some(caches)=self.spatial{
                let cache=&caches.semantic;
                if let Ok(Some(index))=cache.get_or_build(self.document,self.contributions,spatial::Domain::Semantic){
                    return index.query(bounds).into_iter().map(|i|&self.document.objects()[i]).filter(|o|!o.geometry_unavailable&&self.document.layer_scope(o.layer)==scope&&self.document.layer_access(o.layer,false)).collect();
                }
                cache.observe(self.document.objects().len());
            }
        }
        let mut out=vec![];
        for layer in self.document.scoped_layers(scope).rev().filter(|l|self.document.layer_access(l.id,false)){
            out.extend(self.document.objects().iter().rev().filter(|o|o.layer==layer.id&&!o.geometry_unavailable));
        }
        out
    }
    /// Classification is supplied by the object provider, independent of
    /// whether its reference paths currently happen to be displayed.
    pub fn is_reference_only(&self,id:u64)->bool{
        self.document.object(id).and_then(|o|self.contributions.objects.get(&o.type_id)).is_some_and(|p|p.0.reference_only())
    }
    /// Region membership of reference-only objects. Unbounded guides use
    /// their visible extent, but cannot count as wholly contained.
    pub fn reference_region_hits(&self,polygon:&[Point],contained:bool)->Result<BTreeSet<u64>>{
        if polygon.len()<3||polygon.len()>20000||polygon.iter().any(|p|!p.x.is_finite()||!p.y.is_finite()){return Err("invalid selection region".into());}
        let query=polygon.iter().fold([f64::INFINITY,f64::INFINITY,f64::NEG_INFINITY,f64::NEG_INFINITY],|a,p|[a[0].min(p.x),a[1].min(p.y),a[2].max(p.x),a[3].max(p.y)]);
        let mut edge=polygon.to_vec();edge.push(polygon[0]);
        let mut ids=BTreeSet::new();
        for o in self.semantic_candidates(query){
            if self.document.editable_object(o.id).is_none(){continue;}
            let Some(provider)=self.contributions.objects.get(&o.type_id)else{continue;};
            if !provider.0.reference_only(){continue;}
            let hit=if contained{
                if let Some(g)=provider.0.geometry(){
                    if g.curves(o.schema,&o.payload)?.iter().any(|c|!c.domain().min.is_finite()||!c.domain().max.is_finite()){continue;}
                }
                let Some(paths)=provider.0.reference_paths(o.schema,&o.payload)?else{continue;};
                let Some([x,y,r,b])=conservative_bounds(&paths,o.transform)else{continue;};
                let corners=[Point::new(x,y),Point::new(r,y),Point::new(r,b),Point::new(x,b)];
                corners.iter().all(|p|point_in_polygon(*p,&edge)||edge.windows(2).any(|w|distance(*p,w[0],w[1])<1e-8))
                    &&!edge.iter().any(|p|p.x>x&&p.x<r&&p.y>y&&p.y<b)
                    &&!edge.windows(2).any(|w|corners.iter().zip(corners.iter().cycle().skip(1)).any(|(a,b)|{
                        let cross=|p:Point,q:Point,s:Point|(q.x-p.x)*(s.y-p.y)-(q.y-p.y)*(s.x-p.x);
                        cross(*a,*b,w[0])*cross(*a,*b,w[1])<0.&&cross(w[0],w[1],*a)*cross(w[0],w[1],*b)<0.
                    }))
            }else{
                let Some(paths)=crate::geometry::reference_world_paths(provider.0.as_ref(),o.schema,&o.payload,o.transform,self.view,self.screen_extent,1.)?else{continue;};
                paths.iter().any(|p|region_intersects(p,Transform::default(),&edge))
            };
            if hit{ids.insert(o.id);}
        }
        Ok(self.selection_roots(&ids))
    }
    /// Test one known placement (e.g. the enclosing frame border).
    /// Visibility, scope and paint order are the caller's responsibility.
    pub fn paths_hit(&self,id:u64,point:Point,tolerance:f64)->Result<bool>{
        let Some(o)=self.document.object(id)else{return Ok(false);};
        Ok(self.paths(o)?.is_some_and(|paths|paths.iter().any(|p|
            primitive_hit(p,o.transform,&[point],tolerance))))
    }
    pub fn hit_test(&self, point: Point, tolerance: f64) -> Result<Option<u64>> {
        if !tolerance.is_finite()||tolerance<0.||!point.x.is_finite()||!point.y.is_finite(){return Err("invalid hit query".into());}
        // A bounded raw probe only on the top editable layer avoids the
        // dense-overlap index gather and never skips a higher-ranked hit.
        if self.spatial.is_some(){
            if let Some(layer)=self.document.scoped_layers(self.document.layer_scope(self.active_layer)).rev().find(|l|self.document.layer_access(l.id,true)){
                for object in self.document.objects().iter().rev().take(8).filter(|o|o.layer==layer.id){
                    if let Some(paths)=self.paths(object)?{
                        if paths.iter().any(|p|primitive_hit(p,object.transform,&[point],tolerance)){return Ok(Some(object.id));}
                    }
                }
            }
        }
        let query=[point.x-tolerance,point.y-tolerance,point.x+tolerance,point.y+tolerance];
        for object in self.spatial_candidates(query)?{
            if let Some(paths)=self.paths(object)?{
                if paths.iter().any(|p|primitive_hit(p,object.transform,&[point],tolerance)){return Ok(Some(object.id));}
            }
        }
        Ok(None)
    }
    pub fn hits(&self, point: Point, tolerance: f64) -> Result<Vec<u64>> {
        self.hits_along(&[point],tolerance)
    }
    /// Hit-test a swept pointer polyline against the scene without rendering
    /// or flattening each object again for every pointer sample.
    pub fn hits_along(&self,points:&[Point],tolerance:f64)->Result<Vec<u64>> {
        self.hits_along_excluding(points,tolerance,&BTreeSet::new())
    }
    pub fn hits_along_excluding(&self,points:&[Point],tolerance:f64,exclude:&BTreeSet<u64>)->Result<Vec<u64>>{
        self.hits_along_where(points,tolerance,|object|!exclude.contains(&object.id))
    }
    /// Apply tool-owned eligibility before expensive narrow-phase path
    /// preparation and intersection tests. Preserve the shared spatial
    /// index, visibility rules and front-to-back ordering.
    pub fn hits_along_where(&self,points:&[Point],tolerance:f64,mut eligible:impl FnMut(&Object)->bool)->Result<Vec<u64>>{
        if points.is_empty() {return Ok(vec![]);}
        if !tolerance.is_finite()||tolerance<0.||points.iter().any(|p|!p.x.is_finite()||!p.y.is_finite()) {return Err("invalid hit query".into());}
        let query=points.iter().fold([f64::INFINITY,f64::INFINITY,f64::NEG_INFINITY,f64::NEG_INFINITY],|a,p|[a[0].min(p.x),a[1].min(p.y),a[2].max(p.x),a[3].max(p.y)]);
        let mut hits=vec![];
        for object in self.spatial_candidates([query[0]-tolerance,query[1]-tolerance,query[2]+tolerance,query[3]+tolerance])?{
            if !eligible(object){continue;}
            let Some(paths) = self.paths(object)? else { continue };
            if paths.iter().any(|p| primitive_hit(p, object.transform, points, tolerance)) { hits.push(object.id); }
        }
        Ok(hits)
    }
    /// Find editable objects intersecting a closed region. Geometry and
    /// ownership are handled here, not in individual selection tools.
    pub fn region_hits(&self,polygon:&[Point])->Result<BTreeSet<u64>>{self.region_hits_mode(polygon,false)}
    pub fn region_hits_mode(&self,polygon:&[Point],contained:bool)->Result<BTreeSet<u64>>{
        if polygon.len()<3||polygon.len()>20000||polygon.iter().any(|p|!p.x.is_finite()||!p.y.is_finite()){return Err("invalid selection region".into());}
        let query=polygon.iter().fold([f64::INFINITY,f64::INFINITY,f64::NEG_INFINITY,f64::NEG_INFINITY],|a,p|[a[0].min(p.x),a[1].min(p.y),a[2].max(p.x),a[3].max(p.y)]);
        let mut edge=polygon.to_vec();edge.push(polygon[0]);
        let mut ids=BTreeSet::new();
        for object in self.spatial_candidates(query)?{
            let hit=if contained{
                // Conservative enclosure: include the complete rendered extent,
                // including stroke width. Concave lassos must not cut through it.
                let Some([x,y,r,b])=self.object_bounds(object)?else{continue;};
                let corners=[Point::new(x,y),Point::new(r,y),Point::new(r,b),Point::new(x,b)];
                corners.iter().all(|p|point_in_polygon(*p,&edge)||edge.windows(2).any(|w|distance(*p,w[0],w[1])<1e-8))
                    &&!edge.iter().any(|p|p.x>x&&p.x<r&&p.y>y&&p.y<b)
                    &&!edge.windows(2).any(|w|corners.iter().zip(corners.iter().cycle().skip(1)).any(|(a,b)|{
                        let cross=|p:Point,q:Point,s:Point|(q.x-p.x)*(s.y-p.y)-(q.y-p.y)*(s.x-p.x);
                        cross(*a,*b,w[0])*cross(*a,*b,w[1])<0.&&cross(w[0],w[1],*a)*cross(w[0],w[1],*b)<0.
                    }))
            }else{
                let Some(paths)=self.paths(object)?else{continue;};
                paths.iter().any(|p|region_intersects(p,object.transform,&edge))
            };
            if hit{ids.insert(object.id);}
        }
        // A selected container already owns its descendants.
        Ok(self.selection_roots(&ids))
    }
    pub fn selection_roots(&self,ids:&BTreeSet<u64>)->BTreeSet<u64>{
        if ids.len()<=1{return ids.clone();}
        // Only attached objects need an ancestry lookup. Build it once for
        // the batch instead of repeatedly scanning the entire document.
        let parents:BTreeMap<_,_>=self.document.objects().iter()
            .filter_map(|o|o.attachment.as_ref().map(|a|(o.id,a.parent))).collect();
        ids.iter().copied().filter(|id|{
            let mut current=*id;
            while let Some(&parent)=parents.get(&current){
                if ids.contains(&parent){return false;}
                current=parent;
            }
            true
        }).collect()
    }
    /// Candidate contours on the editable destination layer, ordered front to back.
    /// The caller still performs exact containment against these world-space paths.
    pub fn closed_paint_boundaries(&self,at:Point)->Result<Vec<(u64,Vec<PathCommand>)>>{
        let mut out=vec![];
        for object in self.spatial_candidates([at.x,at.y,at.x,at.y])?{
            if object.layer!=self.active_layer||object.geometry_unavailable{continue;}
            let Some(provider)=self.contributions.objects.get(&object.type_id)else{continue;};
            if let Some(path)=provider.0.closed_paint_boundary(object.schema,&object.payload)?{
                out.push((object.id,path.iter().map(|command|command.transformed(object.transform)).collect()));
            }
        }
        Ok(out)
    }
    pub fn selection_bounds(&self,ids:&BTreeSet<u64>)->Result<Option<[f64;4]>>{
        if ids.len()<=1{return match ids.first(){Some(id)=>self.bounds(*id),None=>Ok(None)};}
        let mut bounds:Option<[f64;4]>=None;
        for object in self.document.objects().iter().filter(|o|ids.contains(&o.id)){
            if let Some(b)=self.object_bounds(object)?{
                bounds=Some(match bounds{None=>b,Some(a)=>[a[0].min(b[0]),a[1].min(b[1]),a[2].max(b[2]),a[3].max(b[3])]});
            }
        }
        Ok(bounds)
    }
    pub fn bounds(&self, id: u64) -> Result<Option<[f64;4]>> {
        let Some(object) = self.document.object(id) else { return Ok(None); };
        self.object_bounds(object)
    }
    pub fn bounds_with_transform(&self,id:u64,transform:Transform)->Result<Option<[f64;4]>>{
        let Some(object)=self.document.object(id) else{return Ok(None);};
        let mut proposed=object.clone();proposed.transform=transform;
        self.object_bounds(&proposed)
    }
    pub fn object_bounds(&self,object:&Object)->Result<Option<[f64;4]>>{
        let transform=object.transform;
        let Some(paths) = self.paths(object)? else { return Ok(None); };
        let mut bounds: Option<[f64;4]> = None;
        for primitive in paths.iter() {
            let image_path;
            let (commands,pad)=match primitive {
                Primitive::Path{commands,stroke,..}=>(commands,stroke.as_ref().map_or(0.,|s|s.width*scale(transform)/2.)),
                Primitive::PaintedPath{commands,..}=>(commands,0.),
                Primitive::Image{rect,..}=>{image_path=rect_path(*rect);(&image_path,0.)},
                Primitive::Ribbon{sections,..}=>{image_path=RibbonSection::contour(sections);(&image_path,0.)},
                Primitive::OverlayLabel{..}=>continue,
            };
            for path in flatten(commands, transform) {
                for p in path {
                    bounds = Some(match bounds {
                        None => [p.x-pad,p.y-pad,p.x+pad,p.y+pad],
                        Some([x,y,max_x,max_y]) => [x.min(p.x-pad),y.min(p.y-pad),max_x.max(p.x+pad),max_y.max(p.y+pad)],
                    });
                }
            }
        }
        Ok(bounds)
    }
    fn paths(&self,object:&Object)->Result<Option<std::sync::Arc<Vec<Primitive>>>>{
        self.contributions.object_paths(object)
    }
}
fn transform(t: Transform, p: Point) -> Point {
    let [a,b,c,d,e,f] = t.0;
    Point::new(a*p.x+c*p.y+e,b*p.x+d*p.y+f)
}
fn scale(t: Transform) -> f64 {
    let [a,b,c,d,_,_] = t.0;
    // Largest singular value (conservative stroke extent).
    let sum = a*a+b*b+c*c+d*d;
    let det = a*d-b*c;
    ((sum+(sum*sum-4.*det*det).max(0.).sqrt())/2.).sqrt()
}
fn flatten(commands: &[PathCommand], t: Transform) -> Vec<Vec<Point>> {
    let mut result = vec![];
    let mut path = vec![];
    for cmd in commands {
        match *cmd {
            PathCommand::Move(p) => { if !path.is_empty() { result.push(std::mem::take(&mut path)); } path.push(transform(t,p)); }
            PathCommand::Line(p) => path.push(transform(t,p)),
            PathCommand::Cubic(a,b,c) => {
                let a=transform(t,a); let b=transform(t,b); let c=transform(t,c);
                let start=path.last().copied().unwrap_or(c);
                for n in 1..=32 {
                    let u=n as f64/32.; let v=1.-u;
                    path.push(Point::new(v*v*v*start.x+3.*v*v*u*a.x+3.*v*u*u*b.x+u*u*u*c.x,v*v*v*start.y+3.*v*v*u*a.y+3.*v*u*u*b.y+u*u*u*c.y));
                }
            }
            PathCommand::Close => if let Some(first)=path.first().copied() { path.push(first); },
        }
    }
    if !path.is_empty() { result.push(path); }
    result
}
fn distance(p: Point, a: Point, b: Point) -> f64 {
    let dx=b.x-a.x; let dy=b.y-a.y; let length=dx*dx+dy*dy;
    let t=if length>0. { ((p.x-a.x)*dx+(p.y-a.y)*dy)/length } else { 0. }.clamp(0.,1.);
    (p.x-a.x-t*dx).hypot(p.y-a.y-t*dy)
}
/// Centerline distance to a contributed finite reference path. Keep
/// selection independent of the provider's paint width.
pub(crate) fn reference_path_distance(paths:&[Primitive],t:Transform,query:Point)->Option<f64>{
    paths.iter().filter_map(|p|match p{
        Primitive::Path{commands,..}=>Some(commands),_=>None,
    }).flat_map(|commands|flatten(commands,t)).filter_map(|path|{
        if path.len()==1{Some(distance(query,path[0],path[0]))}
        else{path.windows(2).map(|w|distance(query,w[0],w[1])).min_by(f64::total_cmp)}
    }).min_by(f64::total_cmp)
}
fn swept_segment(points:&[Point],a:Point,b:Point,r:f64)->bool {
    let close=|p:Point|distance(p,a,b)<=r;
    if points.len()==1 {return close(points[0]);}
    let cross=|p:Point,q:Point,s:Point|(q.x-p.x)*(s.y-p.y)-(q.y-p.y)*(s.x-p.x);
    points.windows(2).any(|w| {
        let (c,d)=(w[0],w[1]);
        if a.x.min(b.x)>c.x.max(d.x)+r||c.x.min(d.x)>a.x.max(b.x)+r||
           a.y.min(b.y)>c.y.max(d.y)+r||c.y.min(d.y)>a.y.max(b.y)+r {return false;}
        if close(c)||close(d)||distance(a,c,d)<=r||distance(b,c,d)<=r {return true;}
        // Proper intersection; collinear overlap is handled by distance above.
        cross(a,b,c)*cross(a,b,d)<0.&&cross(c,d,a)*cross(c,d,b)<0.
    })
}
/// Bézier control hulls contain the entire curve; include stroke extent.
pub(crate) fn conservative_bounds(paths:&[Primitive],t:Transform)->Option<[f64;4]>{
    let mut bounds:Option<[f64;4]>=None;
    let stroke_scale=scale(t);
    for primitive in paths{
        let mut add=|p:Point,pad:f64|{
            let p=t.apply(p);let b=[p.x-pad,p.y-pad,p.x+pad,p.y+pad];
            bounds=Some(match bounds{None=>b,Some(a)=>[a[0].min(b[0]),a[1].min(b[1]),a[2].max(b[2]),a[3].max(b[3])]});
        };
        match primitive{
            Primitive::Path{commands,..}|Primitive::PaintedPath{commands,..}=>{
                let pad=if let Primitive::Path{stroke:Some(s),..}=primitive{s.width*stroke_scale/2.}else{0.};
                for cmd in commands{
                    match *cmd{
                        PathCommand::Move(p)|PathCommand::Line(p)=>add(p,pad),
                        PathCommand::Cubic(a,b,c)=>{add(a,pad);add(b,pad);add(c,pad);},
                        PathCommand::Close=>{}
                    }
                }
            }
            Primitive::Ribbon{sections,..}=>{for s in sections{add(s.left,0.);add(s.right,0.);}}
            Primitive::OverlayLabel{..}=>{},
            Primitive::Image{rect:[x,y,w,h],..}=>{
                for p in [Point::new(*x,*y),Point::new(x+w,*y),Point::new(*x,y+h),Point::new(x+w,y+h)]{add(p,0.);}
            }
        }
    }
    bounds
}
fn point_in_polygon(p:Point,polygon:&[Point])->bool{
    polygon.windows(2).fold(false,|inside,e|{
        let (a,b)=(e[0],e[1]);
        if (a.y>p.y)!=(b.y>p.y)&&p.x<(b.x-a.x)*(p.y-a.y)/(b.y-a.y)+a.x{!inside}else{inside}
    })
}
fn region_intersects(primitive:&Primitive,t:Transform,edge:&[Point])->bool{
    if primitive_hit(primitive,t,edge,0.){return true;}
    let image;
    let commands=match primitive{Primitive::Path{commands,..}|Primitive::PaintedPath{commands,..}=>commands,Primitive::Image{rect,..}=>{image=rect_path(*rect);&image},Primitive::Ribbon{sections,..}=>{image=RibbonSection::contour(sections);&image},Primitive::OverlayLabel{..}=>return false};
    flatten(commands,t).iter().any(|path|path.iter().any(|p|point_in_polygon(*p,edge)))
}
pub(crate) fn primitive_hit(primitive: &Primitive, transform: Transform, points:&[Point], tolerance: f64) -> bool {
    let image_path;
    let (commands,filled,stroke)=match primitive {
        Primitive::Path{commands,fill,stroke}=>(commands,fill.is_some(),stroke.as_ref()),
        Primitive::PaintedPath{commands,..}=>(commands,true,None),
        Primitive::Image{rect,..}=>{image_path=rect_path(*rect);(&image_path,true,None)},
        Primitive::Ribbon{sections,..}=>{image_path=RibbonSection::contour(sections);(&image_path,true,None)},
        Primitive::OverlayLabel{..}=>return false
    };
    // Independent straight segments (including dense pigment dabs) do
    // not need thousands of separately allocated two-point polylines.
    // Test the original segments exactly; no material-specific hit policy.
    if !filled&&commands.len()%2==0{
        if let Some(s)=stroke{
            if commands.chunks_exact(2).all(|c|matches!(c,[PathCommand::Move(_),PathCommand::Line(_)])){
                let threshold=tolerance+s.width*scale(transform)/2.;
                return commands.chunks_exact(2).any(|c|{
                    let [PathCommand::Move(a),PathCommand::Line(b)]=c else{unreachable!()};
                    swept_segment(points,transform.apply(*a),transform.apply(*b),threshold)
                });
            }
        }
    }
    let paths=flatten(commands, transform);
    if let Some(s)=stroke {
        let threshold=tolerance+s.width*scale(transform)/2.;
        if paths.iter().any(|path| path.windows(2).any(|p| swept_segment(points,p[0],p[1],threshold))) { return true; }
    }
    if filled {
        // Non-zero winding across contours, including implicit closing segments.
        if points.len()>1 && paths.iter().any(|path|path.iter().zip(path.iter().cycle().skip(1)).take(path.len()).any(|(a,b)|swept_segment(points,*a,*b,tolerance))) {return true;}
        for &point in points {
        let mut winding=0i32;
        for path in &paths {
            if path.len()<2 { continue; }
            for (a,b) in path.iter().zip(path.iter().cycle().skip(1)).take(path.len()) {
                let cross=(b.x-a.x)*(point.y-a.y)-(b.y-a.y)*(point.x-a.x);
                if a.y<=point.y && b.y>point.y && cross>0. { winding+=1; }
                if a.y>point.y && b.y<=point.y && cross<0. { winding-=1; }
            }
        }
        if winding!=0 { return true; }
        }
    }
    false
}

fn rect_path([x,y,w,h]:[f64;4])->Vec<PathCommand>{
    vec![PathCommand::Move(Point::new(x,y)),PathCommand::Line(Point::new(x+w,y)),PathCommand::Line(Point::new(x+w,y+h)),PathCommand::Line(Point::new(x,y+h)),PathCommand::Close]
}
