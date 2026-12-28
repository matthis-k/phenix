use super::*;
use std::fs::File;
use std::sync::Mutex;

// On Unix, opening and closing an extra descriptor for the database can release
// SQLite's POSIX locks. Use stat to identify the path during the transaction.
#[cfg(unix)]
#[derive(Debug, PartialEq, Eq)]
struct Identity(u64, u64);
#[cfg(unix)]
impl Identity {
    fn of(meta: std::fs::Metadata) -> Self {
        use std::os::unix::fs::MetadataExt;
        Self(meta.dev(), meta.ino())
    }
    fn from_path(path: &Path) -> std::io::Result<Self> { Ok(Self::of(path.metadata()?)) }
    fn from_file(file: File) -> std::io::Result<Self> { Ok(Self::of(file.metadata()?)) }
}
#[cfg(not(unix))]
use same_file::Handle as Identity;

#[derive(Debug)]
pub(super) struct EditorFile {
    db: Connection,
    identity: Identity,
    version: i64,
    saved: Saved,
}
fn data_version(db: &Connection) -> Result<i64> {
    Ok(db.pragma_query_value(None, "data_version", |r| r.get(0))?)
}

fn require_revision(db: &Connection, expected: i64) -> Result<()> {
    if data_version(db)? != expected {
        return Err("another writer changed this notebook; save a separate copy".into());
    }
    Ok(())
}

impl EditorFile {
    fn open(book: &Notebook, identity: Identity) -> Result<Self> {
        let db = book.connect(true).or_else(|_| book.connect(false))?;
        let file = Self { version: data_version(&db)?, db, identity, saved: None };
        file.check_path(&book.path)?;
        Ok(file)
    }
    fn check_path(&self, path: &Path) -> Result<()> {
        if self.identity != Identity::from_path(path)? {
            return Err("the notebook file was replaced; save a separate copy".into());
        }
        Ok(())
    }
    fn check_revision(&self, path: &Path) -> Result<()> {
        self.check_path(path)?;
        require_revision(&self.db, self.version)
    }

    pub(super) fn write<T>(&mut self, path: &Path, action: impl FnOnce(&mut Writer<'_>) -> Result<T>) -> Result<T> {
        self.check_path(path)?;
        let tx = self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        // data_version detects other connections' commits, never our own. Check it
        // only after acquiring the write transaction on the original connection.
        require_revision(&tx, self.version)?;
        // A failed write leaves the file and what is known about it as they were.
        let mut writer = Writer { tx: &tx, saved: self.saved.clone() };
        let value = action(&mut writer)?;
        let saved = writer.saved;
        if self.identity != Identity::from_path(path)? {return Err("the notebook moved during save".into());}
        tx.commit()?;
        self.saved = saved;
        Ok(value)
    }

    pub(super) fn backup_to(&mut self, path: &Path, output: &mut Connection) -> Result<()> {
        self.check_path(path)?;
        let tx = self.db.transaction()?;
        // Check and copy on the original connection in the same read transaction.
        // A later rename cannot redirect the backup to a different database.
        require_revision(&tx, self.version)?;
        Notebook::backup_to(&tx, output)
    }
}
impl Notebook {
    /// An explicit Save on an unmodified editor must still refer to the
    /// revision the user sees. This needs no write lock or page decoding.
    pub fn verify_editor_revision(&self) -> Result<()> {
        let editor = self.editor.as_ref().ok_or("missing editor file")?;
        editor.lock().map_err(|_| "notebook lock poisoned")?.check_revision(&self.path)
    }

