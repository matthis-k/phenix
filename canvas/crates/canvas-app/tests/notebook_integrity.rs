use canvas_app::*;
use canvas_core::notebook::{Notebook, PageId, PageLayout, PageSize};
use canvas_core::{Document, Result};
use serde_json::json;
use std::ffi::{c_char, CStr, CString};
use std::path::Path;

fn path_string(path: &Path) -> CString {
    CString::new(path.to_str().unwrap()).unwrap()
}

extern "C" {
    fn canvas_saved_destinations_json() -> *mut c_char;
}

fn read_json(value: *mut c_char) -> Result<serde_json::Value> {
    assert!(!value.is_null());
    let result = serde_json::from_slice(unsafe {
        // SAFETY: The non-null result is an owned, terminated JSON string and remains live
        // through deserialization.
        CStr::from_ptr(value)
    }.to_bytes());
    // SAFETY: Parsing has ended and the original native string is returned unmodified exactly
    // once.
    unsafe { canvas_free_string(value) };
    Ok(result?)
}

fn page_action(input: serde_json::Value) -> bool {
    let input = CString::new(input.to_string()).unwrap();
    // SAFETY: The local CString owns the terminated action JSON until the call returns.
    unsafe { canvas_notebook_page_action(input.as_ptr()) }
}

fn ink(offset: f64) {
    let points = [0., 20., 40.].map(|x| CanvasPointerSample {
        x: 30. + x,
        y: 35. + offset + x,
        pressure: 0.6,
        inclination: 0.,
        azimuth: 0.,
        time_ms: x,
        input_speed: 0.,
        flags: 4,
    });
    let tool = CString::new(canvas_ink::TOOL).unwrap();
    assert!(unsafe {
        // SAFETY: Live tool id and a pointer and length from the same `points` slice.
        canvas_commit_samples(tool.as_ptr(), points.as_ptr(), points.len())
    });
}

