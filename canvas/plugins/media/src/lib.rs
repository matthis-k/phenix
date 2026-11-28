//! Asset-backed media placement. Platform codecs provide raster previews;
//! original bytes remain embedded in the document independently of those previews.
use canvas_core::{ObjectContribution,ObjectType,Primitive,Result,Tool,ToolContext,ToolContribution,Workspace,Point,PayloadEditing,CanvasControl};
use serde::{Deserialize,Serialize};
use serde_json::Value;
pub const TYPE:&str="phenix.media.raster";
pub const IMPORT:&str="phenix.media.import";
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
pub struct ImportTool;
impl Tool for ImportTool {
    fn id(&self)-> &'static str {IMPORT}
    fn label(&self)-> &'static str {"Import media"}
    fn icon(&self)->Option<&'static str>{Some("M 3 3 L 21 3 L 21 21 L 3 21 Z M 3 17 L 9 11 L 13 15 L 16 12 L 21 17 M 15 6 L 18 6 L 18 9 L 15 9 Z")}
    fn file_input(&self)->Option<&'static [&'static str]>{Some(&["image/*","application/pdf"])}
    fn edit_selection_after_action(&self)->bool{true}
    fn scenario_methods(&self)->Result<Vec<canvas_core::ScenarioMethod>>{Ok(vec![canvas_core::ScenarioMethod::action("image-import"),canvas_core::ScenarioMethod::action("pdf-import")])}
    fn apply(&self,ctx:&mut ToolContext<'_>,input:Value)->Result<()>{
        let import:Import=serde_json::from_value(input)?;
        if import.previews.is_empty() || import.previews.len()>64 || !import.origin.x.is_finite() || !import.origin.y.is_finite(){return Err("invalid import".into());}
        if import.mime!="application/pdf" && !import.mime.starts_with("image/"){return Err("unsupported media".into());}
        let source=ctx.document.add_asset(&import.mime,read(&import.source)?)?;
        let is_pdf=import.mime=="application/pdf";
        let layer=if is_pdf{ctx.document.add_background_layer("PDF")?}else{ctx.document.add_layer("Image")?};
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
        r.add(ToolContribution(Box::new(ImportTool)))?;
        r.add(Workspace::new("phenix.media.workspace","Media / PDF",&[IMPORT]))
    }
}