    // An open editor retains its original file even if its path moves.
    // Read-only path handles, used by importers and standalone checks, resolve on demand.
    pub(super) fn read<T>(&self, action: impl FnOnce(&Transaction<'_>) -> Result<T>) -> Result<T> {
        let read = |db: &mut Connection| action(&db.transaction()?);
        match &self.editor {
            Some(editor) => read(&mut editor.lock().map_err(|_| "notebook lock poisoned")?.db),
            None => read(&mut self.connect(false)?),
        }
    }

    /// Copy operations must see the editor's exact revision, not a peer's edits.
    pub(super) fn read_current<T>(&self, action: impl FnOnce(&Transaction<'_>) -> Result<T>) -> Result<T> {
        if let Some(editor) = &self.editor {
            let mut file = editor.lock().map_err(|_| "notebook lock poisoned")?;
            file.check_path(&self.path)?;
            let version = file.version;
            let tx = file.db.transaction()?;
            active_id(&tx)?;
            require_revision(&tx, version)?;
            action(&tx)
        } else {
            self.read(action)
        }
    }

    pub fn open_editor(path: &Path) -> Result<(Self, Page)> {
        let mut book = Self { path: path.into(), editor: None };
        let mut file = EditorFile::open(&book, Identity::from_path(path)?)?;
        let tx = file.db.transaction()?;
        let id = active_id(&tx)?;
        require_visible_page(&tx, id)?;
        let page = read_page(&tx, id)?;
        let version = data_version(&tx)?;
        tx.commit()?;
        file.version = version;
        file.saved = Some((page.info.id, page.document.clone()));
        book.editor = Some(Arc::new(Mutex::new(file)));
        Ok((book, page))
    }
    /// Claims an unused path for a new notebook.
    pub fn first_editor_save(path: &Path, label: &NotebookLabel, doc: &Document) -> Result<Self> {
        doc.validate()?;
        let mut book = Self {path:path.into(),editor:None};
        let claimed = Identity::from_file(std::fs::OpenOptions::new().write(true).create_new(true).open(path)?)?;
        let result = (|| {
            let mut db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
            db.pragma_update(None, "foreign_keys", true)?;
            let identity = Identity::from_path(path)?;
            if identity != claimed {return Err("new notebook was replaced".into());}
            let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
            init_notebook(&tx, label, PageLayout::default(), doc)?;
            tx.commit()?;
            let saved = Some((PageId::FIRST, doc.clone()));
            Ok(EditorFile { version: data_version(&db)?, db, identity, saved })
        })();
        match result {
            Ok(file) => {book.editor=Some(Arc::new(Mutex::new(file)));Ok(book)}
            Err(error) => {if Identity::from_path(path).is_ok_and(|id| id==claimed) {let _=std::fs::remove_file(path);}Err(error)}
        }
    }
    /// Copy the originally opened file, including inactive pages. Overlay the
    /// pending page on the copy, even if the primary moved or a peer changed it.
    /// If a peer deleted the page, restore its identity in the copy only.
    pub fn recovery_copy(&self, path: &Path, page: PageInfo, doc: &Document) -> Result<()> {
        doc.validate()?;
        let editor = self.editor.as_ref().ok_or("missing editor file")?;
        Self::copy_database(path, |output| {
            let file = editor.lock().map_err(|_| "notebook lock poisoned")?;
            Self::backup_to(&file.db, output)
        }, |copy| copy.write(|tx| {
            let catalog = read_catalog(tx)?;
            let info = if let Some(entry) = catalog.pages.iter().find(|entry| entry.id == page.id) {
                PageInfo { id: entry.id, layout: entry.layout }
            } else {
                if catalog.pages.len() >= MAX_PAGES {
                    return Err("notebook page count exceeds limit".into());
                }
                // Restore this logical page (not a new copy of another page).
                // Its original ID keeps notebook-local links meaningful.
                tx.execute(
                    "INSERT INTO page (id,position,title,layout,data) VALUES (?1,?2,'',?3,'')",
                    params![page.id.0, catalog.pages.len(), encode_layout(page.layout)?],
                )?;
                page
            };
            tx.save_page(info.id,doc)?;
            store_page_hidden(tx, info.id, false)?;
            tx.select(&Page{info,document:doc.clone()})
        }))
    }
}
/// A shared read revision. Under rollback journaling detach to temporary disk on
/// the rendering worker before decoding the first inactive page. WAL readers can
/// continue streaming the original pinned revision while another writer commits.
pub struct NotebookReadSnapshot { db: Connection, detach: bool }
impl Notebook {
    pub fn read_snapshot(&self) -> Result<NotebookReadSnapshot> {
        // Take the editor lock before starting a rollback-journal reader. A writer
        // holding this lock can otherwise wait for that same reader to release it.
        let editor = self.editor.as_ref().map(|editor| editor.lock())
            .transpose().map_err(|_| "notebook lock poisoned")?;
        let db=self.connect(false)?;
        db.execute_batch("BEGIN DEFERRED")?;
        // The first read is what pins the revision.
        active_id(&db)?;
        // Pin the reader first. Compare data_version on the original connection,
        // where the editor's baseline was recorded. Otherwise a peer can change
        // both pages and leave an export mixing old active and new sibling data.
        if let Some(editor) = editor { editor.check_revision(&self.path)?; }
        let mode:String=db.pragma_query_value(None,"journal_mode",|r|r.get(0))?;
        Ok(NotebookReadSnapshot {db,detach:mode!="wal"})
    }
}
impl NotebookReadSnapshot {
    pub fn page(&mut self, id: PageId) -> Result<Page> {
        if self.detach {
            let mut temp=Connection::open("")?;
            if !matches!(Backup::new(&self.db,&mut temp)?.step(-1)?,StepResult::Done){return Err("could not freeze source pages".into());}
            self.db=temp;self.detach=false;
        }
        read_page(&self.db,id)
    }
}
