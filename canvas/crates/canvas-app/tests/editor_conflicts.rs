use canvas_core::notebook::{Notebook, PageId, PageLayout};
use canvas_core::{Document, Editor, Point, PointerSample, Result};
use serde_json::{json, Value};
use std::ffi::{c_char, c_void, CStr, CString};
use std::path::Path;
use std::process::Command;

extern "C" {
    fn canvas_page_output(id: *const c_char) -> *mut c_void;
    fn canvas_page_output_related(root: *const c_void, id: *const c_char) -> *mut c_void;
    fn canvas_page_output_scene(page: *mut c_void) -> *mut c_void;
    fn canvas_page_output_free(page: *mut c_void);
}
fn open(path: &Path) {
    let c = CString::new(path.to_str().unwrap()).unwrap();
    assert!(unsafe {
        // SAFETY: The local `c` CString holds the path until copied.
        canvas_app::canvas_open(c.as_ptr())
    });
}
fn switch(id: &str) {
    let c = CString::new(json!({"action":"switch","id":id}).to_string()).unwrap();
    assert!(unsafe {
        // SAFETY: The action CString holds the complete terminated JSON through this call.
        canvas_app::canvas_notebook_page_action(c.as_ptr())
    });
}
fn draw(y: f64) {
    let ink = CString::new("phenix.ink.pen").unwrap();
    let p = [1., 5., 19.].map(|x| canvas_app::CanvasPointerSample {
        x,
        y,
        pressure: 0.6,
        inclination: 0.,
        azimuth: 0.,
        time_ms: x,
        input_speed: 0.,
        flags: 4,
    });
    assert!(unsafe {
        // SAFETY: Live tool id and a pointer and length from the same `p` slice.
        canvas_app::canvas_commit_samples(ink.as_ptr(), p.as_ptr(), p.len())
    });
}
fn write_in_peer(mode: &str, path: &Path) {
    let status = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "competing_edits_and_export_revision"])
        .env("CANVAS_CONFLICT_PEER", mode)
        .env("CANVAS_CONFLICT_PATH", path)
        .status()
        .unwrap();
    assert!(status.success());
}
fn ink_doc() -> Result<Document> {
    let mut e = Editor::new(Document::default(), canvas_standard::contributions()?)?;
    let points = [
        PointerSample::new(Point::new(0., 2.), 0.5),
        PointerSample::new(Point::new(20., 2.), 0.7),
    ];
    e.apply_gesture("phenix.ink.pen", 0, &points)?;
    Ok(e.document().clone())
}
fn scene_objects(handle: *mut c_void) -> usize {
    assert!(!handle.is_null());
    // SAFETY: Only live, exclusively owned page handles reach this helper. The scene owns the
    // metadata until we parse it and free the packet once.
    unsafe {
        let packet = canvas_page_output_scene(handle).cast::<canvas_app::CanvasGeometryPacket>();
        assert!(!packet.is_null());
        let meta = canvas_app::canvas_geometry_metadata(packet);
        let value: Value = serde_json::from_slice(CStr::from_ptr(meta).to_bytes()).unwrap();
        let n = value["groups"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|g| g["object"].is_number())
            .count();
        canvas_app::canvas_geometry_free(packet);
        n
    }
}

fn recover(path: &Path) {
    let name = CString::new(path.to_str().unwrap()).unwrap();
    assert!(unsafe {
        // SAFETY: The local `name` CString holds the path until copied.
        canvas_app::canvas_recover_notebook(name.as_ptr())
    });
}

fn export_counts() -> Option<(usize, usize)> {
    // SAFETY: The page ids are C literals. The root stays live for sibling creation and each
    // snapshot is read before its single release.
    unsafe {
        let root = canvas_page_output(c"1".as_ptr());
        if root.is_null() {
            return None;
        }
        let sibling = canvas_page_output_related(root, c"2".as_ptr());
        let counts = (scene_objects(root), scene_objects(sibling));
        canvas_page_output_free(sibling);
        canvas_page_output_free(root);
        Some(counts)
    }
}

