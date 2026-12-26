//! Build an independent, staged notebook; never touch the live editor.
//! The client publishes the staging file only after all pages succeed.
use crate::PDF_IMPORT;
use canvas_core::{notebook::{Notebook, PageId, PageLayout, PageSize}, Document, Editor, Result};
use serde::Deserialize;
use serde_json::json;
use std::{ffi::{c_char, CStr, CString}, path::Path};

const POINT_TO_MM: f64 = 25.4 / 72.;
const POINT_TO_CANVAS: f64 = 96. / 72.;
const MAX_PREVIEW_BYTES: u64 = 256 * 1024 * 1024;

#[derive(Deserialize)]
struct PdfNotebook {
    source: String,
    pages: Vec<PdfPage>,
    grid_columns: Option<usize>,
}

#[derive(Deserialize)]
struct PdfPage {
    path: String,
    width: f64,
    height: f64,
    page: u32,
}

fn stage(path: &Path, pdf: PdfNotebook) -> Result<()> {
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
        let mut editor=Editor::new(Document::default(),crate::contributions()?)?;
        editor.apply(PDF_IMPORT,editor.active_layer(),json!({
            "source":pdf.source,"mime":"application/pdf","origin":{"x":0.,"y":0.},
            "grid_columns":columns,"previews":previews
        }))?;
        Notebook::create(path,PageLayout::default())?.save_active(PageId::FIRST,editor.document())?;
        return Ok(());
    }
    let notebook = Notebook::create(path, layouts[0])?;
    let mut previous = PageId::FIRST;
    for (index, (page, layout)) in pdf.pages.into_iter().zip(layouts).enumerate() {
        let mut editor = Editor::new(Document::default(), crate::contributions()?)?;
        editor.apply(PDF_IMPORT, editor.active_layer(), json!({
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

/// Stage a PDF in a caller-owned temporary directory, off the UI thread.
/// Returns null on success or the error, which the host's canvas_free_string
/// releases.
///
/// # Safety
/// Both pointers must reference NUL-terminated UTF-8.
#[no_mangle]
pub unsafe extern "C" fn phenix_media_stage_pdf_notebook(path: *const c_char, input: *const c_char) -> *mut c_char {
    if path.is_null() || input.is_null() {
        return c"null input".to_owned().into_raw();
    }
    // SAFETY: Neither pointer is null, and the caller keeps both strings readable during the call.
    let (path, input) = unsafe { (CStr::from_ptr(path), CStr::from_ptr(input)) };
    let staged = std::panic::catch_unwind(|| stage(Path::new(path.to_str()?), serde_json::from_slice(input.to_bytes())?))
        .unwrap_or_else(|_| Err("cannot import this PDF".into()));
    match staged {
        Ok(()) => std::ptr::null_mut(),
        Err(error) => CString::new(error.to_string().replace('\0', " ")).unwrap_or_default().into_raw(),
    }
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
    fn staged_pdf_preserves_order_size_locked_rasters_and_only_one_source() -> Result<()> {
        let scratch=Scratch::new()?;
        let source=scratch.0.join("original.pdf");
        let preview=scratch.0.join("preview.png");
        let original=include_bytes!("../fixtures/page.pdf");
        let raster=include_bytes!("../fixtures/pixel.png");
        fs::write(&source,original)?;
        fs::write(&preview,raster)?;
        let pages=vec![
            PdfPage {path:preview.to_string_lossy().into_owned(),width:300.,height:450.,page:0},
            PdfPage {path:preview.to_string_lossy().into_owned(),width:500.,height:250.,page:1},
        ];
        let target=scratch.0.join("staging.canvas");
        stage(&target,PdfNotebook {source:source.to_string_lossy().into_owned(),pages,grid_columns:None})?;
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
        stage(&grid,PdfNotebook {source:source.to_string_lossy().into_owned(),pages,grid_columns:Some(2)})?;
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
        assert!(stage(&invalid,PdfNotebook{source:source.to_string_lossy().into_owned(),pages,grid_columns:None}).is_err());
        assert!(!invalid.exists());
        Ok(())
    }
}
