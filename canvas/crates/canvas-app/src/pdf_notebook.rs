//! Build an independent, staged notebook; never touch the live editor.
//! The client publishes the staging file only after all pages succeed.
use super::{result_string, string, Document, Editor, Notebook, PageId, PageLayout, PageSize, Result};
use serde::Deserialize;
use serde_json::json;
use std::{ffi::c_char, path::Path};

const PDF_MIME: &str = "application/pdf";
const POINT_TO_MM: f64 = 25.4 / 72.;
const POINT_TO_CANVAS: f64 = 96. / 72.;
const MAX_PREVIEW_BYTES: u64 = 256 * 1024 * 1024;

#[derive(Deserialize)]
struct PdfNotebook {
    source: String,
    pages: Vec<PdfPage>,
    grid_columns:Option<usize>,
    tool_id:Option<String>,
}

#[derive(Deserialize)]
struct PdfPage {
    path: String,
    width: f64,
    height: f64,
    page: u32,
}

fn pdf_import_tool(contributions: &canvas_core::Contributions, choice: Option<&str>) -> Result<String> {
    let mut matching = contributions.tools().filter(|tool| {
        choice.is_none_or(|id| tool.id() == id) &&
            tool.file_input().is_some_and(|types| types.contains(&PDF_MIME))
    });
    let tool = matching.next().ok_or("PDF import tool is not enabled")?;
    if matching.next().is_some() {
        return Err("select a PDF import tool".into());
    }
    Ok(tool.id().to_owned())
}

fn stage(path: &Path, pdf: PdfNotebook) -> Result<()> {
    stage_with(path, pdf, canvas_standard::contributions)
}

fn stage_with(
    path: &Path,
    pdf: PdfNotebook,
    providers: impl Fn() -> Result<canvas_core::Contributions>,
) -> Result<()> {
    let selected = pdf_import_tool(&providers()?, pdf.tool_id.as_deref())?;
    if pdf.pages.is_empty() || pdf.pages.len() > 64 {
        return Err("PDF must contain 1–64 pages".into());
    }
    let first=pdf.pages[0].page;
    let mut total = 0u64;
    let mut layouts = Vec::with_capacity(pdf.pages.len());
    for (index, page) in pdf.pages.iter().enumerate() {
        if page.page.checked_sub(first)!=Some(index as u32)
            || !(3. ..=7500.).contains(&page.width)
            || !(3. ..=7500.).contains(&page.height)
        {
            return Err("Invalid PDF page dimensions or order".into());
        }
        total = total.saturating_add(std::fs::metadata(&page.path)?.len());
        if total > MAX_PREVIEW_BYTES {
            return Err("PDF previews exceed the import size limit".into());
        }
        layouts.push(PageLayout {
            size: PageSize::Fixed {
                width_mm: page.width * POINT_TO_MM,
                height_mm: page.height * POINT_TO_MM,
            },
            ..PageLayout::default()
        });
    }
    if let Some(columns)=pdf.grid_columns {
        let previews=pdf.pages.into_iter().map(|page|json!({
            "path":page.path,"width":page.width*POINT_TO_CANVAS,
            "height":page.height*POINT_TO_CANVAS,"page":page.page
        })).collect::<Vec<_>>();
        let mut editor=Editor::new(Document::default(),providers()?)?;
        editor.apply(&selected,editor.active_layer(),json!({
            "source":pdf.source,"mime":"application/pdf","origin":{"x":0.,"y":0.},
            "grid_columns":columns,"previews":previews
        }))?;
        Notebook::create(path,PageLayout::default())?.save_active(PageId::FIRST,editor.document())?;
        return Ok(());
    }
    let notebook = Notebook::create(path, layouts[0])?;
    let mut previous = PageId::FIRST;
    for (index, (page, layout)) in pdf.pages.into_iter().zip(layouts).enumerate() {
        let mut editor = Editor::new(Document::default(), providers()?)?;
        editor.apply(&selected, editor.active_layer(), json!({
            "source": pdf.source,
            "mime": "application/pdf",
            "origin": {"x":0.,"y":0.},
            "preview_only": index != 0,
            "previews":[{
                "path": page.path,
                "width": page.width * POINT_TO_CANVAS,
                "height": page.height * POINT_TO_CANVAS,
                "page": page.page,
            }]
        }))?;
        if index == 0 {
            notebook.save_active(previous, editor.document())?;
        } else {
            // A Document clone shares immutable asset bytes. Only one
            // page's rendered assets are loaded at a time.
            previous = notebook.append_page_with_document(
                previous, None, layout, editor.document().clone(),
            )?.info.id;
        }
    }
    if previous != PageId::FIRST {
        notebook.switch_page(previous, None, PageId::FIRST)?;
    }
    Ok(())
}

