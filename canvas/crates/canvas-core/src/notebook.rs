//! SQLite notebook storage. Only the selected document and its assets need decoding.
//! Keep these operations off the live input path.
use crate::{
    encode_document_payload, load_legacy_document, MAX_DOCUMENT_PAYLOAD,
    paper::{PaperGrid, PaperPattern, PaperSnap},
    save_legacy_document, Asset, Document, Result,
};
use rusqlite::{
    backup::{Backup, StepResult},
    params, Connection, OpenFlags, Transaction, TransactionBehavior,
};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

mod destinations;
mod resources;
pub use resources::{NotebookResource, MAX_RESOURCE_BYTES};
mod session;
pub use session::NotebookReadSnapshot;
pub use destinations::{SavedDestination, MAX_DESTINATION_PAYLOAD};

const FORMAT: i64 = 3;
const MAX_LAYOUT: usize = 1024;
const MAX_PAGES: usize = 10_000;

/// Stable within a notebook. Transfer as decimal text through JS/QML.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PageId(i64);

impl PageId {
    pub const FIRST: Self = Self(1);

    pub fn new(value: i64) -> Option<Self> {
        (value > 0).then_some(Self(value))
    }

    pub fn get(self) -> i64 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PageSize {
    #[default]
    Infinite,
    /// Physical paper dimensions, independent of document measurements.
    Fixed { width_mm: f64, height_mm: f64 },
}

impl PageSize {
    /// ISO 216 A0–A10. Orientation changes dimensions, not stored artwork.
    pub fn iso_a(number: usize, landscape: bool) -> Option<Self> {
        let &(width_mm, height_mm) = [
            (841., 1189.),
            (594., 841.),
            (420., 594.),
            (297., 420.),
            (210., 297.),
            (148., 210.),
            (105., 148.),
            (74., 105.),
            (52., 74.),
            (37., 52.),
            (26., 37.),
        ]
        .get(number)?;
        let (width_mm, height_mm) = if landscape {
            (height_mm, width_mm)
        } else {
            (width_mm, height_mm)
        };
        Some(Self::Fixed {
            width_mm,
            height_mm,
        })
    }

    fn validate(self) -> Result<()> {
        if let Self::Fixed {
            width_mm,
            height_mm,
        } = self
        {
            let valid = |mm: f64| mm.is_finite() && mm > 0.;
            if !valid(width_mm) || !valid(height_mm) {
                return Err("invalid paper dimensions".into());
            }
        }
        Ok(())
    }
}

/// Spacing uses the same canvas units and normalization as PaperGrid.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PagePaper {
    pattern: PaperPattern,
    spacing: [f64; 2],
    snap: PaperSnap,
}

impl Default for PagePaper {
    fn default() -> Self {
        Self::new(PaperGrid::default(), PaperSnap::Off)
    }
}

impl PagePaper {
    pub fn new(grid: PaperGrid, snap: PaperSnap) -> Self {
        Self {
            pattern: grid.pattern,
            spacing: grid.spacing(),
            snap: grid.pattern.available_snap(snap),
        }
    }

    pub fn grid(self) -> PaperGrid {
        PaperGrid::from_pattern(self.pattern, self.spacing[0], self.spacing[1]).unwrap_or_default()
    }