#[test]
fn rejected_page_transitions_preserve_live_edits_and_backup_copies_every_page() -> Result<()> {
    struct Scratch(std::path::PathBuf);
    impl Drop for Scratch {
        fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
    }
    let dir = Scratch(std::env::temp_dir().join(format!("canvas-notebook-integrity-{}", std::process::id())));
    std::fs::create_dir(&dir.0)?;
    let first = PageId::FIRST;
    let live_path = dir.0.join("live.canvas");
    let book = Notebook::create(&live_path, PageLayout::default())?;
    let mut invalid = Document::default();
    let layer = invalid.layers()[0].id;
    invalid.insert(layer, "phenix.ink.stroke", u32::MAX, json!({}))?;
    let bad = book.append_page_with_document(first, None, PageLayout::default(), invalid)?.info.id;
    book.switch_page(bad, None, first)?;
    let live = path_string(&live_path);
    assert!(unsafe {
        // SAFETY: The local `live` CString holds the path until copied.
        canvas_open(live.as_ptr())
    });
    ink(0.);
    for op in ["switch", "duplicate"] {
        assert!(!page_action(json!({"action":op,"id":bad.get().to_string()})));
        let catalog = book.catalog()?;
        assert_eq!(catalog.active, first);
        assert_eq!(catalog.pages.len(), 2);
        assert!(book.load_page(first)?.document.objects().is_empty(), "rejection committed the dirty outgoing page");
    }
    let staged = dir.0.join("staged.canvas");
    Notebook::create_with_document(&staged,Default::default(), &book.load_page(bad)?.document)?;
    assert!(!page_action(json!({
        "action":"import_staged", "notebook":live_path, "id":first.get().to_string(), "staged":staged
    })));
    assert_eq!(book.catalog()?.active, first);
    assert_eq!(book.catalog()?.pages.len(), 2);
    assert!(book.load_page(first)?.document.objects().is_empty());
    ink(10.);
    assert!(canvas_undo(), "the rejected transition must leave undo usable");
    assert!(canvas_save());
    let saved = book.load_page(first)?.document;
    assert_eq!(saved.objects().len(), 1);
    assert!(unsafe {
        // SAFETY: The local `live` CString holds the path until copied.
        canvas_open(live.as_ptr())
    });
    assert_eq!(book.active_page()?.document.objects(), saved.objects());
    assert_eq!(book.load_page(bad)?.document.objects()[0].schema, u32::MAX);

    let clean_path = dir.0.join("clean.canvas");
    let clean = Notebook::create(&clean_path, PageLayout::default())?;
    let mut second_doc = Document::default();
    let asset = second_doc.add_asset("application/octet-stream", vec![7, 11, 42])?;
    let layer = second_doc.layers()[0].id;
    second_doc.insert_placed(layer, "example.unknown", 1, json!({"retained":true}), vec![asset], Default::default())?;
    let layout = PageLayout { size: PageSize::iso_a(4, true).unwrap(), ..Default::default() };
    let second = clean.append_page_with_document(first, Some(&saved), layout, second_doc)?.info.id;
    clean.add_saved_destination("Second page", "canvas.page", 1, &json!({"page_id":second.get().to_string()}).to_string())?;
    clean.move_page(second, second, first)?;
    let source = path_string(&clean_path);
    assert!(unsafe {
        // SAFETY: The local `source` CString holds the path until copied.
        canvas_open(source.as_ptr())
    });
    ink(20.);
    let backup_path = dir.0.join("backup.canvas");
    let backup = path_string(&backup_path);
    assert!(unsafe {
        // SAFETY: The local `backup` CString holds the path until copied.
        canvas_export_notebook(backup.as_ptr())
    });
    let copy = Notebook::open(&backup_path)?;
    assert_eq!(copy.catalog()?, clean.catalog()?);
    assert_eq!(copy.active_page()?.info.id, second);
    assert_eq!(copy.active_page()?.document.objects().len(), 2);
    assert_eq!(copy.load_page(first)?.document.objects(), saved.objects());
    assert_eq!(&*copy.load_page(second)?.document.asset(asset).unwrap().bytes, &[7, 11, 42]);
    assert_eq!(copy.saved_destinations()?, clean.saved_destinations()?);
    let bytes = std::fs::read(&backup_path)?;
    assert!(!unsafe {
        // SAFETY: The local `backup` CString holds the path until copied.
        canvas_export_notebook(backup.as_ptr())
    }, "must never overwrite an existing backup");
    assert_eq!(std::fs::read(&backup_path)?, bytes);
    assert!(unsafe {
        // SAFETY: The local `backup` CString holds the path until copied.
        canvas_open(backup.as_ptr())
    });
    // A missing existing file must not be silently recreated from page 1.
    assert!(page_action(json!({"action":"switch","id":first.get().to_string()})));
    let moved = dir.0.join("moved.canvas");
    std::fs::rename(&backup_path, &moved)?;
    assert!(!canvas_save(), "a clean save acknowledged a missing file");
    let missing_copy=dir.0.join("missing-copy.canvas");
    assert!(!unsafe {
        // SAFETY: The temporary path CString lives through the synchronous call, which copies
        // the path.
        canvas_export_notebook(path_string(&missing_copy).as_ptr())
    });
    assert!(!missing_copy.exists(), "a missing clean source cannot be exported");
    // A valid but unrelated notebook now occupies the open editor's path.
    // Its page IDs overlap with the original, so checking IDs alone is insufficient.
    let replacement = Notebook::create(&backup_path, PageLayout::default())?;
    assert!(!canvas_save(), "a clean save acknowledged a different notebook at the same path");
    let wrong_copy = dir.0.join("wrong-copy.canvas");
    assert!(!unsafe {
        // SAFETY: The temporary path CString lives through the synchronous call, which copies
        // the path.
        canvas_export_notebook(path_string(&wrong_copy).as_ptr())
    },
            "a clean export acknowledged a copy of the replacement notebook");
    assert!(!wrong_copy.exists());
    assert_eq!(read_json(canvas_notebook_pages())?["pages"].as_array().unwrap().len(), 2);
    assert_eq!(read_json(unsafe {
        // SAFETY: This declaration matches the linked no-argument export. read_json consumes
        // the owned string.
        canvas_saved_destinations_json()
    })?[0]["label"], "Second page");
    assert!(replacement.saved_destinations()?.is_empty());
    std::fs::remove_file(&backup_path)?;
    ink(40.);
    assert!(!canvas_save());
    assert!(!backup_path.exists(), "must not replace a vanished multipage notebook with one page");
    assert!(!page_action(json!({"action":"append"})));
    assert!(!backup_path.exists());
    std::fs::rename(&moved, &backup_path)?;
    assert!(canvas_save(), "restoring the source must let pending edits save");
    assert_eq!(copy.catalog()?.pages.len(), 2);
    assert_eq!(copy.load_page(first)?.document.objects().len(), 2);

    // A committed peer edit at the same path must also be detected when
    // the local editor is clean. Recovery retains the page we actually saw.
    copy.save_active(first, &Document::default())?;
    assert!(!canvas_save(), "a clean save acknowledged a peer's different revision");
    assert!(!unsafe {
        // SAFETY: The temporary path CString lives through the synchronous call, which copies
        // the path.
        canvas_export_notebook(path_string(&wrong_copy).as_ptr())
    });
    assert!(!wrong_copy.exists());
    let recovery = dir.0.join("recovery.canvas");
    assert!(unsafe {
        // SAFETY: The temporary path CString lives through the synchronous call, which copies
        // the path.
        canvas_recover_notebook(path_string(&recovery).as_ptr())
    });
    let recovered = Notebook::open(recovery)?;
    assert_eq!(recovered.load_page(first)?.document.objects().len(), 2);
    assert_eq!(recovered.load_page(second)?.document, copy.load_page(second)?.document);
    assert!(copy.load_page(first)?.document.objects().is_empty());

    // A fresh tab must not overwrite an independently created notebook.
    let new_path = dir.0.join("fresh.canvas");
    let new = path_string(&new_path);
    assert!(unsafe {
        // SAFETY: The local `new` CString holds the path until copied.
        canvas_open(new.as_ptr())
    });
    ink(70.);
    let rival = Notebook::create(&new_path, layout)?;
    assert!(!canvas_save());
    assert_eq!(rival.active_page()?.info.layout, layout);
    assert!(rival.active_page()?.document.objects().is_empty());
    std::fs::remove_file(&new_path)?;
    assert!(canvas_save());
    assert_eq!(Notebook::open(new_path)?.active_page()?.document.objects().len(), 1);
    Ok(())
}
