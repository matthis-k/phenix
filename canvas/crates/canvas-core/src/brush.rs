//! Optional free-form adapter. Plugins own stroke semantics and rendering.
use super::*;

const INTERACTION_INPUT_BUDGET:usize=20_000;
const GUIDED_INPUT_BUDGET:usize=20_000;
const GUIDED_OUTPUT_BUDGET:usize=20_000;
// Bound freehand work without imposing the lasso and guide subdivision
// budget on a stroke that stores and renders its full input.
const FREEHAND_SAMPLE_BUDGET:usize=64*1024;

/// Document-space pressure samples for a bounded, general interaction.
pub fn document_samples(samples:&[PointerSample],view:Viewport)->Result<Vec<PointerSample>>{
    normalize_samples(samples,view,INTERACTION_INPUT_BUDGET,"invalid stroke sample count")
}

fn normalize_samples(samples:&[PointerSample],view:Viewport,budget:usize,budget_error:&'static str)->Result<Vec<PointerSample>>{
    if samples.is_empty(){return Err("invalid stroke sample count".into());}
    if samples.len()>budget{return Err(budget_error.into());}
    let mut result=Vec::new();
    result.try_reserve_exact(samples.len())?;
    let origin=samples[0].time_ms;let mut previous:Option<PointerSample>=None;
    for sample in samples{
        sample.validate()?;
        let document_sample=view.document_sample(*sample);
        let position=document_sample.position;
        if !position.x.is_finite()||!position.y.is_finite(){return Err("invalid document position".into());}
        let time_ms=match (origin,sample.time_ms){(Some(a),Some(b))=>Some((b-a).max(0.)),_=>None};
        let input_speed=previous.and_then(|p|{let dt=time_ms?-p.time_ms?;if dt>0.{Some((position.x-p.position.x).hypot(position.y-p.position.y)*1000./dt)}else{None}}).or(sample.input_speed);
        let next=PointerSample{position,time_ms,input_speed,..document_sample};previous=Some(next);
        if result.last().is_some_and(|last:&PointerSample|last.position==position){continue;}
        result.push(next);
    }
    Ok(result)
}