    pub fn snap(self) -> PaperSnap {
        self.snap
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PageLayout {
    pub size: PageSize,
    pub paper: PagePaper,
}

impl PageLayout {
    /// The authored sheet bounds constrain acquisition, not existing objects.
    pub fn capture_grid(self) -> PaperGrid {
        let grid = self.paper.grid();
        match self.size {
            PageSize::Infinite => grid,
            PageSize::Fixed { width_mm, height_mm } => {
                // Same 96 logical units/inch mapping used by the Qt sheet.
                let units_per_mm = 96. / 25.4;
                grid.within([width_mm * units_per_mm, height_mm * units_per_mm]).unwrap_or(grid)
            }
        }
    }

    fn validate(self) -> Result<()> {
        self.size.validate()?;
        if self.paper != PagePaper::new(self.paper.grid(), self.paper.snap) {
            return Err("invalid paper pattern, spacing or snap".into());
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageInfo {
    pub id: PageId,
    pub layout: PageLayout,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PageCatalog {
    pub active: PageId,
    pub pages: Vec<PageInfo>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub info: PageInfo,
    pub document: Document,
}

/// A notebook opened by an editor stays bound to its original SQLite file.
/// Standalone handles open the supplied path for each operation.
#[derive(Clone, Debug)]
pub struct Notebook {
    path: PathBuf,
    editor: Option<Arc<std::sync::Mutex<session::EditorFile>>>,
}

impl Notebook {
    /// Opens an existing notebook or a legacy document, without modifying it.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let notebook = Self {
            path: path.as_ref().to_owned(), editor: None,
        };
        version(&notebook.connect(false)?)?;
        Ok(notebook)
    }

    /// Writes a standalone copy of committed notebook data to a new file.
    /// Every copied page must decode before success. This does not save the
    /// live editor or include device-local preferences.
    /// Call from a background worker; a large notebook may take time to copy.
    pub fn snapshot_to(&self, destination: impl AsRef<Path>) -> Result<()> {
        let destination = destination.as_ref();
        Self::copy_database(destination, |output| match &self.editor {
            Some(editor) => editor.lock().map_err(|_| "notebook lock poisoned")?
                .backup_to(&self.path, output),
            None => Self::backup_to(&self.connect(false)?, output),
        }, |_| Ok(()))
    }

    fn backup_to(source: &Connection, output: &mut Connection) -> Result<()> {
        version(source)?;
        // A single step sees one source revision, including committed WAL pages.
        if !matches!(Backup::new(source, output)?.step(-1)?, StepResult::Done) {
            return Err("notebook is busy; try making the copy again".into());
        }
        Ok(())
    }

    fn copy_database(
        destination: &Path,
        transfer: impl FnOnce(&mut Connection) -> Result<()>,
        overlay: impl FnOnce(&Self) -> Result<()>,
    ) -> Result<()> {
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(destination)?;
        let result = (|| {
            let mut output = Connection::open_with_flags(destination, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
            // Release the source before validating or modifying the standalone copy.
            transfer(&mut output)?;
            let mode: String = output.query_row("PRAGMA journal_mode = DELETE", [], |row| row.get(0))?;
            if mode != "delete" {
                return Err("could not finish the standalone notebook copy".into());
            }
            drop(output);
            let copy=Self::open(destination)?;
            overlay(&copy)?;
            copy.validate_pages()?;
            Ok(())
        })();
        if result.is_err() {
            let _ = std::fs::remove_file(destination);
        }
        result
    }

    /// Creates a new notebook without overwriting an existing file.
    pub fn create(path: impl AsRef<Path>, layout: PageLayout) -> Result<Self> {
        layout.validate()?;
        let notebook = Self {
            path: path.as_ref().to_owned(), editor: None,
        };
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&notebook.path)?;
        let result = notebook.write(|tx| {
            tx.execute_batch("CREATE TABLE document (id INTEGER PRIMARY KEY CHECK(id=1), version INTEGER NOT NULL, payload BLOB NOT NULL);")?;
            init_schema(tx)?;
            insert_page(tx, PageId::FIRST, layout, &Document::default())?;
            tx.execute("INSERT INTO notebook (id,active) VALUES (1,1)", [])?;
            tx.execute("INSERT INTO document VALUES (1,?1,X'7B7D')", [FORMAT])?;
            Ok(())
        });
        if let Err(error) = result {
            let _ = std::fs::remove_file(&notebook.path);
            return Err(error);
        }
        Ok(notebook)
    }

    pub fn catalog(&self) -> Result<PageCatalog> {
        self.read(|tx| Self::read_catalog(tx, version(tx)?))
    }

    /// Check every page against one read snapshot without opening an editor.
    /// This deliberately preserves structurally valid unknown provider data.
    pub fn validate_pages(&self) -> Result<()> {
        self.read(|tx| {
            let format = version(tx)?;
            for page in Self::read_catalog(tx, format)?.pages {
                read_page(tx, format, page.id)?;
            }
            Ok(())
        })
    }

    fn read_catalog(tx: &Transaction<'_>, version: i64) -> Result<PageCatalog> {
        let active = active_id(tx, version)?;
        let pages = if version < FORMAT {
            vec![legacy_info()]
        } else {
            let sql = if has_page_order(tx)? {
                "SELECT p.id, CASE WHEN length(p.layout) <= ?1 THEN p.layout END
                 FROM notebook_page p LEFT JOIN notebook_page_order o ON o.page=p.id
                 ORDER BY o.position IS NULL, o.position, p.id LIMIT ?2"
            } else {
                "SELECT id, CASE WHEN length(layout) <= ?1 THEN layout END
                 FROM notebook_page ORDER BY id LIMIT ?2"
            };
            let mut query = tx.prepare(sql)?;
            let mut rows = query.query(params![MAX_LAYOUT, MAX_PAGES + 1])?;
            let mut pages = Vec::new();
            while let Some(row) = rows.next()? {
                if pages.len() == MAX_PAGES {
                    return Err("notebook page count exceeds limit".into());
                }
                pages.push(PageInfo {
                    id: checked_id(row.get(0)?)?,
                    layout: decode_layout(row.get(1)?)?,
                });
            }
            pages
        };
        if !pages.iter().any(|page| page.id == active) {
            return Err("active notebook page is missing".into());
        }
        Ok(PageCatalog { active, pages })
    }

    pub fn active_page(&self) -> Result<Page> {
        self.read(|tx| {
            let format = version(tx)?;
            read_page(tx, format, active_id(tx, format)?)
        })
    }

    pub fn load_page(&self, id: PageId) -> Result<Page> {
        self.read(|tx| read_page(tx, version(tx)?, id))
    }

    /// Saves only the page the caller opened; refuses a stale active-page ID.
    /// A legacy file remains in its old format when only its drawing is saved.
    pub fn save_active(&self, expected: PageId, document: &Document) -> Result<()> {
        document.validate()?;
        self.write(|tx| save_page(tx, require_active(tx, expected)?, expected, document))
    }

    /// Persists outgoing edits, validates the requested page, and moves the active
    /// marker in one transaction. Any failure leaves the old page and marker intact.
    pub fn switch_page(
        &self,
        expected: PageId,
        outgoing: Option<&Document>,
        target: PageId,
    ) -> Result<Page> {
        self.switch_page_prepared(expected, outgoing, target, Ok)
    }

    /// Prepare a destination from the exact transaction snapshot before committing.
    /// A failed provider validation rolls back both the active marker and outgoing write.
    pub fn switch_page_prepared<T>(
        &self,
        expected: PageId,
        outgoing: Option<&Document>,
        target: PageId,
        prepare: impl FnOnce(Page) -> Result<T>,
    ) -> Result<T> {
        if let Some(document) = outgoing {
            document.validate()?;
        }
        self.write(|tx| {
            let version = require_active(tx, expected)?;
            if let Some(document) = outgoing {
                save_page(tx, version, expected, document)?;
            }
            let page = read_page(tx, version, target)?;
            if version == FORMAT {
                set_active(tx, target)?;
            }
            prepare(page)
        })
    }

    /// Appends a blank page and selects it. An old document is promoted only
    /// inside the same transaction, after its legacy payload/assets validate.
    pub fn append_page(
        &self,
        expected: PageId,
        outgoing: Option<&Document>,
        layout: PageLayout,
    ) -> Result<Page> {
        self.append_page_with_document(expected,outgoing,layout,Document::default())
    }

    /// Initialize a new page in the same transaction that selects it.
    pub fn append_page_with_document(
        &self, expected:PageId, outgoing:Option<&Document>, layout:PageLayout, document:Document,
    ) -> Result<Page> {
        self.insert_page_after(expected, outgoing, None, layout, document)
    }

    /// Insert a prepared page after an anchor and select it. No anchor means
    /// append at the end. Store its assets and outgoing edits atomically.
    pub fn insert_page_after(
        &self,
        expected: PageId,
        outgoing: Option<&Document>,
        after: Option<PageId>,
        layout: PageLayout,
        document: Document,
    ) -> Result<Page> {
        self.insert_page_after_prepared(expected, outgoing, after, layout, document, Ok)
    }

    /// Run fallible destination preparation before committing the notebook mutation.
    pub fn insert_page_after_prepared<T>(
        &self,
        expected: PageId,
        outgoing: Option<&Document>,
        after: Option<PageId>,
        layout: PageLayout,
        document: Document,
        prepare: impl FnOnce(Page) -> Result<T>,
    ) -> Result<T> {
        layout.validate()?;
        document.validate()?;
        self.write(|tx| {
            prepare_page_insert(tx, expected, outgoing)?;
            prepare(insert_and_select_page(tx, after, layout, document)?)
        })
    }

    /// Insert all staged pages after the active page, preserving their
    /// order, layouts and page-local assets. Select the first imported page.
    /// No source page ever becomes globally addressed by its original ID.
    pub fn insert_staged_pages(
        &self,
        expected: PageId,
        outgoing: Option<&Document>,
        source: &Notebook,
    ) -> Result<Page> {
        self.insert_staged_pages_prepared(expected, outgoing, source, Ok)
    }

    /// Run fallible destination preparation before committing the notebook mutation.
    pub fn insert_staged_pages_prepared<T>(
        &self,
        expected: PageId,
        outgoing: Option<&Document>,
        source: &Notebook,
        prepare: impl FnOnce(Page) -> Result<T>,
    ) -> Result<T> {
        if self.path.canonicalize()? == source.path.canonicalize()? {
            return Err("cannot import a notebook into itself".into());
        }
        let incoming = source.catalog()?.pages;
        if incoming.is_empty() {
            return Err("no staged pages to import".into());
        }
        self.write(|tx| {
            prepare_page_insert(tx, expected, outgoing)?;
            let mut order = page_order(tx)?;
            if incoming.len() > MAX_PAGES - order.len() {
                return Err("notebook page count exceeds limit".into());
            }
            let at = order.iter().position(|id| *id == expected).ok_or("anchor page is missing")? + 1;
            let mut last: i64 = tx.query_row("SELECT MAX(id) FROM notebook_page", [], |row| row.get(0))?;
            let mut first = None;
            let mut new_ids = Vec::with_capacity(incoming.len());
            for info in incoming {
                last = last.checked_add(1).ok_or("notebook page IDs exhausted")?;
                let id = checked_id(last)?;
                let page = source.load_page(info.id)?;
                insert_page(tx, id, page.info.layout, &page.document)?;
                if first.is_none() {
                    first = Some(Page { info: PageInfo { id, layout: page.info.layout }, document: page.document });
                }
                new_ids.push(id);
            }
            order.splice(at..at, new_ids);
            store_page_order(tx, &order)?;
            let page = first.ok_or("no staged pages to import")?;
            set_active(tx, page.info.id)?;
            prepare(page)
        })
    }

    /// Duplicate a page after its original. Local object and asset IDs are
    /// page-scoped, but the new page has its own identity and payload.
    pub fn duplicate_page(
        &self,
        expected: PageId,
        outgoing: Option<&Document>,
        source: PageId,
    ) -> Result<Page> {
        self.duplicate_page_prepared(expected, outgoing, source, Ok)
    }

    /// Run fallible destination preparation before committing the notebook mutation.
    pub fn duplicate_page_prepared<T>(
        &self,
        expected: PageId,
        outgoing: Option<&Document>,
        source: PageId,
        prepare: impl FnOnce(Page) -> Result<T>,
    ) -> Result<T> {
        self.write(|tx| {
            prepare_page_insert(tx, expected, outgoing)?;
            let page = read_page(tx, FORMAT, source)?;
            prepare(insert_and_select_page(tx, Some(source), page.info.layout, page.document)?)
        })
    }

    /// Move source to the target's current position and keep the active page.
    /// A downward move inserts after target; an upward move inserts before it.
    pub fn move_page(&self, expected: PageId, source: PageId, target: PageId) -> Result<()> {
        self.write(|tx| {
            let version = require_active(tx, expected)?;
            let mut order = if version < FORMAT { vec![PageId::FIRST] } else { page_order(tx)? };
            let from = order.iter().position(|id| *id == source).ok_or("source page is missing")?;
            let to = order.iter().position(|id| *id == target).ok_or("target page is missing")?;
            if from != to {
                order.remove(from);
                order.insert(to, source);
                store_page_order(tx, &order)?;
            }
            Ok(())
        })
    }

    pub fn set_active_layout(&self, expected: PageId, layout: PageLayout) -> Result<()> {
        let encoded = encode_layout(layout)?;
        self.write(|tx| {
            let version = require_active(tx, expected)?;
            if version < FORMAT && layout == PageLayout::default() {
                return Ok(());
            }
            promote(tx, version)?;
            let changed = tx.execute(
                "UPDATE notebook_page SET layout=?1 WHERE id=?2",
                params![encoded, expected.0],
            )?;
            if changed != 1 {
                return Err("notebook page is missing".into());
            }
            Ok(())
        })
    }

    fn connect(&self, write: bool) -> Result<Connection> {
        let flags = if write {
            OpenFlags::SQLITE_OPEN_READ_WRITE
        } else {
            OpenFlags::SQLITE_OPEN_READ_ONLY
        };
        let db = Connection::open_with_flags(&self.path, flags)?;
        db.pragma_update(None, "foreign_keys", true)?;
        Ok(db)
    }

    fn write<T>(&self, action: impl FnOnce(&Transaction<'_>) -> Result<T>) -> Result<T> {
        if let Some(editor)=&self.editor {
            return editor.lock().map_err(|_| "notebook lock poisoned")?.write(&self.path,action);
        }
        let mut db = self.connect(true)?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let result = action(&tx)?;
        tx.commit()?;
        Ok(result)
    }
}

fn checked_id(value: i64) -> Result<PageId> {
    PageId::new(value).ok_or_else(|| "invalid notebook page ID".into())
}

fn legacy_info() -> PageInfo {
    PageInfo {
        id: PageId::FIRST,
        layout: PageLayout::default(),
    }
}

fn version(db: &Connection) -> Result<i64> {
    let version = db.query_row("SELECT version FROM document WHERE id=1", [], |r| r.get(0))?;
    match version {
        1 | 2 | FORMAT => Ok(version),
        _ => Err("unsupported container version".into()),
    }
}

fn active_id(db: &Connection, version: i64) -> Result<PageId> {
    if version < FORMAT {
        return Ok(PageId::FIRST);
    }
    checked_id(db.query_row("SELECT active FROM notebook WHERE id=1", [], |r| r.get(0))?)
}

fn require_active(db: &Connection, id: PageId) -> Result<i64> {
    let version = version(db)?;
    if active_id(db, version)? != id {
        return Err("active notebook page changed".into());
    }
    Ok(version)
}

fn set_active(db: &Connection, id: PageId) -> Result<()> {
    db.execute("UPDATE notebook SET active=?1 WHERE id=1", [id.0])?;
    Ok(())
}

fn encode_layout(layout: PageLayout) -> Result<Vec<u8>> {
    layout.validate()?;
    Ok(serde_json::to_vec(&layout)?)
}

fn decode_layout(bytes: Vec<u8>) -> Result<PageLayout> {
    let layout: PageLayout = serde_json::from_slice(&bytes)?;
    layout.validate()?;
    Ok(layout)
}

fn init_schema(db: &Connection) -> Result<()> {
    db.execute_batch(
        "CREATE TABLE notebook_page (
            id INTEGER PRIMARY KEY CHECK(id>0),
            layout BLOB NOT NULL, payload BLOB NOT NULL
         );
         CREATE TABLE notebook (id INTEGER PRIMARY KEY CHECK(id=1),
            active INTEGER NOT NULL REFERENCES notebook_page(id));
         CREATE TABLE notebook_asset (
            page INTEGER NOT NULL REFERENCES notebook_page(id),
            id INTEGER NOT NULL, mime TEXT NOT NULL, data BLOB NOT NULL,
            PRIMARY KEY (page,id)
         ) WITHOUT ROWID;",
    )?;
    Ok(())
}

fn promote(db: &Connection, version: i64) -> Result<()> {
    if version == FORMAT {
        return Ok(());
    }
    load_legacy_document(db)?;
    init_schema(db)?;
    db.execute(
        "INSERT INTO notebook_page SELECT 1,?1,payload FROM document WHERE id=1",
        [encode_layout(PageLayout::default())?],
    )?;
    db.execute("INSERT INTO notebook VALUES (1,1)", [])?;
    if version == 2 {
        db.execute_batch(
            "INSERT INTO notebook_asset SELECT 1,id,mime,data FROM assets;
             DELETE FROM assets;",
        )?;
    }
    // The old writer checks this row before it touches artwork or asset tables.
    db.execute(
        "UPDATE document SET version=?1,payload=X'7B7D' WHERE id=1",
        [FORMAT],
    )?;
    Ok(())
}

fn has_page_order(db: &Connection) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name='notebook_page_order')",
        [], |row| row.get(0),
    )?)
}

