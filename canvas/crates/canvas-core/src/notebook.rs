//! Notebook files. Only the selected page and its assets need decoding.
//! Keep these operations off the live input path.
use crate::{
    paper::{PaperGrid, PaperPattern, PaperSnap},
    Document, Result,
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
mod storage;
use storage::*;
mod page_management;
pub use page_management::{CopyTooLarge, DeletedPages, PageCopies};
pub use destinations::{SavedDestination, MAX_DESTINATION_PAYLOAD};

const MAX_LAYOUT: usize = 1024;
const MAX_PAGES: usize = 10_000;
const MAX_TITLE: usize = 200;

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

/// A page as the page list shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct PageEntry {
    pub id: PageId,
    pub layout: PageLayout,
    /// Empty if the page has no title of its own.
    pub title: String,
    pub bookmarked: bool,
    /// The ID of a plugin's page pattern, if the page uses one.
    pub pattern: Option<String>,
    /// Hidden pages remain in the catalog, but are not navigable or exported.
    pub hidden: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PageCatalog {
    pub active: PageId,
    pub pages: Vec<PageEntry>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub info: PageInfo,
    pub document: Document,
}

/// What identifies a notebook wherever its file is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotebookLabel {
    /// Permanent, and different for every notebook.
    pub id: String,
    /// Empty if the notebook goes by its file name.
    pub title: String,
}

impl NotebookLabel {
    pub fn new(title: &str) -> Result<Self> {
        Ok(Self { id: new_id(&Connection::open_in_memory()?)?, title: checked_title(title)? })
    }
}

/// A notebook opened by an editor stays bound to its original SQLite file.
/// Standalone handles open the supplied path for each operation.
#[derive(Clone, Debug)]
pub struct Notebook {
    path: PathBuf,
    editor: Option<Arc<std::sync::Mutex<session::EditorFile>>>,
}