/// A brush may use any codec and renderer; it does not need to be a standard
/// ink type. The adapter does not know any built-in brush names.
pub trait Brush:Send+Sync{
    fn tool_id(&self)->&'static str;
    fn label(&self)->&'static str;
    fn icon(&self)->Option<&'static str>{None}
    fn icon_color_sample(&self)->Option<&'static str>{None}
    fn palette_foreground(&self)->Option<&'static str>{None}
    fn surfaces(&self)->&'static [&'static str]{&[]}
    fn group(&self)->Option<ToolGroup>{None}
    fn uniform_coverage(&self,_settings:&Value)->bool{false}
    /// Default guide-following preference, independently selected by each brush.
    fn follow_guides_by_default(&self)->bool{false}
    /// Open property catalog; the selected guide supplies the matching
    /// traversal mapping. An unsupported property leaves tracing unchanged.
    fn guide_snap_properties(&self)->Vec<SnapProperty>{vec![SnapProperty::length(),SnapProperty::angle()]}
    fn object_type(&self)->&dyn ObjectType;
    fn hover_footprint(&self,_sample:PointerSample,_settings:&Value,_ctx:&ToolRead<'_>,_out:&mut Vec<Primitive>)->Result<()>{Ok(())}
    fn parameters(&self)->Vec<Parameter>{vec![]}
    fn scenario_methods(&self)->Vec<ScenarioMethod>{vec![ScenarioMethod::pointer("stroke")]}
    fn scenarios(&self)->Vec<ToolScenario>{vec![]}
    fn build(&self,samples:&[PointerSample],settings:&Value,ctx:&ToolRead<'_>)->Result<Value>;
    /// Optional typed alternate contact preview, avoiding payload encoding
    /// and decoding for every pointer update. Portable default stays generic.
    fn contact_samples(&self,samples:&[PointerSample],settings:&Value,ctx:&ToolRead<'_>,_previous:Option<&PreviewState>)->Result<Option<(Vec<canvas_render::textured::Contact>,Option<PreviewState>)>>{
        let payload=self.build(samples,settings,ctx)?;
        Ok(self.object_type().contact_segments(1,&payload)?.map(|contacts|(contacts,None)))
    }
    fn render_preview(&self,ctx:&ToolRead<'_>,input:&Value,out:&mut Vec<Primitive>)->Result<()>{
        let _=ctx;self.object_type().render(1,input,out)
    }
    /// Brushes may render their typed, transient representation directly.
    /// The default uses the same validated payload as a committed object.
    fn render_samples(&self,samples:&[PointerSample],settings:&Value,ctx:&ToolRead<'_>,out:&mut Vec<Primitive>)->Result<()>{
        let payload=self.build(samples,settings,ctx)?;
        self.object_type().validate(1,&payload)?;
        self.render_preview(ctx,&payload,out)
    }
    /// Optional typed transient computation. The adapter manages the
    /// lifetime of its state; the default is exact stateless rendering.
    /// Optional continuous reference stroke using the tool's normal evaluator.
    fn parameter_sweep(&self,_parameter:&Parameter,_settings:&Value,_viewport:SweepViewport,_ctx:&ToolRead<'_>)->Result<Option<ParameterSweep>>{Ok(None)}
    /// Single reference stroke at the current settings, not a parameter sweep.
    fn settings_preview(&self,_settings:&Value,_viewport:SweepViewport,_ctx:&ToolRead<'_>)->Result<Option<ParameterSweep>>{Ok(None)}
    fn render_samples_incremental(&self,samples:&[PointerSample],settings:&Value,ctx:&ToolRead<'_>,_previous:Option<&PreviewState>,out:&mut Vec<Primitive>)->Result<Option<PreviewState>>{
        self.render_samples(samples,settings,ctx,out)?;Ok(None)
    }
}
pub struct BrushTool<B:Brush>(pub B);
impl<B:Brush> BrushTool<B>{
    fn parameters(&self,profile:InteractionProfile)->Vec<Parameter>{
        let mut p=self.0.parameters();
        p.push(Parameter::toggle("follow_guides","Follow construction guides",(profile.is_construction()&&self.0.follow_guides_by_default())).describe("Snap the stroke to nearby construction guides instead of freely drawing."));
        p.push(Parameter::toggle("reversible_guides","Retrace to shorten guided strokes",true).advanced().describe("Dragging backward along the same guide shortens the current guided stroke."));
        p.push(Parameter::toggle("angle_radians","Angles in radians",false).advanced().describe("Display guided angles in radians rather than degrees."));
        p.extend(property_snap_parameters(self.0.guide_snap_properties(),"off"));
        p
    }
}
fn brush_settings_patch(parameters:&[Parameter],patch:&Value)->Value{
    let mut patch=patch.clone();
    if let Some(fields)=patch.as_object_mut(){
        if fields.contains_key("color")&&parameters.iter().any(|p|matches!(p.kind,ParameterKind::NamedColorSlot)){
            fields.entry("color_slot").or_insert_with(||Value::String(String::new()));
        }
    }
    patch
}
impl<B:Brush> Tool for BrushTool<B>{
    fn authoring_context(&self)->Option<crate::AuthoringContext>{Some(crate::AuthoringContext::Artwork)}
    fn id(&self)->&'static str{self.0.tool_id()}
    fn label(&self)->&'static str{self.0.label()}
    fn icon(&self)->Option<&'static str>{self.0.icon()}
    fn icon_color_sample(&self)->Option<&'static str>{self.0.icon_color_sample()}
    fn palette_foreground(&self)->Option<&'static str>{self.0.palette_foreground()}
    fn surfaces(&self)->&'static [&'static str]{self.0.surfaces()}
    fn group(&self)->Option<ToolGroup>{self.0.group()}
    fn gesture(&self)->Option<&dyn GestureTool>{Some(self)}
    fn requires_finger_ink(&self)->bool{true}
    fn uniform_preview_coverage(&self,ctx:&ToolRead<'_>)->usize{
        let Ok(settings)=resolve_parameters(&self.parameters(ctx.profile),ctx.settings)else{return 0;};
        usize::from(self.0.uniform_coverage(&settings))
    }
    fn scenario_methods(&self)->Result<Vec<ScenarioMethod>>{Ok(self.0.scenario_methods())}
    fn scenarios(&self)->Result<Vec<ToolScenario>>{Ok(self.0.scenarios())}
    fn has_menu(&self)->bool{true}
    fn parameter_panel(&self,ctx:&ToolRead<'_>)->Result<Option<ParameterPanel>>{
        ParameterPanel::new(self.parameters(ctx.profile),ctx.settings)
    }
    fn parameter_sweep(&self,ctx:&ToolRead<'_>,key:&str,values:&Value,viewport:SweepViewport)->Result<Option<ParameterSweep>>{
        viewport.validate()?;
        let parameters=self.parameters(ctx.profile);
        let settings=resolve_parameters(&parameters,if values.is_null(){ctx.settings}else{values})?;
        // The preview transport uses an empty property key for a reference
        // sample; real parameter keys select the independent help sweep.
        if key.is_empty(){return self.0.settings_preview(&settings,viewport,ctx);}
        let Some(parameter)=parameters.iter().find(|p|p.key==key)else{return Ok(None);};
        if parameter.sweep_value(0.).is_none(){return Ok(None);}
        self.0.parameter_sweep(parameter,&settings,viewport,ctx)
    }
    fn menu(&self,ctx:&ToolRead<'_>)->Result<Option<ToolMenu>>{
        Ok(Some(ToolMenu{title:format!("{} settings",self.0.label()),choices:parameter_choices(&self.parameters(ctx.profile),ctx.settings)?}))
    }
    fn pointer_hover(&self,ctx:&ToolRead<'_>,sample:PointerSample,out:&mut Vec<Primitive>)->Result<()>{
        self.0.hover_footprint(sample,&resolve_parameters(&self.parameters(ctx.profile),ctx.settings)?,ctx,out)
    }
    fn overlay(&self,ctx:&ToolRead<'_>,out:&mut Vec<Primitive>)->Result<()>{
        if ctx.settings["follow_guides"].as_bool().unwrap_or_else(||ctx.profile.is_construction()&&self.0.follow_guides_by_default()){ctx.reference_overlay(out)?;}
        ctx.brush_replication_overlay(out)?;
        Ok(())
    }
    fn parameter_settings_edit(&self,ctx:&ToolRead<'_>,patch:&Value)->Result<Option<ParameterSettingsEdit>>{
        let parameters=self.parameters(ctx.profile);
        let before=resolve_parameters(&parameters,ctx.settings)?;
        let settings=update_parameter_overrides(&parameters,ctx.settings,&brush_settings_patch(&parameters,patch))?;
        let after=resolve_parameters(&parameters,&settings)?;
        // The adapter's committed overlay depends only on guide visibility;
        // the transient hover footprint is invalidated by the host.
        Ok(Some(ParameterSettingsEdit{settings,refresh_scene:before["follow_guides"]!=after["follow_guides"]}))
    }
    fn apply(&self,ctx:&mut ToolContext<'_>,input:Value)->Result<()>{
        if let Some(settings)=input.get("settings"){
            let parameters=self.parameters(ctx.profile);
            *ctx.settings=update_parameter_overrides(&parameters,ctx.settings,&brush_settings_patch(&parameters,settings))?;return Ok(());
        }
        let provider=self.0.object_type();
        provider.validate(1,&input)?;
        if let Some(copies)=ctx.initial_brush_copies()?{
            let payload=std::sync::Arc::new(input);
            for placement in std::iter::once(crate::Transform::default()).chain(copies.iter().copied()){
                ctx.document.insert_shared(ctx.layer,provider.id(),1,payload.clone(),vec![],placement)?;
            }
        }else{ctx.document.insert(ctx.layer,provider.id(),1,input)?;}
        Ok(())
    }
}
/// Geometry-driven subdivision of a retained parameter interval. Evaluate
/// the contributed curve, never interpolate the straight pointer chord.
/// Pressure, tilt and time interpolate independently of the centerline.
fn append_curve_interval(guide:&CurveGuide<'_>,a:(f64,PointerSample),b:(f64,PointerSample),spacing:f64,error:f64,depth:usize,out:&mut Vec<PointerSample>)->Result<()>{
    let distance=|p:Point,q:Point|(p.x-q.x).hypot(p.y-q.y);
    let at=|f:f64|guide.point_at(a.0+(b.0-a.0)*f);
    let p=a.1.position;let q=b.1.position;
    let dx=q.x-p.x;let dy=q.y-p.y;let len=dx.hypot(dy);
    let chord_error=|r:Point|{
        if len==0.{return distance(r,p);}
        let u=(((r.x-p.x)*(dx/len)+(r.y-p.y)*(dy/len))/len).clamp(0.,1.);
        distance(r,Point::new(p.x+u*dx,p.y+u*dy))
    };
    let mid=at(0.5);
    let deviation=[at(0.25),mid,at(0.75)].into_iter().map(chord_error).fold(0.,f64::max);
    if !len.is_finite()||!deviation.is_finite(){return Err("invalid guide interval".into());}
    // Prevent periodic aliasing even when the interval covers whole turns.
    let split=guide.closed()&&(b.0-a.0).abs()>0.125||len>spacing||deviation>error;
    if split{
        if depth>=24{return Err("guide interval exceeds subdivision limit".into());}
        let mut sample=a.1.interpolate(b.1,0.5);sample.position=mid;
        let m=(a.0+(b.0-a.0)*0.5,sample);
        append_curve_interval(guide,a,m,spacing,error,depth+1,out)?;
        append_curve_interval(guide,m,b,spacing,error,depth+1,out)?;
    }else{
        // Never silently omit the remainder or join distant points when
        // the bounded stroke budget is exceeded.
        if out.len()>=GUIDED_OUTPUT_BUDGET{return Err("guided stroke exceeds sample budget".into());}
        out.push(b.1);
    }
    Ok(())
}
/// Parameter-domain tracking, independent of brush payloads or rendering.
/// The stack contains only the retained path, not the discarded retrace.
fn trace(guide:&CurveGuide<'_>,samples:&[PointerSample],view:Viewport,reversible:bool,settings:&Value,properties:&[SnapProperty],format:MeasurementFormat)->Result<(Vec<PointerSample>,f64,f64)>{
    let first=guide.project(samples[0].position).ok_or("curve projection failed")?;
    let mut last_t=first.parameter;let origin=last_t;let mut direction=0.;let mut motion=0_f64;
    let mut stack=vec![(origin,PointerSample{position:guide.point_at(origin),..samples[0]})];
    // Project actual observations only. A pointer chord can pass through
    // the interior of a closed curve and project onto a different branch.
    for &raw in &samples[1..]{
        let p=guide.project(raw.position).ok_or("curve projection failed")?;
        let t=if guide.closed(){
            let mut delta=(p.parameter-last_t+0.5).rem_euclid(1.)-0.5;
            if (delta.abs()-0.5).abs()<1e-8&&motion!=0.{delta=0.5*motion.signum();}
            last_t+delta
        }else{p.parameter};
        if !t.is_finite(){return Err("invalid guide parameter".into());}
        if (t-last_t).abs()>1e-9{motion=t-last_t;}
        last_t=t;
        let s=PointerSample{position:guide.point_at(t),..raw};
        if !reversible{stack.push((t,s));continue;}
        if (t-origin).abs()<1e-9{stack.truncate(1);continue;}
        let sign=(t-origin).signum();
        if direction==0.||direction!=sign{stack.truncate(1);direction=sign;}
        let progress=|u:f64|(u-origin)*direction;
        let target=progress(t);
        if target>progress(stack.last().unwrap().0)+1e-9{
            stack.push((t,s));
        }else{
            let mut removed=None;
            while stack.len()>1&&progress(stack.last().unwrap().0)>target+1e-9{removed=stack.pop();}
            if let Some((u,old))=removed{
                let (v,base)=*stack.last().unwrap();
                if (t-v).abs()>1e-9&&(u-v).abs()>1e-9{
                    let mut tip=base.interpolate(old,((t-v)/(u-v)).clamp(0.,1.));tip.position=guide.point_at(t);stack.push((t,tip));
                }
            }
        }
    }
    let end=stack.last().unwrap().0;
    // In reversible tracing the retained stack represents one directed
    // interval. Quantize its length, not its curve parameter or chord.
    let property=settings["snap_property"].as_str().unwrap_or("off");
    let snap=properties.iter().find_map(|p|p.selected(settings));
    if let Some((snap,value))=snap.zip(guide.traversal_property(property,origin,end,format)).filter(|_|reversible&&(end-origin).abs()>1e-9){
        let target=snap.snap(value);
        let t=guide.parameter_at_property(property,origin,end,target,format);
        let sign=(end-origin).signum();
        let progress=|u:f64|(u-origin)*sign;
        if progress(t)<progress(end)-1e-9{
            let mut removed=None;
            while stack.len()>1&&progress(stack.last().unwrap().0)>progress(t){removed=stack.pop();}
            if let Some((u,old))=removed{
                let (v,base)=*stack.last().unwrap();
                if (t-v).abs()>1e-9&&(u-v).abs()>1e-9{
                    let mut tip=base.interpolate(old,((t-v)/(u-v)).clamp(0.,1.));
                    tip.position=guide.point_at(t);stack.push((t,tip));
                }
            }
        }else if progress(t)>progress(end)+1e-9{
            let base=stack.last().unwrap().1;
            stack.push((t,PointerSample{position:guide.point_at(t),..base}));
        }
    }
    let end=stack.last().unwrap().0;
    // Geometry determines density, not time or pointer velocity. Limit
    // document-space approximation error even when zoomed far out.
    let spacing=(2./view.scale).min(2.);
    let error=(0.1/view.scale).min(0.05);
    let mut out=vec![stack[0].1];
    for pair in stack.windows(2){
        append_curve_interval(guide,pair[0],pair[1],spacing,error,0,&mut out)?;
    }
    Ok((out,origin,end))
}
impl<B:Brush> BrushTool<B>{
    fn prepare(&self,raw:&[PointerSample],ctx:&ToolRead<'_>)->Result<(Option<(Vec<PointerSample>,Value)>,Presentation,MeasurementFormat)>{
        let mut settings=resolve_parameters(&self.parameters(ctx.profile),ctx.settings)?;
        let mut samples=normalize_samples(raw,ctx.view,FREEHAND_SAMPLE_BUDGET,"freehand stroke exceeds sample budget")?;
        let mut details=Presentation::default();
        let radians=settings["angle_radians"].as_bool().unwrap_or(false);
        let mut format=ctx.document.measurement().format(ctx.document.measurement().units_per_mm,radians);
        if settings["follow_guides"].as_bool().unwrap_or(false){
            if let Some(guide)=ctx.nearest_curve(samples[0].position,20./ctx.view.scale)?{
                if raw.len()>GUIDED_INPUT_BUDGET{return Err("guided stroke exceeds input sample budget".into());}
                let reversible=settings["reversible_guides"].as_bool().unwrap_or(true);
                let moved=samples.len()>1;
                let origin=guide.project(samples[0].position).ok_or("curve projection failed")?.point;
                format=ctx.measurement_format_at(origin,radians)?;
                let (projected,start,end)=trace(&guide,&samples,ctx.view,reversible,&settings,&self.0.guide_snap_properties(),format)?;
                samples=projected;
                if reversible&&(end-start).abs()<=1e-8&&moved{return Ok((None,details,format));}
                if reversible&&(end-start).abs()>1e-8{guide.traversal_details(start,end,ctx.view,&mut details);}
            }else{settings["follow_guides"]=serde_json::json!(false);}
        }
        Ok((Some((samples,settings)),details,format))
    }
}
impl<B:Brush> GestureTool for BrushTool<B>{
    fn contact_preview(&self,ctx:&ToolRead<'_>,samples:&[PointerSample],previous:Option<&PreviewHistory>)->Result<Option<GesturePreview>>{
        let samples_origin=samples.first().map(|s|ctx.view.to_document(s.position));
        let (input,details,format)=self.prepare(samples,ctx)?;
        let Some((samples,settings))=input else{return Ok(None);};
        let Some((mesh,state))=self.0.contact_samples(&samples,&settings,ctx,previous.and_then(|h|h.state.as_ref()))?else{return Ok(None);};
        let mut preview=GesturePreview::new(ctx.view);
        preview.state=state;
        details.emit(ctx.view,format,&mut preview.paths);
        if let Some(copies)=ctx.brush_copies(samples_origin)?{
            preview.contact_groups.extend(copies.iter().map(|t|crate::ContactPreviewGroup{source:None,transform:*t,contacts:mesh.clone()}));
        }
        preview.contact_groups.insert(0,crate::ContactPreviewGroup{source:None,transform:crate::Transform::default(),contacts:mesh});
        Ok(Some(preview))
    }
    fn input(&self,samples:&[PointerSample],ctx:&ToolRead<'_>)->Result<Option<Value>>{
        let Some((samples,settings))=self.prepare(samples,ctx)?.0 else{return Ok(None);};
        let payload=self.0.build(&samples,&settings,ctx)?;
        self.0.object_type().validate(1,&payload)?;
        Ok(Some(payload))
    }
    fn preview_samples(&self,ctx:&ToolRead<'_>,samples:&[PointerSample],previous:Option<&PreviewHistory>)->Result<GesturePreview>{
        let samples_origin=samples.first().map(|s|ctx.view.to_document(s.position));
        let (input,details,format)=self.prepare(samples,ctx)?;
        let mut p=GesturePreview::new(ctx.view);
        if let Some((samples,settings))=input{
            p.state=self.0.render_samples_incremental(&samples,&settings,ctx,previous.and_then(|h|h.state.as_ref()),&mut p.paths)?;
            place_preview(&mut p,ctx,samples_origin,self.0.uniform_coverage(&settings))?;
        }
        details.emit(ctx.view,format,&mut p.paths);Ok(p)
    }
    fn preview(&self,ctx:&ToolRead<'_>,input:&Value)->Result<GesturePreview>{
        let mut p=GesturePreview::new(ctx.view);
        self.0.render_preview(ctx,input,&mut p.paths)?;
        let settings=resolve_parameters(&self.parameters(ctx.profile),ctx.settings)?;
        place_preview(&mut p,ctx,None,self.0.uniform_coverage(&settings))?;
        Ok(p)
    }
}

/// Measure only the original gesture and keep the original paint order.
fn place_preview(preview:&mut GesturePreview,ctx:&ToolRead<'_>,origin:Option<Point>,uniform:bool)->Result<()> {
    let Some(copies)=ctx.brush_copies(origin)? else{return Ok(());};
    let paths=std::mem::take(&mut preview.paths);
    if paths.is_empty(){return Ok(());}
    let count=preview.groups.len();
    let mut extra=copies.iter().map(|t|(*t,paths.clone())).collect::<Vec<_>>();
    preview.groups.push((crate::Transform::default(),paths));
    preview.groups.append(&mut extra);
    if uniform{preview.uniform_groups.extend(count..preview.groups.len());}
    Ok(())
}