/// Stage a PDF in a caller-owned temporary directory.
///
/// # Safety
/// Both pointers must reference NUL-terminated UTF-8. The result follows
/// canvas_free_string ownership, like the other JSON C ABI functions.
#[no_mangle]
pub unsafe extern "C" fn canvas_stage_pdf_notebook(path: *const c_char, input: *const c_char) -> *mut c_char {
    result_string(|| {
        // SAFETY: The staging path stays NUL-terminated and readable until copied.
        let path = unsafe { string(path) }?;
        // SAFETY: The notebook request JSON stays NUL-terminated and readable until copied.
        let input = unsafe { string(input) }?;
        let result = serde_json::from_str(&input)
            .map_err(Into::into)
            .and_then(|pdf| stage(Path::new(&path), pdf));
        Ok(match result {
            Ok(()) => json!({"ok":true}),
            Err(err) => json!({"ok":false,"error":err.to_string()}),
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::PathBuf, time::{SystemTime, UNIX_EPOCH}};

    struct Scratch(PathBuf);
    impl Scratch {
        fn new() -> Result<Self> {
            let path=std::env::temp_dir().join(format!("canvas-pdf-{}-{}",std::process::id(),
                SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()));
            fs::create_dir(&path)?;
            Ok(Self(path))
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) { let _=fs::remove_dir_all(&self.0); }
    }

    #[test]
    fn staged_pdf_uses_the_selected_mime_provider_not_a_standard_tool_id() -> Result<()> {
        struct ExternalPdf;
        impl canvas_core::Tool for ExternalPdf {
            fn id(&self) -> &'static str { "external.pdf.import" }
            fn label(&self) -> &'static str { "External import" }
            fn file_input(&self) -> Option<&'static [&'static str]> { Some(&[PDF_MIME]) }
            fn apply(&self,ctx:&mut canvas_core::ToolContext<'_>,input:serde_json::Value)->Result<()> {
                assert_eq!(input["mime"],PDF_MIME);
                ctx.document.add_layer("External PDF provider ran")?;
                Ok(())
            }
        }
        impl phenix_plugin::PluginInstance for ExternalPdf {
            fn contribute(&self,registrar:&mut phenix_plugin::Registrar)->std::result::Result<(),phenix_plugin::Failure>{
                registrar.add(canvas_core::ToolContribution(Box::new(ExternalPdf)))?;
                Ok(())
            }
        }
        let providers=|| -> Result<canvas_core::Contributions>{
            let mut catalog=phenix_plugin::PluginCatalog::new();
            let plugin=catalog.register("external.pdf",|()|Ok(ExternalPdf))?;
            let mut runtime=catalog.instance();
            runtime.load(&plugin,())?;
            canvas_core::Contributions::resolve(&runtime)
        };
        let scratch=Scratch::new()?;
        let preview=scratch.0.join("preview.png");
        fs::write(&preview,b"test preview")?;
        let pdf=|tool_id|PdfNotebook{
            source:"fixture.pdf".into(),grid_columns:None,tool_id:Some(tool_id),
            pages:vec![PdfPage{path:preview.to_string_lossy().into_owned(),width:300.,height:450.,page:0}],
        };
        let target=scratch.0.join("external.canvas");
        assert!(stage_with(&target,pdf("phenix.media.import-pdf".into()),providers).is_err());
        assert!(!target.exists());
        stage_with(&target,pdf("external.pdf.import".into()),providers)?;
        let page=Notebook::open(&target)?.active_page()?;
        assert!(page.document.layers().iter().any(|layer|layer.name=="External PDF provider ran"));
        Ok(())
    }

    #[test]
    fn staged_pdf_preserves_order_size_locked_rasters_and_only_one_source() -> Result<()> {
        let scratch=Scratch::new()?;
        let source=scratch.0.join("original.pdf");
        let preview=scratch.0.join("preview.png");
        let original=include_bytes!("../../../plugins/media/fixtures/page.pdf");
        let raster=include_bytes!("../../../plugins/media/fixtures/pixel.png");
        fs::write(&source,original)?;
        fs::write(&preview,raster)?;
        let pages=vec![
            PdfPage {path:preview.to_string_lossy().into_owned(),width:300.,height:450.,page:0},
            PdfPage {path:preview.to_string_lossy().into_owned(),width:500.,height:250.,page:1},
        ];
        let target=scratch.0.join("staging.canvas");
        stage(&target,PdfNotebook {source:source.to_string_lossy().into_owned(),pages,grid_columns:None,tool_id:None})?;
        let notebook=Notebook::open(&target)?;
        let catalog=notebook.catalog()?;
        assert_eq!(catalog.active,PageId::FIRST);
        assert_eq!(catalog.pages.len(),2);
        for (index,info) in catalog.pages.iter().enumerate() {
            let page=notebook.load_page(info.id)?;
            let doc=page.document;
            let item=&doc.objects()[0];
            assert_eq!(item.payload["page"],index);
            let layer=doc.layers().iter().find(|l|l.id==item.layer).unwrap();
            assert!(layer.locked);
            let source_id=item.payload["source"].as_u64().unwrap();
            let raster_id=item.payload["asset"].as_u64().unwrap();
            assert_eq!(doc.asset(raster_id).unwrap().bytes.as_ref(),raster);
            assert_eq!(source_id==raster_id,index!=0);
            if index==0 { assert_eq!(doc.asset(source_id).unwrap().bytes.as_ref(),original); }
            let width=if index==0{300.}else{500.};
            assert_eq!(item.payload["rect"][2].as_f64(),Some(width*POINT_TO_CANVAS));
            assert!(matches!(info.layout.size,PageSize::Fixed{width_mm,..} if width_mm==width*POINT_TO_MM));
        }
        let grid=scratch.0.join("grid.canvas");
        let pages=vec![
            PdfPage{path:preview.to_string_lossy().into_owned(),width:300.,height:450.,page:1},
            PdfPage{path:preview.to_string_lossy().into_owned(),width:500.,height:250.,page:2},
            PdfPage{path:preview.to_string_lossy().into_owned(),width:430.,height:350.,page:3},
        ];
        stage(&grid,PdfNotebook {source:source.to_string_lossy().into_owned(),pages,grid_columns:Some(2),tool_id:None})?;
        let grid=Notebook::open(&grid)?.active_page()?;
        assert_eq!(grid.info.layout.size,PageSize::Infinite);
        let objects=grid.document.objects();
        assert_eq!(objects.len(),3);
        assert_eq!(objects[0].payload["page"],1);
        assert_eq!(objects[1].payload["page"],2);
        assert_eq!(objects[2].payload["page"],3);
        assert_eq!(objects[1].payload["rect"][0].as_f64(),Some(430.*POINT_TO_CANVAS+24.));
        assert!(objects[2].payload["rect"][1].as_f64().unwrap()>450.*POINT_TO_CANVAS);
        assert_eq!(objects[0].payload["source"],objects[2].payload["source"]);
        let invalid=scratch.0.join("invalid.canvas");
        let pages=vec![
            PdfPage{path:preview.to_string_lossy().into_owned(),width:300.,height:450.,page:1},
            PdfPage{path:preview.to_string_lossy().into_owned(),width:300.,height:450.,page:3},
        ];
        assert!(stage(&invalid,PdfNotebook{source:source.to_string_lossy().into_owned(),pages,grid_columns:None,tool_id:None}).is_err());
        assert!(!invalid.exists());
        Ok(())
    }
}
