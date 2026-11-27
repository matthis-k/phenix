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
impl<B:Brush> Tool for BrushTool<B>{
    fn id(&self)->&'static str{self.0.tool_id()}
    fn label(&self)->&'static str{self.0.label()}
    fn icon(&self)->Option<&'static str>{self.0.icon()}
    fn group(&self)->Option<ToolGroup>{self.0.group()}
    fn gesture(&self)->Option<&dyn GestureTool>{Some(self)}
    fn has_menu(&self)->bool{!self.0.parameters().is_empty()}
    fn parameter_panel(&self,ctx:&ToolRead<'_>)->Result<Option<ParameterPanel>>{
        ParameterPanel::new(self.0.parameters(),ctx.settings)
    }
    fn menu(&self,ctx:&ToolRead<'_>)->Result<Option<ToolMenu>>{
        Ok(Some(ToolMenu{title:format!("{} settings",self.0.label()),choices:parameter_choices(&self.0.parameters(),ctx.settings)?}))
    }
    fn apply(&self,ctx:&mut ToolContext<'_>,input:Value)->Result<()>{
        if let Some(settings)=input.get("settings"){
            *ctx.settings=resolve_parameters(&self.0.parameters(),settings)?;return Ok(());
        }
        let provider=self.0.object_type();
        provider.validate(1,&input)?;ctx.document.insert(ctx.layer,provider.id(),1,input)?;Ok(())
    }
}
impl<B:Brush> GestureTool for BrushTool<B>{
    fn input(&self,samples:&[PointerSample],ctx:&ToolRead<'_>)->Result<Value>{
        let settings=resolve_parameters(&self.0.parameters(),ctx.settings)?;
        let payload=self.0.build(&document_samples(samples,ctx.view)?,&settings,ctx)?;
        self.0.object_type().validate(1,&payload)?;Ok(payload)
    }
    fn preview(&self,ctx:&ToolRead<'_>,input:&Value)->Result<GesturePreview>{
        let mut p=GesturePreview::new(ctx.view);self.0.render_preview(ctx,input,&mut p.paths)?;Ok(p)
    }
}
