//! Asset-backed media placement. Platform codecs provide raster previews;
//! original bytes remain embedded in the document independently of those previews.
use canvas_core::{ObjectContribution,ObjectType,Primitive,Result,Tool,ToolContext,ToolContribution,Workspace,Point,PayloadEditing,CanvasControl};
use serde::{Deserialize,Serialize};
use serde_json::Value;
pub const TYPE:&str="phenix.media.raster";
pub const IMPORT:&str="phenix.media.import";
pub const PDF_IMPORT:&str="phenix.media.import-pdf";
#[derive(Deserialize,Serialize)]
struct Raster {asset:u64,rect:[f64;4],source:u64,page:Option<u32>}
fn decode(schema:u32,p:&Value)->Result<Raster>{
    if schema!=1{return Err("unsupported raster schema".into());}
    let r:Raster=serde_json::from_value(p.clone())?;
    if !r.rect.iter().all(|v|v.is_finite()) || r.rect[2]<=0. || r.rect[3]<=0. {return Err("invalid image bounds".into());}
    Ok(r)
}
pub struct RasterType;
impl ObjectType for RasterType {
    fn id(&self)-> &'static str {TYPE}
    fn validate(&self,schema:u32,p:&Value)->Result<()>{decode(schema,p).map(|_|())}
    fn editing(&self)->Option<&dyn PayloadEditing>{Some(self)}
    fn remap_assets(&self,schema:u32,p:&Value,ids:&std::collections::BTreeMap<u64,u64>)->Result<Value>{
        let mut r=decode(schema,p)?;
        r.asset=*ids.get(&r.asset).ok_or("missing preview asset")?;
        r.source=*ids.get(&r.source).ok_or("missing source asset")?;
        Ok(serde_json::to_value(r)?)
    }
    fn print_region(&self,schema:u32,p:&Value)->Result<Option<[f64;4]>>{let r=decode(schema,p)?;Ok(r.page.map(|_|r.rect))}
    fn render(&self,schema:u32,p:&Value,out:&mut Vec<Primitive>)->Result<()>{
        let r=decode(schema,p)?;
        out.push(Primitive::Image{asset:r.asset,rect:r.rect});Ok(())
    }
}
impl PayloadEditing for RasterType{
    fn handles(&self,schema:u32,p:&Value)->Result<Vec<CanvasControl>>{
        let [x,y,w,h]=decode(schema,p)?.rect;
        Ok(vec![CanvasControl::handle("nw",Point::new(x,y)),CanvasControl::handle("ne",Point::new(x+w,y)),CanvasControl::handle("sw",Point::new(x,y+h)),CanvasControl::handle("se",Point::new(x+w,y+h))])
    }
    fn edit(&self,schema:u32,p:&Value,key:&str,position:Point)->Result<Value>{
        let mut r=decode(schema,p)?;let [x,y,w,h]=r.rect;
        let (sx,sy)=match key{"nw"=>(-1.,-1.),"ne"=>(1.,-1.),"sw"=>(-1.,1.),"se"=>(1.,1.),_=>return Err("unknown image handle".into())};
        let anchor=Point::new(if sx>0.{x}else{x+w},if sy>0.{y}else{y+h});
        let scale=((position.x-anchor.x)*sx*w+(position.y-anchor.y)*sy*h)/(w*w+h*h);
        let scale=scale.max(1./w.min(h));
        let (nw,nh)=(w*scale,h*scale);
        r.rect=[if sx>0.{anchor.x}else{anchor.x-nw},if sy>0.{anchor.y}else{anchor.y-nh},nw,nh];
        Ok(serde_json::to_value(r)?)
    }
}
#[derive(Deserialize)]
struct Import {source:String,mime:String,previews:Vec<Preview>,origin:Point}
#[derive(Deserialize)]
struct Preview {path:String,width:f64,height:f64,page:Option<u32>}
fn read(path:&str)->Result<Vec<u8>>{
    use std::io::Read;
    let mut data=vec![];
    std::fs::File::open(path)?.take(128*1024*1024+1).read_to_end(&mut data)?;
    if data.is_empty() || data.len()>128*1024*1024{return Err("invalid asset size".into());}
    Ok(data)
}
pub struct ImportTool{pdf:bool}
impl Tool for ImportTool {
    fn id(&self)-> &'static str {if self.pdf{PDF_IMPORT}else{IMPORT}}
    fn label(&self)-> &'static str {if self.pdf{"Import PDF"}else{"Import image"}}
    fn icon(&self)->Option<&'static str>{Some("M 3 3 L 21 3 L 21 21 L 3 21 Z M 3 17 L 9 11 L 13 15 L 16 12 L 21 17 M 15 6 L 18 6 L 18 9 L 15 9 Z")}
    fn file_input(&self)->Option<&'static [&'static str]>{Some(if self.pdf{&["application/pdf"]}else{&["image/*"]})}
    fn edit_selection_after_action(&self)->bool{true}
    fn scenario_methods(&self)->Result<Vec<canvas_core::ScenarioMethod>>{Ok(vec![canvas_core::ScenarioMethod::action(if self.pdf{"pdf-import"}else{"image-import"})])}
    fn scenarios(&self)->Result<Vec<canvas_core::ToolScenario>>{
        use canvas_core::{ScenarioStep,ScenarioExpectation,ToolScenario,ACTION_DEVICES};
        use serde_json::json;
        const PNG:&[u8]=include_bytes!("../fixtures/pixel.png");
        const PDF:&[u8]=include_bytes!("../fixtures/page.pdf");
        let mut out=vec![];
        for device in ACTION_DEVICES{
            for pdf in [self.pdf]{
                let (method,source,mime,files)=if pdf{
                    ("pdf-import","fixture:page.pdf","application/pdf",vec![("page.pdf",PDF),("pixel.png",PNG)])
                }else{("image-import","fixture:pixel.png","image/png",vec![("pixel.png",PNG)])};
                let input=json!({"source":source,"mime":mime,"origin":{"x":30.,"y":40.},"previews":[{"path":"fixture:pixel.png","width":1.,"height":1.,"page":if pdf{Some(0)}else{None}}]});
                let check:fn(&canvas_core::Editor)->Result<()>=if pdf{|e|{
                    let o=&e.document().objects()[0];let r=decode(o.schema,&o.payload)?;
                    let layer=e.document().layers().iter().find(|l|l.id==o.layer).ok_or("missing PDF layer")?;
                    if !layer.locked||r.page!=Some(0)||e.document().asset(r.source).is_none_or(|a|a.bytes.as_ref()!=PDF)||e.document().asset(r.asset).is_none_or(|a|a.bytes.as_ref()!=PNG){return Err("PDF source, preview or locked layer missing".into());}
                    Ok(())
                }}else{|e|{
                    let o=&e.document().objects()[0];let r=decode(o.schema,&o.payload)?;
                    if r.rect!=[30.,40.,1.,1.]||r.page.is_some()||e.document().asset(r.source).is_none_or(|a|a.bytes.as_ref()!=PNG){return Err("image source or placement missing".into());}
                    Ok(())
                }};
                out.push(ToolScenario{method:method.into(),device:(*device).into(),steps:vec![
                    ScenarioStep::FileAction{input,files},
                    ScenarioStep::Expect(ScenarioExpectation{objects:Some(1),layers:Some(2),object_type:Some(TYPE.into()),selection:Some(if pdf{0}else{1}),..Default::default()}),
                    ScenarioStep::Check(check)
                ]});
            }
        }
        Ok(out)
    }
    fn apply(&self,ctx:&mut ToolContext<'_>,input:Value)->Result<()>{
        let import:Import=serde_json::from_value(input)?;
        if import.previews.is_empty() || import.previews.len()>64 || !import.origin.x.is_finite() || !import.origin.y.is_finite(){return Err("invalid import".into());}
        if (self.pdf&&import.mime!="application/pdf")||(!self.pdf&&!import.mime.starts_with("image/")){return Err("unsupported media for this tool".into());}
        let source=ctx.document.add_asset(&import.mime,read(&import.source)?)?;
        let is_pdf=import.mime=="application/pdf";
        // Media must not obscure subsequent ink on the current drawing layer.
        // Both media types start below ordinary content; images remain editable.
        let layer=ctx.document.add_background_layer(if is_pdf{"PDF"}else{"Image"})?;
        ctx.selection.clear();
        let origin=ctx.view.to_document(import.origin);
        let mut y=origin.y;
        for p in import.previews{
            if !(1. ..=10000.).contains(&p.width) || !(1. ..=10000.).contains(&p.height){return Err("invalid media dimensions".into());}
            let asset=ctx.document.add_asset("image/png",read(&p.path)?)?;
            let raster=Raster{asset,rect:[origin.x,y,p.width,p.height],source,page:p.page};
            let id=ctx.document.insert_with_resources(layer,TYPE,1,serde_json::to_value(raster)?,vec![source,asset])?;
            if !is_pdf{ctx.selection.insert(id);}
            y+=p.height+24.;
        }
        // Protect PDF backgrounds from accidental movement; the layer plugin
        // can explicitly unlock them. Images remain movable.
        if import.mime=="application/pdf" {ctx.document.set_layer_locked(layer,true)?;}
        Ok(())
    }
}
pub struct MediaPlugin;
impl phenix_plugin::PluginInstance for MediaPlugin{
    fn contribute(&self,r:&mut phenix_plugin::Registrar)->std::result::Result<(),phenix_plugin::Failure>{
        r.add(ObjectContribution(Box::new(RasterType)))?;
        r.add(ToolContribution(Box::new(ImportTool{pdf:false})))?;
        r.add(ToolContribution(Box::new(ImportTool{pdf:true})))?;
        r.add(Workspace::new("phenix.media.workspace","Media / PDF",&[IMPORT,PDF_IMPORT]))
    }
}