#[test]
fn competing_edits_and_export_revision() -> Result<()> {
    if let Some(mode) = std::env::var_os("CANVAS_CONFLICT_PEER") {
        let path = std::env::var_os("CANVAS_CONFLICT_PATH").unwrap();
        open(Path::new(&path));
        if mode == "recover-deleted" {
            // Isolate this dirty editor from the parent's unresolved save conflict.
            draw(210.);
            write_in_peer("delete", Path::new(&path));
            assert!(!canvas_app::canvas_save());
            let destination = Path::new(&path).with_file_name("recovered-deleted-page.canvas");
            recover(&destination);
            return Ok(());
        }
        if mode == "delete" {
            let action = CString::new(json!({"action":"delete_pages","ids":["1"]}).to_string())?;
            assert!(unsafe {
                // SAFETY: The action CString is valid throughout the call.
                canvas_app::canvas_notebook_page_action(action.as_ptr())
            });
            return Ok(());
        }
        if mode == "both" {
            draw(125.);
            assert!(canvas_app::canvas_save());
        }
        if mode == "both" || mode == "inactive" {
            switch("2");
        }
        draw(180.);
        draw(185.);
        assert!(canvas_app::canvas_save());
        if mode == "both" || mode == "inactive" {
            switch("1");
        }
        return Ok(());
    }

    struct Scratch(std::path::PathBuf);
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let dir =
        Scratch(std::env::temp_dir().join(format!("canvas-peer-edits-{}", std::process::id())));
    std::fs::create_dir(&dir.0)?;
    let file = dir.0.join("original.canvas");
    let book = Notebook::create(&file, PageLayout::default())?;
    let template = ink_doc()?;
    let first = PageId::FIRST;
    let second = book
        .append_page_with_document(
            first,
            Some(&template),
            PageLayout::default(),
            template.clone(),
        )?
        .info
        .id;
    book.switch_page(second, None, first)?;
    open(&file);
    // SAFETY: Both child snapshots borrow a live root during creation. We read them serially
    // and free each handle once after use.
    unsafe {
        let root = canvas_page_output(c"1".as_ptr());
        let before = canvas_page_output_related(root, c"2".as_ptr());
        let after = canvas_page_output_related(root, c"2".as_ptr());
        assert_eq!(scene_objects(before), 1);
        write_in_peer("inactive", &file);
        assert_eq!(scene_objects(after), 1);
        assert_eq!(scene_objects(before), 1);
        for child in [before, after, root] {
            canvas_page_output_free(child);
        }
    }
    assert_eq!(book.load_page(second)?.document.objects().len(), 3);
    open(&file);
    // This peer finishes *before* a new job pins its read revision. A job
    // using the old active page and new sibling would never have existed.
    write_in_peer("both", &file);
    assert_eq!(export_counts(), None, "accepted an export mixing revisions");
    open(&file);
    assert_eq!(export_counts(), Some((2, 5)));
    draw(150.);
    write_in_peer("active", &file);
    assert!(!canvas_app::canvas_save());
    assert_eq!(book.load_page(first)?.document.objects().len(), 4);
    let verify_copy = |name| -> Result<()> {
        let copy = dir.0.join(name);
        recover(&copy);
        let saved = Notebook::open(copy)?;
        assert_eq!(saved.load_page(first)?.document.objects().len(), 3);
        assert_eq!(saved.load_page(second)?.document.objects().len(), 5);
        Ok(())
    };
    verify_copy("recovered.canvas")?;
    std::fs::rename(&file, dir.0.join("moved.canvas"))?;
    let replacement = Notebook::create(&file, PageLayout::default())?;
    assert!(!canvas_app::canvas_save());
    assert!(replacement.load_page(first)?.document.objects().is_empty());
    verify_copy("recovered-after-replacement.canvas")?;

    let deleted = dir.0.join("recovered-after-replacement.canvas");
    write_in_peer("recover-deleted", &deleted);
    let destination = dir.0.join("recovered-deleted-page.canvas");
    let saved = Notebook::open(destination)?;
    assert_eq!(saved.catalog()?.active, first);
    assert_eq!(saved.active_page()?.document.objects().len(), 4);
    assert_eq!(saved.load_page(second)?.document.objects().len(), 5);
    assert!(Notebook::open(deleted)?.load_page(first).is_err());
    Ok(())
}