fn page_order(db: &Connection) -> Result<Vec<PageId>> {
    let sql = if has_page_order(db)? {
        "SELECT p.id FROM notebook_page p LEFT JOIN notebook_page_order o ON o.page=p.id
         ORDER BY o.position IS NULL, o.position, p.id LIMIT ?1"
    } else {
        "SELECT id FROM notebook_page ORDER BY id LIMIT ?1"
    };
    let mut statement = db.prepare(sql)?;
    let rows = statement.query_map([MAX_PAGES + 1], |row| row.get(0))?;
    let mut order = Vec::new();
    for row in rows {
        if order.len() == MAX_PAGES {
            return Err("notebook page count exceeds limit".into());
        }
        order.push(checked_id(row?)?);
    }
    Ok(order)
}

fn store_page_order(db: &Connection, order: &[PageId]) -> Result<()> {
    // Separate optional metadata: old-format SQL and foreign keys still use
    // stable page IDs. Pages not yet in this table sort last by ascending ID.
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS notebook_page_order (
            page INTEGER PRIMARY KEY REFERENCES notebook_page(id),
            position INTEGER NOT NULL CHECK(position>=0)
         );",
    )?;
    let mut statement = db.prepare(
        "INSERT INTO notebook_page_order (page,position) VALUES (?1,?2)
         ON CONFLICT(page) DO UPDATE SET position=excluded.position WHERE position<>excluded.position",
    )?;
    for (index, id) in order.iter().enumerate() {
        statement.execute(params![id.0, index])?;
    }
    Ok(())
}

