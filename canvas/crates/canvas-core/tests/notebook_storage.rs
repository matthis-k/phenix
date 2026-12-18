use canvas_core::{
    load,
    notebook::{Notebook, PageId, PageLayout, PagePaper, PageSize},
    paper::{PaperGrid, PaperPattern, PaperSnap},
    save, Document, Result,
};
use rusqlite::Connection;
use std::{
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};

struct Case(PathBuf);
impl Case {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "phenix-notebook-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
        ));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn file(&self) -> PathBuf {
        self.0.join("notebook.canvas")
    }
}
impl Drop for Case {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn layout(size: PageSize, pattern: PaperPattern, snap: PaperSnap) -> PageLayout {
    PageLayout {
        size,
        paper: PagePaper::new(PaperGrid::from_pattern(pattern, 24., 48.).unwrap(), snap),
    }
}

fn artwork(name: &str, data: u8) -> Document {
    let mut doc = Document::default();
    let layer = doc.add_background_layer(name).unwrap();
    // Same local asset ID on independently edited pages, different bytes.
    let asset = doc
        .add_asset("application/octet-stream", vec![data])
        .unwrap();
    assert_eq!(asset, 2);
    // Persist opaque content even with no provider for this test object.
    doc.insert_with_resources(
        layer,
        "test.opaque",
        7,
        serde_json::json!({"page": data}),
        vec![asset],
    )
    .unwrap();
    doc
}

#[test]
fn editor_exports_pin_wal_assets_and_refuse_a_new_job_after_a_peer_commit() -> Result<()> {
    let case = Case::new();
    let path = case.file();
    let writer = Notebook::create(&path, PageLayout::default())?;
    let wal = Connection::open(&path)?;
    let mode: String = wal.query_row("PRAGMA journal_mode=WAL", [], |row| row.get(0))?;
    assert_eq!(mode, "wal");
    let original = artwork("original", 10);
    writer.save_active(PageId::FIRST, &original)?;
    let (editor, _) = Notebook::open_editor(&path)?;
    let mut previous = editor.read_snapshot()?;
    let changed = artwork("peer", 20);
    writer.save_active(PageId::FIRST, &changed)?;
    assert_eq!(previous.page(PageId::FIRST)?.document, original);
    assert!(editor.read_snapshot().is_err());
    assert!(editor.verify_editor_revision().is_err());
    let refused = case.0.join("refused.canvas");
    assert!(editor.snapshot_to(&refused).is_err());
    assert!(!refused.exists());
    let (reopened, _) = Notebook::open_editor(&path)?;
    assert_eq!(reopened.read_snapshot()?.page(PageId::FIRST)?.document, changed);
    Ok(())
}

#[test]
fn notebook_snapshot_copies_committed_wal_and_stays_independently_editable() {
    let case = Case::new();
    let src = case.file();
    let dst = case.0.join("portable.canvas");
    let a4 = layout(PageSize::iso_a(4, false).unwrap(), PaperPattern::Ruled, PaperSnap::Lines);
    let a2 = layout(PageSize::iso_a(2, true).unwrap(), PaperPattern::Grid, PaperSnap::Both);
    let book = Notebook::create(&src, a4).unwrap();
    // Keep an independent handle alive to prevent close from checkpointing
    // the WAL. A plain file copy would not pick up these later pages.
    let wal = Connection::open(&src).unwrap();
    let mode: String = wal.query_row("PRAGMA journal_mode=WAL", [], |r| r.get(0)).unwrap();
    assert_eq!(mode, "wal");
    let doc1 = artwork("A4", 1);
    let doc2 = artwork("Infinite", 2);
    let doc3 = artwork("A2", 3);
    let first = PageId::FIRST;
    let second = book.append_page(first, Some(&doc1), PageLayout::default()).unwrap().info.id;
    let third = book.append_page(second, Some(&doc2), a2).unwrap().info.id;
    book.save_active(third, &doc3).unwrap();
    book.snapshot_to(&dst).unwrap();
    let copy = Notebook::open(&dst).unwrap();
    let catalog = copy.catalog().unwrap();
    assert_eq!(catalog.active, third);
    assert_eq!(
        catalog.pages.iter().map(|p| p.layout).collect::<Vec<_>>(),
        [a4, PageLayout::default(), a2],
    );
    for (id, doc) in [(first, doc1), (second, doc2), (third, doc3.clone())] {
        assert_eq!(copy.load_page(id).unwrap().document, doc);
    }
    assert!(!case.0.join("portable.canvas-wal").exists());
    assert!(!case.0.join("portable.canvas-shm").exists());
    let changed = artwork("Editable copy", 8);
    copy.save_active(third, &changed).unwrap();
    assert_eq!(copy.active_page().unwrap().document, changed);
    assert_eq!(book.active_page().unwrap().document, doc3);
    assert!(book.snapshot_to(&dst).is_err());
    assert!(book.snapshot_to(&src).is_err());
    assert_eq!(copy.active_page().unwrap().document, changed);
}

#[test]
fn snapshot_preserves_legacy_document_without_promoting_it() {
    let case = Case::new();
    let original = artwork("Legacy", 7);
    save(case.file(), &original).unwrap();
    let dst = case.0.join("legacy-copy.canvas");
    Notebook::open(case.file()).unwrap().snapshot_to(&dst).unwrap();
    assert_eq!(load(&dst).unwrap(), original);
    assert_eq!(Notebook::open(&dst).unwrap().catalog().unwrap().pages.len(), 1);
}

#[test]
fn mixed_pages_keep_order_layout_content_assets_and_active_page() {
    let case = Case::new();
    let a4 = layout(
        PageSize::iso_a(4, false).unwrap(),
        PaperPattern::Grid,
        PaperSnap::Both,
    );
    assert_eq!(
        a4.size,
        PageSize::Fixed {
            width_mm: 210.,
            height_mm: 297.
        }
    );
    let infinite = layout(PageSize::Infinite, PaperPattern::Dots, PaperSnap::Both);
    assert_eq!(infinite.paper.snap(), PaperSnap::Points);
    let a2 = layout(
        PageSize::iso_a(2, true).unwrap(),
        PaperPattern::Ruled,
        PaperSnap::Lines,
    );
    assert_eq!(
        a2.size,
        PageSize::Fixed {
            width_mm: 594.,
            height_mm: 420.
        }
    );
    let doc1 = artwork("first", 1);
    let doc2 = artwork("second", 2);
    let doc3 = artwork("third", 3);
    let book = Notebook::create(case.file(), a4).unwrap();
    let first = book.active_page().unwrap().info.id;
    let second = book
        .append_page(first, Some(&doc1), infinite)
        .unwrap()
        .info
        .id;
    let third = book.append_page(second, Some(&doc2), a2).unwrap().info.id;
    book.save_active(third, &doc3).unwrap();
    let reopened = Notebook::open(case.file()).unwrap();
    let catalog = reopened.catalog().unwrap();
    assert_eq!(catalog.active, third);
    assert_eq!(
        catalog
            .pages
            .iter()
            .map(|p| (p.id, p.layout))
            .collect::<Vec<_>>(),
        [(first, a4), (second, infinite), (third, a2)]
    );
    assert_eq!(catalog.pages[0].layout.paper.grid().spacing(), [24., 48.]);
    for (id, doc) in [(first, doc1), (second, doc2), (third, doc3)] {
        assert_eq!(reopened.load_page(id).unwrap().document, doc);
    }
    let custom = layout(
        PageSize::Fixed {
            width_mm: 123.45,
            height_mm: 677.8,
        },
        PaperPattern::Hex,
        PaperSnap::Both,
    );
    reopened.set_active_layout(third, custom).unwrap();
    assert_eq!(
        Notebook::open(case.file())
            .unwrap()
            .active_page()
            .unwrap()
            .info
            .layout,
        custom
    );
    assert!(reopened.save_active(first, &Document::default()).is_err());
    assert!(Notebook::create(case.file(), a4).is_err());
}

#[test]
fn legacy_read_and_plain_save_keep_format_then_upgrade_preserves_artwork() {
    let case = Case::new();
    let original = artwork("legacy", 7);
    save(case.file(), &original).unwrap();
    let original_bytes = std::fs::read(case.file()).unwrap();
    let book = Notebook::open(case.file()).unwrap();
    let first = book.active_page().unwrap();
    assert_eq!(first.info.id, PageId::FIRST);
    assert_eq!(first.info.layout, PageLayout::default());
    assert_eq!(first.document, original);
    assert_eq!(book.catalog().unwrap().pages, [first.info]);
    assert_eq!(std::fs::read(case.file()).unwrap(), original_bytes);
    let edited = artwork("edited legacy", 9);
    book.save_active(first.info.id, &edited).unwrap();
    assert_eq!(load(case.file()).unwrap(), edited);

    let new = book
        .append_page(first.info.id, None, PageLayout::default())
        .unwrap()
        .info
        .id;
    let file_after_upgrade = std::fs::read(case.file()).unwrap();
    assert!(load(case.file()).is_err());
    assert!(save(case.file(), &Document::default()).is_err());
    assert_eq!(std::fs::read(case.file()).unwrap(), file_after_upgrade);
    let book = Notebook::open(case.file()).unwrap();
    assert_eq!(book.active_page().unwrap().info.id, new);
    assert_eq!(book.load_page(first.info.id).unwrap().document, edited);
}

#[test]
fn failed_switch_rolls_back_outgoing_edits_and_reads_only_target_artwork() {
    let case = Case::new();
    let book = Notebook::create(case.file(), PageLayout::default()).unwrap();
    let first = book.active_page().unwrap().info.id;
    let original = artwork("original", 4);
    let target = book
        .append_page(first, Some(&original), PageLayout::default())
        .unwrap()
        .info
        .id;
    book.switch_page(target, None, first).unwrap();
    let db = Connection::open(case.file()).unwrap();
    db.execute(
        "UPDATE notebook_page SET payload=X'00' WHERE id=?1",
        [target.get()],
    )
    .unwrap();
    assert_eq!(book.catalog().unwrap().pages.len(), 2);
    assert!(book
        .switch_page(first, Some(&artwork("unsaved", 6)), target)
        .is_err());
    let active = Notebook::open(case.file()).unwrap().active_page().unwrap();
    assert_eq!(active.info.id, first);
    assert_eq!(active.document, original);
}

#[test]
fn failed_upgrade_leaves_legacy_file_and_assets_intact() {
    let case = Case::new();
    let original = artwork("original", 4);
    save(case.file(), &original).unwrap();
    let db = Connection::open(case.file()).unwrap();
    db.execute_batch(
        "CREATE TRIGGER reject_upgrade BEFORE UPDATE OF version ON document
          WHEN NEW.version=3 BEGIN SELECT RAISE(ABORT,'test rollback'); END;",
    )
    .unwrap();
    let before = std::fs::read(case.file()).unwrap();
    let book = Notebook::open(case.file()).unwrap();
    assert!(book
        .append_page(
            PageId::FIRST,
            Some(&artwork("unsaved", 6)),
            PageLayout::default()
        )
        .is_err());
    assert_eq!(std::fs::read(case.file()).unwrap(), before);
    assert_eq!(load(case.file()).unwrap(), original);
    let tables: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM sqlite_schema WHERE name LIKE 'notebook%'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(tables, 0);
}

#[test]
fn initialized_page_assets_and_duplicate_survive_reordering() {
    let case = Case::new();
    let a4 = layout(PageSize::iso_a(4, false).unwrap(), PaperPattern::Ruled, PaperSnap::Lines);
    let book = Notebook::create(case.file(), a4).unwrap();
    let first = PageId::FIRST;
    let original = artwork("different page asset", 9);
    let second = book.append_page_with_document(first, None, a4, original.clone()).unwrap().info.id;
    assert_eq!(book.load_page(second).unwrap().document, original);
    let unsaved = artwork("newest active artwork", 8);
    let duplicate = book.duplicate_page(second, Some(&unsaved), second).unwrap();
    assert_eq!(duplicate.document, unsaved);
    assert_eq!(duplicate.info.layout, a4);
    let copy = duplicate.info.id;
    assert_ne!(copy, second);
    let inserted = book.insert_page_after(copy, None, Some(first), PageLayout::default(), Document::default()).unwrap().info.id;
    let ids = |book: &Notebook| book.catalog().unwrap().pages.into_iter().map(|p| p.id).collect::<Vec<_>>();
    assert_eq!(ids(&book), [first, inserted, second, copy]);
    assert!(book.move_page(copy, first, second).is_err(), "stale active ID must fail");
    book.move_page(inserted, copy, first).unwrap();
    book.move_page(inserted, copy, second).unwrap();
    let tail = book.append_page(inserted, None, a4).unwrap().info.id;
    let reopened = Notebook::open(case.file()).unwrap();
    assert_eq!(reopened.catalog().unwrap().active, tail);
    assert_eq!(ids(&reopened), [first, inserted, second, copy, tail]);
    assert_eq!(reopened.load_page(copy).unwrap().document, unsaved);
    let copy_edit = artwork("not shared with original", 7);
    reopened.switch_page(tail, None, copy).unwrap();
    reopened.save_active(copy, &copy_edit).unwrap();
    assert_eq!(reopened.load_page(second).unwrap().document, unsaved);
}

#[test]
fn bad_insert_anchor_or_duplicate_rolls_back_dirty_active_edits() {
    let case = Case::new();
    let book = Notebook::create(case.file(), PageLayout::default()).unwrap();
    let original = artwork("original", 1);
    let new = artwork("unsaved", 2);
    let active = PageId::FIRST;
    let missing = PageId::new(72).unwrap();
    book.save_active(active, &original).unwrap();
    assert!(book.insert_page_after(active, Some(&new), Some(missing), PageLayout::default(), new.clone()).is_err());
    assert!(book.duplicate_page(active, Some(&new), missing).is_err());
    assert_eq!(book.active_page().unwrap().document, original);
    assert_eq!(book.catalog().unwrap().pages.len(), 1);
}

#[test]
fn staged_insert_keeps_order_and_assets_and_rolls_back_on_late_failure() {
    let source_case = Case::new();
    let target_case = Case::new();
    let source = Notebook::create(source_case.file(), PageLayout::default()).unwrap();
    let target = Notebook::create(target_case.file(), PageLayout::default()).unwrap();
    let before = artwork("saved first", 11);
    let outgoing = artwork("unsaved first", 12);
    let last = artwork("existing second", 22);
    target.save_active(PageId::FIRST, &before).unwrap();
    let last_id = target.append_page_with_document(PageId::FIRST, None, PageLayout::default(), last).unwrap().info.id;
    target.switch_page(last_id, None, PageId::FIRST).unwrap();

    source.save_active(PageId::FIRST, &artwork("import one", 51)).unwrap();
    let size = PageSize::iso_a(3, true).unwrap();
    let staged_last = source.append_page_with_document(PageId::FIRST, None,
        PageLayout { size, ..PageLayout::default() }, artwork("import two", 52)).unwrap().info.id;
    let db = Connection::open(source_case.file()).unwrap();
    db.execute("UPDATE notebook_page SET payload=X'00' WHERE id=?1", [staged_last.get()]).unwrap();
    assert!(target.insert_staged_pages(PageId::FIRST, Some(&outgoing), &source).is_err());
    let after_error = target.catalog().unwrap();
    assert_eq!(after_error.active, PageId::FIRST);
    assert_eq!(after_error.pages.len(), 2);
    assert_eq!(target.active_page().unwrap().document.asset(2).unwrap().bytes.as_ref(), &[11]);
    assert!(target.insert_staged_pages(last_id, Some(&outgoing), &source).is_err());

    let db = Connection::open(source_case.file()).unwrap();
    db.execute("UPDATE notebook_page SET payload=?1 WHERE id=?2",
        rusqlite::params![serde_json::to_vec(&artwork("import two", 52)).unwrap(), staged_last.get()]).unwrap();
    let imported = target.insert_staged_pages(PageId::FIRST, Some(&outgoing), &source).unwrap();
    let catalog = target.catalog().unwrap();
    assert_eq!(catalog.active, imported.info.id);
    assert_eq!(catalog.pages.iter().map(|p| p.id.get()).collect::<Vec<_>>(), vec![1,3,4,2]);
    assert_eq!(catalog.pages[2].layout.size, size);
    for (page, data) in catalog.pages.into_iter().zip([12,51,52,22]) {
        assert_eq!(target.load_page(page.id).unwrap().document.asset(2).unwrap().bytes.as_ref(), &[data]);
    }
}

#[test]
fn single_and_multi_page_writers_share_the_readable_payload_boundary() -> Result<()> {
    use serde_json::Value;
    let dir = Case::new();
    const LIMIT: usize = 64 * 1024 * 1024;
    let single = dir.0.join("single.canvas");
    let missing = dir.0.join("new.canvas");
    let multi = Notebook::create(dir.0.join("multi.canvas"), PageLayout::default())?;
    let mut doc = Document::default();
    let layer = doc.layers()[0].id;
    let object = doc.insert(layer, "example.unknown", 1, Value::String(String::new()))?;
    let overhead = serde_json::to_vec(&doc)?.len();
    for size in [LIMIT - 1, LIMIT, LIMIT + 1] {
        doc.set_payload(object, Value::String("x".repeat(size - overhead)))?;
        let single_result = canvas_core::save(&single, &doc);
        let multi_result = multi.save_active(PageId::FIRST, &doc);
        if size <= LIMIT {
            single_result?;
            multi_result?;
        } else {
            assert!(single_result.unwrap_err().to_string().contains("document payload exceeds limit"));
            assert!(multi_result.unwrap_err().to_string().contains("document payload exceeds limit"));
            assert!(canvas_core::save(&missing, &doc).is_err());
            assert!(!missing.exists(), "oversized first save must not strand an empty SQLite file");
        }
        let expected = size.min(LIMIT) - overhead;
        let restored = canvas_core::load(&single)?;
        assert_eq!(restored.objects()[0].payload.as_str().unwrap().len(), expected);
        drop(restored);
        let restored = multi.active_page()?;
        assert_eq!(restored.document.objects()[0].payload.as_str().unwrap().len(), expected);
    }
    Ok(())
}

#[test]
fn export_refuses_a_corrupt_inactive_page_without_leaving_a_copy() -> Result<()> {
    let case = Case::new();
    let source = case.file();
    let book = Notebook::create(&source, PageLayout::default())?;
    let first = PageId::FIRST;
    let second = book.append_page(first, None, PageLayout::default())?.info.id;
    book.switch_page(second, None, first)?;
    let db = Connection::open(&source)?;
    db.execute("UPDATE notebook_page SET payload=X'00' WHERE id=?1", [second.get()])?;
    drop(db);
    let original = std::fs::read(&source)?;
    assert_eq!(book.active_page()?.info.id, first);
    assert!(book.validate_pages().is_err());
    let copy = case.0.join("invalid-copy.canvas");
    assert!(book.snapshot_to(&copy).is_err());
    assert!(!copy.exists());
    assert_eq!(std::fs::read(&source)?, original);
    Ok(())
}

#[test]
fn interrupted_page_save_keeps_previous_payload_assets_and_active_page() -> Result<()> {
    let case = Case::new();
    let source = case.file();
    let book = Notebook::create(&source, PageLayout::default())?;
    let first = PageId::FIRST;
    let before = artwork("Saved", 42);
    let next = book.append_page(first, Some(&before), PageLayout::default())?.info.id;
    book.switch_page(next, None, first)?;
    let outgoing = Document::default();
    let db = Connection::open(&source)?;
    // The payload update succeeds first. Fail later when removing the
    // old asset to prove that the *whole* transition rolls back.
    db.execute_batch("CREATE TRIGGER interrupt_save BEFORE DELETE ON notebook_asset
        BEGIN SELECT RAISE(ABORT, 'simulated disk write failure'); END;")?;
    assert!(book.switch_page(first, Some(&outgoing), next).is_err());
    let active = book.active_page()?;
    assert_eq!(active.info.id, first);
    assert_eq!(active.document, before);
    db.execute_batch("DROP TRIGGER interrupt_save")?;
    drop(db);
    assert_eq!(book.switch_page(first, Some(&outgoing), next)?.info.id, next);
    let reopened=Notebook::open(&source)?;
    assert_eq!(reopened.active_page()?.info.id, next);
    assert_eq!(reopened.load_page(first)?.document, outgoing);
    Ok(())
}

#[test]
fn resources_are_notebook_wide_portable_and_separate_from_pages() -> Result<()> {
    let source = Case::new();
    let dest = Case::new();
    let book = Notebook::create(source.file(), PageLayout::default())?;
    assert!(book.resources()?.is_empty());
    let first = book.add_resource("Plan.pdf", "application/pdf", "", b"example document")?;
    let same = book.add_resource("Another name.pdf", "application/pdf", "", b"example document")?;
    let link = book.add_resource("Example", "text/uri-list", "https://example.com/image.png", &[])?;
    assert_eq!(same, first);
    assert_ne!(first, link);
    assert!(book.add_resource("", "image/png", "", b"data").is_err());
    assert!(book.add_resource("Two sources", "image/png", "https://example.com", b"data").is_err());
    assert!(book.resource_bytes(link).is_err());
    assert!(book.active_page()?.document.objects().is_empty());
    book.snapshot_to(dest.file())?;
    book.remove_resource(first)?;
    drop(book);
    let restored = Notebook::open(dest.file())?;
    let entries = restored.resources()?;
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].url, "https://example.com/image.png");
    assert_eq!(entries[1].name, "Plan.pdf");
    assert_eq!(restored.resource_bytes(first)?, b"example document");
    Ok(())
}
