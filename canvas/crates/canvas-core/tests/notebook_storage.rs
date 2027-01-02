use canvas_core::{
    notebook::{Notebook, NotebookLabel, PageId, PageLayout, PagePaper, PageSize},
    paper::{PaperGrid, PaperPattern, PaperSnap},
    Document, Result,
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
        "UPDATE page SET data='damaged' WHERE id=?1",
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
    db.execute("UPDATE page SET data='damaged' WHERE id=?1", [staged_last.get()]).unwrap();
    assert!(target.insert_staged_pages(PageId::FIRST, Some(&outgoing), &source).is_err());
    let after_error = target.catalog().unwrap();
    assert_eq!(after_error.active, PageId::FIRST);
    assert_eq!(after_error.pages.len(), 2);
    assert_eq!(target.active_page().unwrap().document.asset(2).unwrap().bytes.as_ref(), &[11]);
    assert!(target.insert_staged_pages(last_id, Some(&outgoing), &source).is_err());

    source.save_active(staged_last, &artwork("import two", 52)).unwrap();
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
fn export_refuses_a_corrupt_inactive_page_without_leaving_a_copy() -> Result<()> {
    let case = Case::new();
    let source = case.file();
    let book = Notebook::create(&source, PageLayout::default())?;
    let first = PageId::FIRST;
    let second = book.append_page(first, None, PageLayout::default())?.info.id;
    book.switch_page(second, None, first)?;
    let db = Connection::open(&source)?;
    db.execute("UPDATE page SET data='damaged' WHERE id=?1", [second.get()])?;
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
    db.execute_batch("CREATE TRIGGER interrupt_save BEFORE DELETE ON asset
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

#[test]
fn a_file_of_another_format_is_refused_and_left_alone() -> Result<()> {
    let case = Case::new();
    let old = case.0.join("old.canvas");
    let db = Connection::open(&old)?;
    db.execute_batch("CREATE TABLE document (id INTEGER PRIMARY KEY, version INTEGER, payload BLOB);
        INSERT INTO document VALUES (1,3,X'7B7D');")?;
    drop(db);
    let text = case.0.join("text.canvas");
    std::fs::write(&text, "not a database, but long enough to have a header".repeat(20))?;
    let empty = case.0.join("empty.canvas");
    std::fs::write(&empty, "")?;
    let newer = case.0.join("newer.canvas");
    Notebook::create(&newer, PageLayout::default())?;
    Connection::open(&newer)?.pragma_update(None, "user_version", 99)?;
    for (path, reason) in [(&old, "older version"), (&text, "not a Canvas notebook"),
        (&empty, "not a Canvas notebook"), (&newer, "newer version")] {
        let before = std::fs::read(path)?;
        let label = NotebookLabel::new("")?;
        for error in [
            Notebook::open(path).unwrap_err(),
            Notebook::open_editor(path).unwrap_err(),
        ] {
            assert!(error.to_string().contains(reason), "{error}");
        }
        assert!(Notebook::create(path, PageLayout::default()).is_err());
        assert!(Notebook::first_editor_save(path, &label, &Document::default()).is_err());
        assert_eq!(std::fs::read(path)?, before);
    }
    Ok(())
}

/// Counts the rows that a write touches, by table.
struct Watched(Connection);
impl Watched {
    fn new(path: &std::path::Path) -> Result<Self> {
        let db = Connection::open(path)?;
        db.execute_batch("CREATE TABLE seen (what TEXT)")?;
        for table in ["object", "content", "asset"] {
            for (event, row) in [("INSERT", "NEW"), ("UPDATE", "NEW"), ("DELETE", "OLD")] {
                db.execute_batch(&format!("CREATE TRIGGER watch_{table}_{event} AFTER {event} ON {table}
                    BEGIN INSERT INTO seen VALUES ('{event} {table} ' || {row}.id); END;"))?;
            }
        }
        Ok(Self(db))
    }
    fn take(&self) -> Result<Vec<String>> {
        let rows = self.0.prepare("SELECT what FROM seen ORDER BY rowid")?
            .query_map([], |row| row.get(0))?.collect::<rusqlite::Result<_>>()?;
        self.0.execute("DELETE FROM seen", [])?;
        Ok(rows)
    }
}

#[test]
fn a_save_writes_only_what_changed() -> Result<()> {
    let case = Case::new();
    let path = case.file();
    let mut document = artwork("page", 1);
    let layer = document.layers()[0].id;
    let book = Notebook::create_with_document(&path, PageLayout::default(), &document)?;
    let first = document.objects()[0].id;
    let watched = Watched::new(&path)?;
    // The same rows, whether the notebook knows what it saved last or not.
    for open in [true, false] {
        let editor = || -> Result<Notebook> {
            Ok(if open { Notebook::open_editor(&path)?.0 } else { book.clone() })
        };
        editor()?.save_active(PageId::FIRST, &document)?;
        assert!(watched.take()?.is_empty());
        let added = document.insert(layer, "test.opaque", 1, serde_json::json!({"new": open}))?;
        editor()?.save_active(PageId::FIRST, &document)?;
        assert_eq!(watched.take()?, [format!("INSERT object {added}")]);
        document.set_payload(first, serde_json::json!({"edited": open}))?;
        editor()?.save_active(PageId::FIRST, &document)?;
        assert_eq!(watched.take()?, [format!("UPDATE object {first}")]);
        document.remove(added)?;
        editor()?.save_active(PageId::FIRST, &document)?;
        assert_eq!(watched.take()?, [format!("DELETE object {added}")]);
        assert_eq!(book.active_page()?.document, document);
    }
    Ok(())
}

#[test]
fn a_failed_save_can_be_repeated() -> Result<()> {
    let case = Case::new();
    let path = case.file();
    let mut document = artwork("page", 1);
    let layer = document.layers()[0].id;
    Notebook::create_with_document(&path, PageLayout::default(), &document)?;
    let db = Connection::open(&path)?;
    db.execute_batch("CREATE TRIGGER refuse BEFORE INSERT ON object WHEN NEW.type='test.last'
        BEGIN SELECT RAISE(ABORT,'simulated disk write failure'); END;")?;
    let (editor, _) = Notebook::open_editor(&path)?;
    document.insert(layer, "test.middle", 1, serde_json::Value::Null)?;
    let last = document.insert(layer, "test.last", 1, serde_json::Value::Null)?;
    assert!(editor.save_active(PageId::FIRST, &document).is_err());
    document.remove(last)?;
    editor.save_active(PageId::FIRST, &document)?;
    assert_eq!(Notebook::open(&path)?.active_page()?.document, document);
    Ok(())
}

#[test]
fn an_object_of_a_missing_plugin_is_kept_as_it_is() -> Result<()> {
    let case = Case::new();
    let path = case.file();
    let mut document = artwork("page", 1);
    let layer = document.layers()[0].id;
    Notebook::create_with_document(&path, PageLayout::default(), &document)?;
    let unknown = document.objects()[0].id;
    let db = Connection::open(&path)?;
    let row = || -> Result<(String, u32, String)> {
        Ok(db.query_row("SELECT type,version,data FROM object WHERE id=?1", [unknown],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?)
    };
    // A field that this version does not know.
    db.execute("UPDATE object SET data=json_insert(data,'$.later','kept') WHERE id=?1", [unknown])?;
    let before = row()?;
    assert_eq!((before.0.as_str(), before.1), ("test.opaque", 7));
    let (editor, page) = Notebook::open_editor(&path)?;
    let mut document = page.document;
    document.insert(layer, "test.other", 1, serde_json::Value::Null)?;
    editor.save_active(PageId::FIRST, &document)?;
    assert_eq!(row()?, before);
    Ok(())
}

#[test]
fn titles_and_bookmarks_travel_and_a_copy_is_another_notebook() -> Result<()> {
    let case = Case::new();
    let book = Notebook::create(case.file(), PageLayout::default())?;
    let first = PageId::FIRST;
    let second = book.append_page(first, None, PageLayout::default())?.info.id;
    book.rename("  Field notes ")?;
    book.rename_page(second, "Roots")?;
    book.bookmark_page(second, true)?;
    book.move_page(second, second, first)?;
    assert!(book.rename("two\nlines").is_err());
    assert!(book.rename_page(PageId::new(9).unwrap(), "missing").is_err());
    let copy = case.0.join("copy.canvas");
    book.snapshot_to(&copy)?;
    let copy = Notebook::open(&copy)?;
    let pages = copy.catalog()?.pages;
    assert_eq!(pages.iter().map(|page| (page.id, page.title.as_str(), page.bookmarked)).collect::<Vec<_>>(),
        [(second, "Roots", true), (first, "", false)]);
    let (original, copied) = (book.label()?, copy.label()?);
    assert_eq!((original.title.as_str(), original.id.len()), ("Field notes", 32));
    assert_eq!(copied.title, original.title);
    assert_ne!(copied.id, original.id);
    assert_eq!(Notebook::open(case.file())?.label()?, original);
    Ok(())
}

#[test]
fn equal_files_are_stored_once() -> Result<()> {
    let case = Case::new();
    let book = Notebook::create_with_document(case.file(), PageLayout::default(), &artwork("one", 5))?;
    let copy = book.duplicate_page(PageId::FIRST, None, PageId::FIRST)?.info.id;
    let resource = book.add_resource("same", "image/png", "", &[5])?;
    let db = Connection::open(case.file())?;
    let stored = || -> Result<i64> { Ok(db.query_row("SELECT COUNT(*) FROM content", [], |row| row.get(0))?) };
    assert_eq!(stored()?, 1);
    book.save_active(copy, &Document::default())?;
    book.remove_resource(resource)?;
    assert_eq!(stored()?, 1, "the first page still uses it");
    book.switch_page(copy, None, PageId::FIRST)?;
    book.save_active(PageId::FIRST, &Document::default())?;
    assert_eq!(stored()?, 0);
    Ok(())
}

#[test]
fn visibility_selection_and_delete_are_atomic_and_keep_one_visible_page() -> Result<()> {
    let case = Case::new();
    let book = Notebook::create(case.file(), PageLayout::default())?;
    let first = PageId::FIRST;
    let second = book.append_page(first, None, PageLayout::default())?.info.id;
    let third = book.append_page(second, None, PageLayout::default())?.info.id;
    book.switch_page(third, None, second)?;
    let ink = artwork("unsaved drawing", 42);
    let refuse = |_: canvas_core::notebook::Page| -> Result<()> { Err("provider refused".into()) };
    let before = book.catalog()?;
    assert!(book.set_pages_hidden_prepared(second, Some(&ink), &[second], true, refuse).is_err());
    assert_eq!(book.catalog()?, before);
    assert_eq!(book.load_page(second)?.document, Document::default());
    let replacement = book.set_pages_hidden_prepared(second, Some(&ink), &[second], true, Ok)?.unwrap();
    assert_eq!(replacement.info.id, third);
    assert_eq!(book.load_page(second)?.document, ink);
    assert!(book.switch_page(third, None, second).is_err());
    assert!(book.set_pages_hidden_prepared(third, None, &[first, third], true, Ok).is_err());
    assert!(book.delete_pages_prepared(third, &[first, third], Ok).is_err());
    assert_eq!(book.catalog()?.active, third);
    assert!(book.delete_pages_prepared(third, &[third], refuse).is_err());
    assert_eq!(book.catalog()?.pages.len(), 3);
    book.bookmark_page(third, true)?;
    let before = book.catalog()?;
    let deleted = book.pages_to_delete(third, Some(&ink), &[second, third])?;
    let replacement = book.delete_pages_prepared(third, &[second, third], Ok)?.unwrap();
    assert_eq!(replacement.info.id, first);
    assert!(book.load_page(third).is_err());
    assert!(book.restore_pages_prepared(first, None, &deleted, refuse).is_err());
    assert_eq!(book.catalog()?.pages.len(), 1);
    // Undo returns order, IDs, bookmark, visibility and unsaved ink.
    let restored = book.restore_pages_prepared(first, None, &deleted, Ok)?.unwrap();
    assert_eq!((restored.info.id, &restored.document), (third, &ink));
    assert_eq!(book.catalog()?, before);
    assert_eq!(book.load_page(third)?.document, ink);
    assert!(book.restore_pages_prepared(third, None, &deleted, Ok).is_err());
    book.validate_pages()?;
    let replacement = book.delete_pages_prepared(third, &[third], Ok)?.unwrap();
    assert_eq!(replacement.info.id, first);
    assert!(book.load_page(third).is_err());
    assert!(book.set_pages_hidden_prepared(first, None, &[second], false, Ok)?.is_none());
    assert_eq!(book.switch_page(first, None, second)?.document, ink);
    assert!(book.delete_pages_prepared(second, &[first], Ok)?.is_none());
    assert!(book.delete_pages_prepared(second, &[second], Ok).is_err());
    book.validate_pages()?;
    Ok(())
}

#[test]
fn copy_is_a_snapshot_and_cut_is_stable_relocation() -> Result<()> {
    let case = Case::new();
    let book = Notebook::create(case.file(), PageLayout::default())?;
    let first = PageId::FIRST;
    let paper = layout(PageSize::iso_a(3, false).unwrap(), PaperPattern::Grid, PaperSnap::Both);
    let second = book.append_page_with_document(first, Some(&artwork("first", 1)), paper, artwork("second", 2))?.info.id;
    book.rename_page(second, "My notes")?;
    book.bookmark_page(second, true)?;
    let third = book.append_page(second, None, PageLayout::default())?.info.id;
    let pending = artwork("live", 3);
    let copies = book.copy_pages(third, Some(&pending), &[third, second])?;
    assert_eq!(copies.len(), 2);
    book.save_active(third, &artwork("changed after copy", 4))?;
    let before = book.catalog()?;
    let refuse = |_: canvas_core::notebook::Page| -> Result<()> { Err("provider refused".into()) };
    assert!(book.paste_pages_prepared(third, None, first, &copies, refuse).is_err());
    assert_eq!(book.catalog()?, before);
    let foreign = Notebook::create(case.0.join("other.canvas"), PageLayout::default())?;
    assert!(foreign.paste_pages_prepared(first, None, first, &copies, Ok).is_err());
    let pasted = book.paste_pages_prepared(third, None, first, &copies, Ok)?;
    let order = book.catalog()?.pages;
    assert_eq!(order.len(), 5);
    assert_eq!(pasted.info.id, order[1].id);
    assert_ne!(order[1].id, second);
    assert_eq!(order[1].title, "My notes");
    assert_eq!(order[1].layout, paper);
    assert!(!order[1].bookmarked && !order[1].hidden);
    assert_eq!(pasted.document, artwork("second", 2));
    assert_eq!(book.load_page(order[2].id)?.document, pending);
    assert_eq!(order[3].id, second);
    assert!(book.move_pages_after(pasted.info.id, &[second, third], third).is_err());
    book.move_pages_after(pasted.info.id, &[third, second], first)?;
    let after = book.catalog()?;
    assert_eq!(after.active, pasted.info.id);
    assert_eq!(after.pages.iter().map(|p|p.id).collect::<Vec<_>>(), vec![first,second,third,order[1].id,order[2].id]);
    assert!(after.pages[1].bookmarked);
    assert_eq!(book.load_page(second)?.document, artwork("second", 2));
    book.validate_pages()?;
    Ok(())
}

#[test]
fn version_one_notebook_upgrades_transactionally_on_first_hide() -> Result<()> {
    let case = Case::new();
    let path = case.file();
    let book = Notebook::create(&path, PageLayout::default())?;
    let first = PageId::FIRST;
    let second = book.append_page(first, None, PageLayout::default())?.info.id;
    {
        let db = Connection::open(&path)?;
        db.execute_batch("ALTER TABLE page DROP COLUMN hidden; PRAGMA user_version=1")?;
    }
    let version = || -> Result<i64> {
        Ok(Connection::open(&path)?.pragma_query_value(None, "user_version", |row| row.get(0))?)
    };
    let (editor, page) = Notebook::open_editor(&path)?;
    assert_eq!(page.info.id, second);
    assert!(editor.catalog()?.pages.iter().all(|page| !page.hidden));
    editor.rename_page(first, "old format")?;
    assert_eq!(version()?, 1);
    let refuse = |_: canvas_core::notebook::Page| -> Result<()> { Err("provider refused".into()) };
    assert!(editor.set_pages_hidden_prepared(second, None, &[second], true, refuse).is_err());
    assert_eq!(version()?, 1);
    assert!(editor.set_pages_hidden_prepared(second, None, &[second], true, Ok)?.is_some());
    assert_eq!(version()?, 2);
    let reopened = Notebook::open(&path)?;
    assert_eq!(reopened.catalog()?.active, first);
    assert!(reopened.catalog()?.pages[1].hidden);
    let copy = case.0.join("copy.canvas");
    reopened.snapshot_to(&copy)?;
    assert!(Notebook::open(copy)?.catalog()?.pages[1].hidden);
    Ok(())
}

#[test]
fn clipboard_refuses_mixed_editor_and_peer_revisions() -> Result<()> {
    let case = Case::new();
    let path = case.file();
    let peer = Notebook::create(&path, PageLayout::default())?;
    let first = PageId::FIRST;
    let second = peer.append_page(first, None, PageLayout::default())?.info.id;
    let (editor, _) = Notebook::open_editor(&path)?;
    peer.rename_page(first, "peer edit")?;
    assert!(editor.copy_pages(second, Some(&artwork("live", 1)), &[first,second]).is_err());
    Ok(())
}

#[test]
fn separate_recovery_restores_a_page_deleted_by_a_peer() -> Result<()> {
    let case = Case::new();
    let path = case.file();
    let paper = layout(PageSize::iso_a(3, false).unwrap(), PaperPattern::Grid, PaperSnap::Both);
    let peer = Notebook::create(&path, paper)?;
    let first = PageId::FIRST;
    let second = peer.append_page(first, None, PageLayout::default())?.info.id;
    peer.switch_page(second, None, first)?;
    let (editor, page) = Notebook::open_editor(&path)?;
    let ink = artwork("unsaved ink", 42);
    peer.delete_pages_prepared(first, &[first], Ok)?;
    assert!(editor.save_active(first, &ink).is_err());
    let destination = case.0.join("recovery.canvas");
    editor.recovery_copy(&destination, page.info, &ink)?;
    let recovered = Notebook::open(&destination)?;
    assert_eq!(recovered.label()?.id, peer.label()?.id);
    assert_eq!(recovered.catalog()?.active, first);
    assert_eq!(recovered.active_page()?.info.layout, paper);
    assert_eq!(recovered.active_page()?.document, ink);
    assert_eq!(recovered.catalog()?.pages.iter().map(|p| p.id).collect::<Vec<_>>(), [second, first]);
    assert!(peer.load_page(first).is_err());
    assert_eq!(peer.catalog()?.active, second);
    recovered.validate_pages()?;
    Ok(())
}
