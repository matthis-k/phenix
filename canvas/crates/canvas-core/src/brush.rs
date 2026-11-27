//! Optional free-form adapter. Plugins own stroke semantics and rendering.
use super::*;

/// Document-space pressure samples, independent of the platform and brush.
pub fn document_samples(samples:&[PointerSample],view:Viewport)->Result<Vec<PointerSample>>{
    if samples.is_empty()||samples.len()>20000{return Err("invalid stroke sample count".into());}
    let mut result=Vec::with_capacity(samples.len());
    for sample in samples{
        let position=view.to_document(sample.position);
        sample.validate()?;
        if !position.x.is_finite()||!position.y.is_finite(){return Err("invalid document position".into());}
        if result.last().is_some_and(|last:&PointerSample|last.position==position){continue;}
        result.push(PointerSample{position,..*sample});
    }
    Ok(result)
}

/// A brush may use any codec and renderer; it does not need to be a standard
/// ink type. The adapter does not know any built-in brush names.
pub trait Brush:Send+Sync{
    fn tool_id(&self)->&'static str;
    fn label(&self)->&'static str;
    fn icon(&self)->Option<&'static str>{None}
    fn group(&self)->Option<ToolGroup>{None}
    fn object_type(&self)->&dyn ObjectType;
    fn parameters(&self)->Vec<Parameter>{vec![]}
    fn build(&self,samples:&[PointerSample],settings:&Value,ctx:&ToolRead<'_>)->Result<Value>;
    fn render_preview(&self,ctx:&ToolRead<'_>,input:&Value,out:&mut Vec<Primitive>)->Result<()>{
        let _=ctx;self.object_type().render(1,input,out)
    }
}
pub struct BrushTool<B:Brush>(pub B);
impl<B:Brush> BrushTool<B>{
    fn parameters(&self)->Vec<Parameter>{
        let mut p=self.0.parameters();
        p.push(Parameter::toggle("follow_guides","Follow construction guides",false));
        p
    }
}
impl<B:Brush> Tool for BrushTool<B>{
    fn id(&self)->&'static str{self.0.tool_id()}
    fn label(&self)->&'static str{self.0.label()}
    fn icon(&self)->Option<&'static str>{self.0.icon()}
    fn group(&self)->Option<ToolGroup>{self.0.group()}
    fn gesture(&self)->Option<&dyn GestureTool>{Some(self)}
    fn has_menu(&self)->bool{true}
    fn parameter_panel(&self,ctx:&ToolRead<'_>)->Result<Option<ParameterPanel>>{
        ParameterPanel::new(self.parameters(),ctx.settings)
    }
    fn menu(&self,ctx:&ToolRead<'_>)->Result<Option<ToolMenu>>{
        Ok(Some(ToolMenu{title:format!("{} settings",self.0.label()),choices:parameter_choices(&self.parameters(),ctx.settings)?}))
    }
    fn overlay(&self,ctx:&ToolRead<'_>,out:&mut Vec<Primitive>)->Result<()>{
        if ctx.settings["follow_guides"].as_bool().unwrap_or(false){ctx.reference_overlay(out)?;}
        Ok(())
    }
    fn apply(&self,ctx:&mut ToolContext<'_>,input:Value)->Result<()>{
        if let Some(settings)=input.get("settings"){
            *ctx.settings=resolve_parameters(&self.parameters(),settings)?;return Ok(());
        }
        let provider=self.0.object_type();
        provider.validate(1,&input)?;ctx.document.insert(ctx.layer,provider.id(),1,input)?;Ok(())
    }
}
impl<B:Brush> GestureTool for BrushTool<B>{
    fn input(&self,samples:&[PointerSample],ctx:&ToolRead<'_>)->Result<Value>{
        let mut settings=resolve_parameters(&self.parameters(),ctx.settings)?;
        let mut samples=document_samples(samples,ctx.view)?;
        if settings["follow_guides"].as_bool().unwrap_or(false){
            if let Some(guide)=ctx.nearest_curve(samples[0].position,20./ctx.view.scale)?{
                // Project intermediate positions too. Otherwise sparse fast
                // samples on a circle would be joined by a straight chord.
                let length:f64=samples.windows(2).map(|w|(w[1].position.x-w[0].position.x).hypot(w[1].position.y-w[0].position.y)).sum();
                let step=(2./ctx.view.scale).max(length/((20000-samples.len()).max(1) as f64));
                let mut projected=Vec::with_capacity(samples.len());
                let project=|mut s:PointerSample|->Result<PointerSample>{s.position=guide.project(s.position).ok_or("curve projection failed")?.point;Ok(s)};
                projected.push(project(samples[0])?);
                for w in samples.windows(2){
                    let len=(w[1].position.x-w[0].position.x).hypot(w[1].position.y-w[0].position.y);
                    let count=(len/step).ceil().max(1.) as usize;
                    for i in 1..=count{projected.push(project(w[0].interpolate(w[1],i as f64/count as f64))?);}
                }
                samples=projected;
            }else{settings["follow_guides"]=serde_json::json!(false);}
        }
        let payload=self.0.build(&samples,&settings,ctx)?;
        self.0.object_type().validate(1,&payload)?;Ok(payload)
    }
    fn preview(&self,ctx:&ToolRead<'_>,input:&Value)->Result<GesturePreview>{
        let mut p=GesturePreview::new(ctx.view);self.0.render_preview(ctx,input,&mut p.paths)?;Ok(p)
    }
}