impl Notebook {
    /// Opens an existing notebook without modifying it.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let notebook = Self {
            path: path.as_ref().to_owned(), editor: None,
        };
        notebook.connect(false)?;
        Ok(notebook)
    }

    /// Writes a standalone copy of committed notebook data to a new file. The
    /// copy is a notebook of its own, with a new ID.
    /// Every copied page must decode before success. This does not save the
    /// live editor or include device-local preferences.
    /// Call from a background worker; a large notebook may take time to copy.
    pub fn snapshot_to(&self, destination: impl AsRef<Path>) -> Result<()> {
        let destination = destination.as_ref();
        Self::copy_database(destination, |output| match &self.editor {
            Some(editor) => editor.lock().map_err(|_| "notebook lock poisoned")?
                .backup_to(&self.path, output),
            None => Self::backup_to(&self.connect(false)?, output),
        }, |copy| copy.write(|tx| {
            tx.execute("UPDATE notebook SET id=?1", [new_id(tx)?])?;
            Ok(())
        }))
    }

    fn backup_to(source: &Connection, output: &mut Connection) -> Result<()> {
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
        Self::create_with_document(path, layout, &Document::default())
    }

    /// Creates a new notebook whose first page holds this document.
    pub fn create_with_document(path: impl AsRef<Path>, layout: PageLayout, document: &Document) -> Result<Self> {
        document.validate()?;
        let label = NotebookLabel::new("")?;
        let notebook = Self {
            path: path.as_ref().to_owned(), editor: None,
        };
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&notebook.path)?;
        let result = (|| {
            let mut db = Connection::open_with_flags(&notebook.path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
            let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
            init_notebook(&tx, &label, layout, document)?;
            tx.commit()?;
            Ok(())
        })();
        if let Err(error) = result {
            let _ = std::fs::remove_file(&notebook.path);
            return Err(error);
        }
        Ok(notebook)
    }

    pub fn catalog(&self) -> Result<PageCatalog> {
        self.read(|tx| read_catalog(tx))
    }

    pub fn label(&self) -> Result<NotebookLabel> {
        self.read(|tx| Ok(tx.query_row("SELECT id,title FROM notebook", [],
            |row| Ok(NotebookLabel { id: row.get(0)?, title: row.get(1)? }))?))
    }

    /// An empty title returns the notebook to its file name.
    pub fn rename(&self, title: &str) -> Result<()> {
        let title = checked_title(title)?;
        self.write(|tx| {
            tx.execute("UPDATE notebook SET title=?1", [&title])?;
            Ok(())
        })
    }

    /// An empty title removes the page's title.
    pub fn rename_page(&self, page: PageId, title: &str) -> Result<()> {
        let title = checked_title(title)?;
        self.write(|tx| changed_page(tx.execute("UPDATE page SET title=?1 WHERE id=?2", params![title, page.0])?))
    }

    pub fn bookmark_page(&self, page: PageId, bookmarked: bool) -> Result<()> {
        self.write(|tx| changed_page(tx.execute("UPDATE page SET bookmarked=?1 WHERE id=?2", params![bookmarked, page.0])?))
    }

    /// Check every page against one read snapshot without opening an editor.
    /// This deliberately preserves structurally valid unknown provider data.
    pub fn validate_pages(&self) -> Result<()> {
        self.read(|tx| {
            for page in read_catalog(tx)?.pages {
                read_page(tx, page.id)?;
            }
            Ok(())
        })
    }

    pub fn active_page(&self) -> Result<Page> {
        self.read(|tx| {
            let id = active_id(tx)?;
            require_visible_page(tx, id)?;
            read_page(tx, id)
        })
    }

    pub fn load_page(&self, id: PageId) -> Result<Page> {
        self.read(|tx| read_page(tx, id))
    }

    /// Saves only the page the caller opened; refuses a stale active-page ID.
    /// Writes only the rows that differ from what the file holds.
    pub fn save_active(&self, expected: PageId, document: &Document) -> Result<()> {
        document.validate()?;
        self.write(|tx| {
            require_active(tx, expected)?;
            tx.save_page(expected, document)
        })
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
        self.write(|tx| {
            save_outgoing(tx, expected, outgoing)?;
            require_visible_page(tx, target)?;
            let page = read_page(tx, target)?;
            tx.select(&page)?;
            prepare(page)
        })
    }

    /// Appends a blank page and selects it.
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
        document.validate()?;
        self.write(|tx| {
            save_outgoing(tx, expected, outgoing)?;
            let id = insert_page_after(tx, after, layout, "", &document)?;
            let page = Page { info: PageInfo { id, layout }, document };
            tx.select(&page)?;
            prepare(page)
        })
    }

    /// Insert all staged pages after the active page, preserving their
    /// order, titles, layouts and page-local assets. Select the first imported page.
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
        self.write(|tx| {
            save_outgoing(tx, expected, outgoing)?;
            // Decode one source page at a time.
            let mut after = expected;
            let mut first = None;
            for entry in incoming {
                let page = source.load_page(entry.id)?;
                after = insert_page_after(tx, Some(after), entry.layout, &entry.title, &page.document)?;
                if entry.hidden {
                    store_page_hidden(tx, after, true)?;
                } else {
                    first.get_or_insert(Page { info: PageInfo { id: after, layout: entry.layout }, document: page.document });
                }
            }
            let page = first.ok_or("no staged pages to import")?;
            tx.select(&page)?;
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
            save_outgoing(tx, expected, outgoing)?;
            let mut page = read_page(tx, source)?;
            page.info.id = insert_page_after(tx, Some(source), page.info.layout, "", &page.document)?;
            tx.select(&page)?;
            prepare(page)
        })
    }

    /// Move source to the target's current position and keep the active page.
    /// A downward move inserts after target; an upward move inserts before it.
    pub fn move_page(&self, expected: PageId, source: PageId, target: PageId) -> Result<()> {
        self.write(|tx| {
            require_active(tx, expected)?;
            let mut order = page_order(tx)?;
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
            require_active(tx, expected)?;
            changed_page(tx.execute("UPDATE page SET layout=?1 WHERE id=?2", params![encoded, expected.0])?)
        })
    }

    /// Refuses a file of another format before anything can write to it.
    fn connect(&self, write: bool) -> Result<Connection> {
        let flags = if write {
            OpenFlags::SQLITE_OPEN_READ_WRITE
        } else {
            OpenFlags::SQLITE_OPEN_READ_ONLY
        };
        let db = Connection::open_with_flags(&self.path, flags)?;
        require_format(&db)?;
        db.pragma_update(None, "foreign_keys", true)?;
        Ok(db)
    }

    fn write<T>(&self, action: impl FnOnce(&mut Writer<'_>) -> Result<T>) -> Result<T> {
        if let Some(editor)=&self.editor {
            return editor.lock().map_err(|_| "notebook lock poisoned")?.write(&self.path,action);
        }
        let mut db = self.connect(true)?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let result = action(&mut Writer { tx: &tx, saved: None })?;
        tx.commit()?;
        Ok(result)
    }
}

fn save_outgoing(tx: &mut Writer<'_>, expected: PageId, outgoing: Option<&Document>) -> Result<()> {
    require_active(tx, expected)?;
    if let Some(document) = outgoing {
        document.validate()?;
        tx.save_page(expected, document)?;
    }
    Ok(())
}

fn changed_page(rows: usize) -> Result<()> {
    if rows != 1 { return Err("notebook page is missing".into()); }
    Ok(())
}

/// Page and notebook titles.
fn checked_title(title: &str) -> Result<String> {
    let title = title.trim();
    if title.chars().count() > MAX_TITLE || title.chars().any(char::is_control) {
        return Err("a title has at most 200 characters on one line".into());
    }
    Ok(title.to_owned())
}