fn prepare_page_insert(tx: &Transaction<'_>, expected: PageId, outgoing: Option<&Document>) -> Result<()> {
    let version = require_active(tx, expected)?;
    promote(tx, version)?;
    if let Some(document) = outgoing {
        document.validate()?;
        save_page(tx, FORMAT, expected, document)?;
    }
    Ok(())
}

fn insert_and_select_page(
    tx: &Transaction<'_>, after: Option<PageId>, layout: PageLayout, document: Document,
) -> Result<Page> {
    let (last, count): (i64, usize) = tx.query_row(
        "SELECT MAX(id), COUNT(*) FROM notebook_page", [], |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    if count >= MAX_PAGES {
        return Err("notebook page count exceeds limit".into());
    }
    let id = checked_id(last.checked_add(1).ok_or("notebook page IDs exhausted")?)?;
    if let Some(anchor) = after {
        let mut order = page_order(tx)?;
        let position = order.iter().position(|id| *id == anchor).ok_or("anchor page is missing")? + 1;
        insert_page(tx, id, layout, &document)?;
        if position < order.len() {
            order.insert(position, id);
            store_page_order(tx, &order)?;
        }
    } else {
        insert_page(tx, id, layout, &document)?;
    }
    set_active(tx, id)?;
    Ok(Page { info: PageInfo { id, layout }, document })
}

fn insert_page(db: &Connection, id: PageId, layout: PageLayout, document: &Document) -> Result<()> {
    db.execute(
        "INSERT INTO notebook_page VALUES (?1,?2,?3)",
        params![id.0, encode_layout(layout)?, encode_document_payload(document)?],
    )?;
    let mut assets = db.prepare("INSERT INTO notebook_asset VALUES (?1,?2,?3,?4)")?;
    for (asset_id, asset) in document.assets() {
        assets.execute(params![id.0, asset_id, asset.mime, asset.bytes.as_ref()])?;
    }
    Ok(())
}

fn save_page(tx: &Transaction<'_>, version: i64, id: PageId, doc: &Document) -> Result<()> {
    if version < FORMAT {
        return save_legacy_document(tx, doc);
    }
    let affected = tx.execute(
        "UPDATE notebook_page SET payload=?1 WHERE id=?2",
        params![encode_document_payload(doc)?, id.0],
    )?;
    if affected != 1 {
        return Err("notebook page is missing".into());
    }
    let stored = {
        let mut query = tx.prepare("SELECT id FROM notebook_asset WHERE page=?1")?;
        let rows = query.query_map([id.0], |r| r.get::<_, u64>(0))?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };
    for asset in stored {
        if doc.asset(asset).is_none() {
            tx.execute(
                "DELETE FROM notebook_asset WHERE page=?1 AND id=?2",
                params![id.0, asset],
            )?;
        }
    }
    for (asset_id, asset) in doc.assets() {
        tx.execute(
            "INSERT INTO notebook_asset VALUES (?1,?2,?3,?4)
             ON CONFLICT(page,id) DO UPDATE SET mime=excluded.mime,data=excluded.data
             WHERE notebook_asset.mime<>excluded.mime OR notebook_asset.data<>excluded.data",
            params![id.0, asset_id, asset.mime, asset.bytes.as_ref()],
        )?;
    }
    Ok(())
}

fn read_page(db: &Connection, version: i64, id: PageId) -> Result<Page> {
    if version < FORMAT {
        if id != PageId::FIRST {
            return Err("notebook page is missing".into());
        }
        return Ok(Page {
            info: legacy_info(),
            document: load_legacy_document(db)?,
        });
    }
    let (layout, bytes): (Vec<u8>, Vec<u8>) = db.query_row(
        "SELECT CASE WHEN length(layout) <= ?2 THEN layout END,
                CASE WHEN length(payload) BETWEEN 1 AND ?3 THEN payload END
         FROM notebook_page WHERE id=?1",
        params![id.0, MAX_LAYOUT, MAX_DOCUMENT_PAYLOAD],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let info = PageInfo {
        id,
        layout: decode_layout(layout)?,
    };
    let mut document: Document = serde_json::from_slice(&bytes)?;
    let (total, max): (u64, u64) = db.query_row(
        "SELECT COALESCE(SUM(length(data)),0),COALESCE(MAX(length(data)),0)
         FROM notebook_asset WHERE page=?1",
        [id.0],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    if total > 256 * 1024 * 1024 || max > 128 * 1024 * 1024 {
        return Err("document asset budget exceeded".into());
    }
    let mut query = db.prepare("SELECT id,mime,data FROM notebook_asset WHERE page=?1")?;
    let mut rows = query.query([id.0])?;
    while let Some(row) = rows.next()? {
        Arc::make_mut(&mut document.assets).insert(
            row.get(0)?,
            Asset {
                mime: row.get(1)?,
                bytes: row.get::<_, Vec<u8>>(2)?.into(),
            },
        );
    }
    document.validate()?;
    Ok(Page { info, document })
}
