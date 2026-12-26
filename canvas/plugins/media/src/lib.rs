//! Asset-backed media placement. Platform codecs provide raster previews;
//! original bytes remain embedded in the document independently of those previews.
use canvas_core::{ObjectContribution,ObjectType,Primitive,Result,Tool,ToolContext,ToolContribution,Workspace,Point,PayloadEditing,CanvasControl};
use serde::{Deserialize,Serialize};
use serde_json::Value;
mod frame_rect;
pub mod media_frame;
pub mod pdf_frame;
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
struct Import {
    source:String,mime:String,previews:Vec<Preview>,origin:Point,
    // PDF notebooks own the original once; the remaining independent
    // pages need only their own immutable raster.
    #[serde(default)]
    preview_only:bool,
    #[serde(default)]
    place_here:bool,
    #[serde(default)]
    grid_columns:Option<usize>,
}
#[derive(Deserialize)]
struct Preview {path:String,width:f64,height:f64,page:Option<u32>}
fn read(path:&str)->Result<Vec<u8>>{read_limited(path,128*1024*1024)}
fn read_limited(path:&str,limit:usize)->Result<Vec<u8>>{
    use std::io::Read;
    let mut data=vec![];
    std::fs::File::open(path)?.take(limit as u64+1).read_to_end(&mut data)?;
    if data.is_empty() || data.len()>limit{return Err("invalid asset size".into());}
    Ok(data)
}
pub struct ImportTool{pdf:bool}
impl Tool for ImportTool {
    fn id(&self)-> &'static str {if self.pdf{PDF_IMPORT}else{IMPORT}}
    fn label(&self)-> &'static str {if self.pdf{"Import PDF"}else{"Import image"}}
    fn icon(&self)->Option<&'static str>{Some("M 5 4 H 19 Q 21 4 21 6 V 18 Q 21 20 19 20 H 5 Q 3 20 3 18 V 6 Q 3 4 5 4 Z M 4 16 L 9 11 L 13 15 L 16 12 L 20 16 M 16 8 h .01")}
    fn file_input(&self)->Option<&'static [&'static str]>{Some(if self.pdf{&["application/pdf"]}else{&["image/*"]})}
    fn edit_selection_after_action(&self)->bool{!self.pdf}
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
        if self.pdf {
            if let Some(create) = input.get("frame_create") {
                return pdf_frame::create(ctx, create.clone());
            }
            if let Some(update) = input.get("frame_update") {
                return pdf_frame::update(ctx, update.clone());
            }
        }
        if !self.pdf {
            if let Some(create) = input.get("media_frame_create") {
                return media_frame::create(ctx, create.clone());
            }
        }
        let import:Import=serde_json::from_value(input)?;
        if import.previews.is_empty() || import.previews.len()>64 || !import.origin.x.is_finite() || !import.origin.y.is_finite(){return Err("invalid import".into());}
        if (self.pdf&&import.mime!="application/pdf")||(!self.pdf&&!import.mime.starts_with("image/")){return Err("unsupported media for this tool".into());}
        let is_pdf=import.mime=="application/pdf";
        if import.preview_only&&(!is_pdf||import.previews.len()!=1){return Err("only a single PDF notebook page can omit its source copy".into());}
        let source=if import.preview_only{None}else{Some(ctx.document.add_asset(&import.mime,read(&import.source)?)?)};
        // Media must not obscure subsequent ink on the current drawing layer.
        // Both media types start below ordinary content; images remain editable.
        let layer=if import.place_here&&!is_pdf {
            if !ctx.document.layer_access(ctx.layer,true){return Err("layer not editable".into());}
            ctx.layer
        }else{ctx.document.add_background_layer(if is_pdf{"PDF"}else{"Image"})?};
        ctx.selection.clear();
        let origin=ctx.view.to_document(import.origin);
        let columns=import.grid_columns.map(|n|n.min(import.previews.len()));
        if import.grid_columns.is_some_and(|n|!is_pdf||!(1..=6).contains(&n)){
            return Err("invalid PDF grid column count".into());
        }
        let offsets=columns.map(|n|{
            let mut widths=vec![0_f64;n];
            let mut heights=vec![0_f64;import.previews.len().div_ceil(n)];
            for (i,p) in import.previews.iter().enumerate(){
                widths[i%n]=widths[i%n].max(p.width);
                heights[i/n]=heights[i/n].max(p.height);
            }
            fn track_offsets(sizes:&mut [f64]){
                let mut next=0.;
                for size in sizes {
                    let at=next;
                    next+=*size+24.;
                    *size=at;
                }
            }
            track_offsets(&mut widths);track_offsets(&mut heights);
            (n,widths,heights)
        });
        let mut y=origin.y;
        for (index,p) in import.previews.into_iter().enumerate(){
            if !(1. ..=10000.).contains(&p.width) || !(1. ..=10000.).contains(&p.height){return Err("invalid media dimensions".into());}
            let asset=ctx.document.add_asset("image/png",read(&p.path)?)?;
            let source=source.unwrap_or(asset);
            let (x,top)=offsets.as_ref().map(|(n,xs,ys)|(origin.x+xs[index%n],
                origin.y+ys[index/n])).unwrap_or((origin.x,y));
            let raster=Raster{asset,rect:[x,top,p.width,p.height],source,page:p.page};
            let resources=if source==asset{vec![asset]}else{vec![source,asset]};
            let id=ctx.document.insert_with_resources(layer,TYPE,1,serde_json::to_value(raster)?,resources)?;
            if !is_pdf{ctx.selection.insert(id);}
            y+=p.height+24.;
        }
        // Protect PDF backgrounds from accidental movement; the layer plugin
        // can explicitly unlock them. Images remain movable.
        if import.mime=="application/pdf" {ctx.document.set_layer_locked(layer,true)?;}
        Ok(())
    }
}
pub const RESOURCE_TOOL:&str="phenix.media.resources";
struct ResourceTool;
impl Tool for ResourceTool {
    fn id(&self)->&'static str{RESOURCE_TOOL}
    fn label(&self)->&'static str{"Resources"}
    fn surfaces(&self)->&'static [&'static str]{&[canvas_core::WHEEL_SURFACE,canvas_core::SIDEBAR_SURFACE,"canvas.surface.point-presenter"]}
    fn group(&self)->Option<canvas_core::ToolGroup>{Some(canvas_core::ToolGroup{id:"phenix.media",label:"Media"})}
    fn icon(&self)->Option<&'static str>{Some("M 3 6 H 9 L 11 8 H 21 V 19 H 3 Z M 12 10 V 17 M 8.5 13.5 H 15.5")}
    fn interaction_status(&self,_:&canvas_core::ToolRead<'_>)->Result<Option<canvas_core::InteractionStatus>>{
        Ok(Some(canvas_core::InteractionStatus{
            hint:"Tap where you want to insert".into(),pending:false,cancel:None,back:None,
            confirm:None,accept_adjustment:None,secondary:None,
        }))
    }
    // The presenter owns file picking. Activating the tool never edits the document.
    fn apply(&self,_:&mut ToolContext<'_>,_:Value)->Result<()>{Err("resources require a file presenter".into())}
    fn scenario_methods(&self)->Result<Vec<canvas_core::ScenarioMethod>>{Ok(vec![])}
}
mod media_requests;
mod pdf_notebook;
mod pdf_requests;
/// This plugin alone, which is all that building and testing its documents needs.
fn contributions()->Result<canvas_core::Contributions>{
    let mut catalog=phenix_plugin::PluginCatalog::new();
    let plugin=catalog.register("media",|()|Ok(MediaPlugin))?;
    let mut set=catalog.instance();
    set.load(&plugin,())?;
    canvas_core::Contributions::resolve(&set)
}
pub struct MediaPlugin;
impl phenix_plugin::PluginInstance for MediaPlugin{
    fn contribute(&self,r:&mut phenix_plugin::Registrar)->std::result::Result<(),phenix_plugin::Failure>{
        r.add(ObjectContribution(Box::new(RasterType)))?;
        r.add(ObjectContribution(Box::new(pdf_frame::PdfFrameType)))?;
        r.add(ObjectContribution(Box::new(media_frame::MediaFrameType)))?;
        r.add(ToolContribution(Box::new(ImportTool{pdf:false})))?;
        r.add(ToolContribution(Box::new(ImportTool{pdf:true})))?;
        r.add(ToolContribution(Box::new(ResourceTool)))?;
        for request in pdf_requests::REQUESTS.into_iter().chain(media_requests::REQUESTS){r.add(request)?;}
        r.add(Workspace::new("phenix.media.workspace","Media / PDF",&[RESOURCE_TOOL,IMPORT,PDF_IMPORT]))?;
        r.add(canvas_core::ToolCatalog{id:"media",tools:&[RESOURCE_TOOL,IMPORT,PDF_IMPORT],..Default::default()})
    }
}
