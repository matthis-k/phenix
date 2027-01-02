//! The tables of a notebook file. docs/notebook-storage.md describes them.
use super::*;
use crate::{Asset, Layer, MeasurementSettings, NamedPalette, Object, PaintCatalog};
use rusqlite::OptionalExtension;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Deref;

/// Marks the file as a Canvas notebook: "Phnx".
const APPLICATION: i64 = 0x5068_6e78;
const FORMAT: i64 = 2;
/// Limits one row, so that a damaged file cannot ask for any amount of memory.
const MAX_ROW: usize = 64 * 1024 * 1024;
const MAX_ASSET: u64 = 128 * 1024 * 1024;
const MAX_PAGE_ASSETS: u64 = 256 * 1024 * 1024;
/// Room between two objects for later ones, without renumbering the others.
const GAP: i64 = 1 << 20;

const SCHEMA: &str = "
CREATE TABLE notebook (
    one INTEGER PRIMARY KEY CHECK(one=1),
    id TEXT NOT NULL,
    title TEXT NOT NULL,
    active INTEGER NOT NULL REFERENCES page(id)
);
CREATE TABLE page (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    position INTEGER NOT NULL,
    title TEXT NOT NULL,
    bookmarked INTEGER NOT NULL DEFAULT 0,
    hidden INTEGER NOT NULL DEFAULT 0 CHECK(hidden IN (0,1)),
    layout TEXT NOT NULL,
    data TEXT NOT NULL
);
CREATE TABLE object (
    page INTEGER NOT NULL REFERENCES page(id),
    id INTEGER NOT NULL,
    position INTEGER NOT NULL,
    type TEXT NOT NULL,
    version INTEGER NOT NULL,
    data TEXT NOT NULL,
    PRIMARY KEY (page,id)
) WITHOUT ROWID;
CREATE INDEX object_order ON object(page,position);
CREATE TABLE content (id INTEGER PRIMARY KEY, data BLOB NOT NULL);
CREATE TABLE asset (
    page INTEGER NOT NULL REFERENCES page(id),
    id INTEGER NOT NULL,
    mime TEXT NOT NULL,
    content INTEGER NOT NULL REFERENCES content(id),
    PRIMARY KEY (page,id)
) WITHOUT ROWID;
CREATE TABLE resource (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    mime TEXT NOT NULL,
    url TEXT NOT NULL,
    content INTEGER REFERENCES content(id)
);
CREATE TABLE destination (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    label TEXT NOT NULL,
    provider TEXT NOT NULL,
    schema_version INTEGER NOT NULL,
    payload TEXT NOT NULL
);";

pub(super) fn require_format(db: &Connection) -> Result<()> {
    let pragma = |name| db.pragma_query_value(None, name, |row| row.get::<_, i64>(0));
    // The first read fails if the file is not SQLite at all.
    let application = match pragma("application_id") {
        Err(rusqlite::Error::SqliteFailure(error, _)) if error.code == rusqlite::ErrorCode::NotADatabase => 0,
        other => other?,
    };
    if application != APPLICATION {
        let old = db.query_row("SELECT 1 FROM sqlite_schema WHERE type='table' AND name='document'", [], |_| Ok(()));
        return Err(if old.is_ok() {
            "This notebook was made by an older version of Canvas, which this version cannot open. The file is unchanged."
        } else {
            "This file is not a Canvas notebook."
        }.into());
    }
    if !(1..=FORMAT).contains(&pragma("user_version")?) {
        return Err("This notebook was made by a newer version of Canvas. Update Canvas to open it.".into());
    }
    Ok(())
}

pub(super) fn new_id(db: &Connection) -> Result<String> {
    Ok(db.query_row("SELECT lower(hex(randomblob(16)))", [], |row| row.get(0))?)
}

/// Fills an empty file.
pub(super) fn init_notebook(tx: &Transaction<'_>, label: &NotebookLabel, layout: PageLayout, document: &Document) -> Result<()> {
    tx.execute_batch(SCHEMA)?;
    tx.pragma_update(None, "application_id", APPLICATION)?;
    tx.pragma_update(None, "user_version", FORMAT)?;
    let page = insert_page_after(tx, None, layout, "", document)?;
    tx.execute("INSERT INTO notebook VALUES (1,?1,?2,?3)", params![label.id, label.title, page.0])?;
    Ok(())
}

/// The page an editor has open, as the file holds it.
pub(super) type Saved = Option<(PageId, Document)>;

/// A write transaction. It knows the open page's last saved state, so that
/// saving touches only the objects that differ from it.
pub(super) struct Writer<'a> {
    pub tx: &'a Transaction<'a>,
    pub saved: Saved,
}

impl<'a> Deref for Writer<'a> {
    type Target = Transaction<'a>;
    fn deref(&self) -> &Self::Target { self.tx }
}

impl Writer<'_> {
    pub fn save_page(&mut self, id: PageId, document: &Document) -> Result<()> {
        let saved = self.saved.take().filter(|(page, _)| *page == id).map(|(_, document)| document);
        write_page(self.tx, id, document, saved.as_ref())?;
        self.saved = Some((id, document.clone()));
        Ok(())
    }

    pub fn select(&mut self, page: &Page) -> Result<()> {
        self.tx.execute("UPDATE notebook SET active=?1", [page.info.id.0])?;
        self.saved = Some((page.info.id, page.document.clone()));
        Ok(())
    }
}

fn checked_id(value: i64) -> Result<PageId> {
    PageId::new(value).ok_or_else(|| "invalid notebook page ID".into())
}

pub(super) fn active_id(db: &Connection) -> Result<PageId> {
    checked_id(db.query_row("SELECT active FROM notebook", [], |r| r.get(0))?)
}

pub(super) fn require_active(db: &Connection, id: PageId) -> Result<()> {
    if active_id(db)? != id {
        return Err("active notebook page changed".into());
    }
    Ok(())
}

pub(super) fn encode_layout(layout: PageLayout) -> Result<String> {
    layout.validate()?;
    Ok(serde_json::to_string(&layout)?)
}

fn decode_layout(text: &str) -> Result<PageLayout> {
    let layout: PageLayout = serde_json::from_str(text)?;
    layout.validate()?;
    Ok(layout)
}

fn has_hidden_column(db: &Connection) -> Result<bool> {
    Ok(db.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))? >= 2)
}

pub(super) fn require_visible_page(db: &Connection, id: PageId) -> Result<()> {
    let hidden = if has_hidden_column(db)? { "hidden" } else { "0" };
    let value: bool = db.query_row(&format!("SELECT {hidden} FROM page WHERE id=?1"),
        [id.0], |row| row.get(0)).optional()?.ok_or("notebook page is missing")?;
    if value { return Err("unhide this page before opening it".into()); }
    Ok(())
}

pub(super) fn store_page_hidden(tx: &Transaction<'_>, id: PageId, hidden: bool) -> Result<()> {
    if !has_hidden_column(tx)? {
        if !hidden { return Ok(()); }
        // Upgrade only when visibility is first used; old readers must not
        // silently treat a hidden page as visible. DDL rolls back with the edit.
        tx.execute_batch("ALTER TABLE page ADD COLUMN hidden INTEGER NOT NULL DEFAULT 0 CHECK(hidden IN (0,1))")?;
        tx.pragma_update(None, "user_version", FORMAT)?;
    }
    changed_page(tx.execute("UPDATE page SET hidden=?1 WHERE id=?2", params![hidden, id.0])?)
}

pub(super) fn read_catalog(db: &Connection) -> Result<PageCatalog> {
    let active = active_id(db)?;
    let hidden = if has_hidden_column(db)? { "hidden" } else { "0" };
    let mut query = db.prepare(&format!(
        "SELECT id, CASE WHEN octet_length(layout)<=?1 THEN layout END,
                CASE WHEN octet_length(title)<=?2 THEN title END, bookmarked, {hidden},
                CASE WHEN octet_length(data)<=?4 AND json_valid(data)
                     AND json_type(data,'$.paint_catalog.page_pattern.id')='text'
                     THEN json_extract(data,'$.paint_catalog.page_pattern.id') END
         FROM page ORDER BY position,id LIMIT ?3"))?;
    let mut rows = query.query(params![MAX_LAYOUT, MAX_TITLE * 4, MAX_PAGES + 1, MAX_ROW])?;
    let mut pages = Vec::new();
    while let Some(row) = rows.next()? {
        if pages.len() == MAX_PAGES {
            return Err("notebook page count exceeds limit".into());
        }
        pages.push(PageEntry {
            id: checked_id(row.get(0)?)?,
            layout: decode_layout(&row.get::<_, String>(1)?)?,
            title: row.get(2)?,
            bookmarked: row.get(3)?,
            hidden: row.get(4)?,
            pattern: row.get::<_, Option<String>>(5)?.filter(|id| id.len() <= 128),
        });
    }
    if !pages.iter().any(|page| page.id == active && !page.hidden) {
        return Err("active notebook page is missing or hidden".into());
    }
    Ok(PageCatalog { active, pages })
}

pub(super) fn page_order(db: &Connection) -> Result<Vec<PageId>> {
    let mut query = db.prepare("SELECT id FROM page ORDER BY position,id")?;
    let rows = query.query_map([], |row| row.get(0))?;
    rows.map(|id| checked_id(id?)).collect()
}

pub(super) fn store_page_order(db: &Connection, order: &[PageId]) -> Result<()> {
    let mut update = db.prepare("UPDATE page SET position=?1 WHERE id=?2 AND position<>?1")?;
    for (index, id) in order.iter().enumerate() {
        update.execute(params![index, id.0])?;
    }
    Ok(())
}

/// Without an anchor the page goes to the end.
pub(super) fn insert_page_after(
    db: &Connection, after: Option<PageId>, layout: PageLayout, title: &str, document: &Document,
) -> Result<PageId> {
    let mut order = page_order(db)?;
    if order.len() >= MAX_PAGES {
        return Err("notebook page count exceeds limit".into());
    }
    let at = match after {
        Some(anchor) => order.iter().position(|id| *id == anchor).ok_or("anchor page is missing")? + 1,
        None => order.len(),
    };
    db.execute("INSERT INTO page (position,title,layout,data) VALUES (?1,?2,?3,'')",
        params![order.len(), title, encode_layout(layout)?])?;
    let id = checked_id(db.last_insert_rowid())?;
    order.insert(at, id);
    store_page_order(db, &order)?;
    write_page(db, id, document, None)?;
    Ok(id)
}

/// Put a deleted page back under its own ID. The caller stores the order.
pub(super) fn insert_page_as(tx: &Transaction<'_>, entry: &PageEntry, document: &Document) -> Result<()> {
    if page_order(tx)?.len() >= MAX_PAGES {
        return Err("notebook page count exceeds limit".into());
    }
    tx.execute("INSERT INTO page (id,position,title,bookmarked,layout,data) VALUES (?1,?2,?3,?4,?5,'')",
        params![entry.id.0, MAX_PAGES, entry.title, entry.bookmarked, encode_layout(entry.layout)?])?;
    if entry.hidden { store_page_hidden(tx, entry.id, true)?; }
    write_page(tx, entry.id, document, None)
}

/// What a page holds beside its objects and assets.
#[derive(Serialize, Deserialize)]
struct PageData {
    next_id: u64,
    layers: Arc<Vec<Layer>>,
    #[serde(default)]
    measurement: MeasurementSettings,
    #[serde(default, skip_serializing_if = "NamedPalette::is_empty")]
    named_palette: NamedPalette,
    #[serde(default, skip_serializing_if = "PaintCatalog::is_empty")]
    paint_catalog: PaintCatalog,
}

fn encode(value: &impl Serialize) -> Result<String> {
    let text = serde_json::to_string(value)?;
    if text.len() > MAX_ROW {
        return Err("this object is too large to save".into());
    }
    Ok(text)
}

/// An object without what has a column of its own.
fn encode_object(object: &Object) -> Result<String> {
    let mut value = serde_json::to_value(object)?;
    let fields = value.as_object_mut().ok_or("invalid object")?;
    for column in ["id", "type_id", "schema"] {
        fields.remove(column);
    }
    encode(&value)
}

fn decode_object(id: u64, type_id: String, version: u32, data: &str) -> Result<Object> {
    let mut value: Value = serde_json::from_str(data)?;
    let fields = value.as_object_mut().ok_or("invalid object")?;
    fields.insert("id".into(), id.into());
    fields.insert("type_id".into(), type_id.into());
    fields.insert("schema".into(), version.into());
    Ok(serde_json::from_value(value)?)
}

/// Writes the rows that differ. `saved` is what the file holds, if known.
fn write_page(db: &Connection, page: PageId, document: &Document, saved: Option<&Document>) -> Result<()> {
    let data = encode(&PageData {
        next_id: document.next_id,
        layers: document.layers.clone(),
        measurement: document.measurement,
        named_palette: document.named_palette.clone(),
        paint_catalog: document.paint_catalog.clone(),
    })?;
    if db.execute("UPDATE page SET data=?1 WHERE id=?2 AND data<>?1", params![data, page.0])? == 0 {
        db.query_row("SELECT 1 FROM page WHERE id=?1", [page.0], |_| Ok(())).optional()?
            .ok_or("notebook page is missing")?;
    }
    write_objects(db, page, document, saved)?;
    write_assets(db, page, document, saved)
}

fn write_objects(db: &Connection, page: PageId, document: &Document, saved: Option<&Document>) -> Result<()> {
    let objects = document.objects();
    let stored: HashMap<u64, i64> = {
        // The index holds both columns, so this does not read the objects.
        let mut query = db.prepare("SELECT id,position FROM object INDEXED BY object_order WHERE page=?1")?;
        let rows = query.query_map([page.0], |row| Ok((row.get(0)?, row.get(1)?)))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    let present: HashSet<u64> = objects.iter().map(|object| object.id).collect();
    let mut delete = db.prepare("DELETE FROM object WHERE page=?1 AND id=?2")?;
    for id in stored.keys().filter(|id| !present.contains(id)) {
        delete.execute(params![page.0, id])?;
    }
    let before: HashMap<u64, &Object> = saved.iter()
        .flat_map(|document| document.objects()).map(|object| (object.id, object)).collect();
    let positions = place(&objects.iter().map(|object| stored.get(&object.id).copied()).collect::<Vec<_>>());
    let mut insert = db.prepare("INSERT INTO object VALUES (?1,?2,?3,?4,?5,?6)")?;
    let mut update = db.prepare(
        "UPDATE object SET type=?3,version=?4,data=?5 WHERE page=?1 AND id=?2
         AND (type<>?3 OR version<>?4 OR data<>?5)")?;
    let mut reorder = db.prepare("UPDATE object SET position=?3 WHERE page=?1 AND id=?2")?;
    for (object, position) in objects.iter().zip(positions) {
        let Some(old) = stored.get(&object.id) else {
            insert.execute(params![page.0, object.id, position, object.type_id, object.schema, encode_object(object)?])?;
            continue;
        };
        if before.get(&object.id).is_none_or(|before| *before != object) {
            update.execute(params![page.0, object.id, object.type_id, object.schema, encode_object(object)?])?;
        }
        if *old != position {
            reorder.execute(params![page.0, object.id, position])?;
        }
    }
    Ok(())
}

/// Increasing positions for objects in paint order. It keeps as many of the
/// stored positions as possible.
fn place(stored: &[Option<i64>]) -> Vec<i64> {
    // The longest increasing run of stored positions stays.
    let mut ends: Vec<usize> = Vec::new();
    let mut previous = vec![usize::MAX; stored.len()];
    for (index, position) in stored.iter().enumerate() {
        let Some(position) = position else { continue };
        let length = ends.partition_point(|&end| stored[end].is_some_and(|end| end < *position));
        if length > 0 { previous[index] = ends[length - 1]; }
        if length == ends.len() { ends.push(index) } else { ends[length] = index }
    }
    let mut result = vec![None; stored.len()];
    let mut kept = ends.last().copied().unwrap_or(usize::MAX);
    while let Some(position) = stored.get(kept) {
        result[kept] = *position;
        kept = previous[kept];
    }
    let mut index = 0;
    while index < result.len() {
        if result[index].is_some() { index += 1; continue; }
        let end = (index..result.len()).find(|&next| result[next].is_some()).unwrap_or(result.len());
        let count = (end - index) as i64;
        let low = index.checked_sub(1).and_then(|before| result[before]);
        let high = result.get(end).copied().flatten();
        let (start, step) = match (low, high) {
            (Some(low), Some(high)) => (low, (high - low) / (count + 1)),
            (None, Some(high)) => (high - GAP * (count + 1), GAP),
            (low, None) => (low.unwrap_or(0), GAP),
        };
        if step == 0 {
            return (1..=stored.len() as i64).map(|n| n * GAP).collect();
        }
        for (n, slot) in result[index..end].iter_mut().enumerate() {
            *slot = Some(start + step * (n as i64 + 1));
        }
        index = end;
    }
    result.into_iter().flatten().collect()
}

/// The same bytes are stored once, however many pages and resources use them.
pub(super) fn store_content(db: &Connection, bytes: &[u8]) -> Result<i64> {
    let known = db.query_row("SELECT id FROM content WHERE length(data)=?1 AND data=?2",
        params![bytes.len(), bytes], |row| row.get(0)).optional()?;
    if let Some(id) = known { return Ok(id); }
    db.execute("INSERT INTO content (data) VALUES (?1)", [bytes])?;
    Ok(db.last_insert_rowid())
}

pub(super) fn drop_unused_content(db: &Connection) -> Result<()> {
    db.execute(
        "DELETE FROM content WHERE id NOT IN
         (SELECT content FROM asset UNION SELECT content FROM resource WHERE content IS NOT NULL)", [])?;
    Ok(())
}

fn write_assets(db: &Connection, page: PageId, document: &Document, saved: Option<&Document>) -> Result<()> {
    let stored: BTreeMap<u64, (String, i64)> = {
        let mut query = db.prepare("SELECT id,mime,content FROM asset WHERE page=?1")?;
        let rows = query.query_map([page.0], |row| Ok((row.get(0)?, (row.get(1)?, row.get(2)?))))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    let mut freed = false;
    for id in stored.keys().filter(|id| document.asset(**id).is_none()) {
        db.execute("DELETE FROM asset WHERE page=?1 AND id=?2", params![page.0, id])?;
        freed = true;
    }
    for (id, asset) in document.assets() {
        let known = stored.get(&id);
        if known.is_some() && saved.and_then(|saved| saved.asset(id)) == Some(asset) { continue; }
        let content = store_content(db, &asset.bytes)?;
        if known.is_some_and(|(mime, old)| *mime == asset.mime && *old == content) { continue; }
        db.execute(
            "INSERT INTO asset VALUES (?1,?2,?3,?4)
             ON CONFLICT(page,id) DO UPDATE SET mime=excluded.mime,content=excluded.content",
            params![page.0, id, asset.mime, content])?;
        freed |= known.is_some();
    }
    if freed { drop_unused_content(db)?; }
    Ok(())
}

pub(super) fn read_page(db: &Connection, id: PageId) -> Result<Page> {
    let (layout, data): (String, String) = db.query_row(
        "SELECT CASE WHEN octet_length(layout)<=?2 THEN layout END,
                CASE WHEN octet_length(data)<=?3 THEN data END FROM page WHERE id=?1",
        params![id.0, MAX_LAYOUT, MAX_ROW], |row| Ok((row.get(0)?, row.get(1)?)),
    ).optional()?.ok_or("notebook page is missing")?;
    let data: PageData = serde_json::from_str(&data)?;
    let mut objects = Vec::new();
    let mut query = db.prepare(
        "SELECT id,type,version,CASE WHEN octet_length(data)<=?2 THEN data END
         FROM object WHERE page=?1 ORDER BY position")?;
    let mut rows = query.query(params![id.0, MAX_ROW])?;
    while let Some(row) = rows.next()? {
        objects.push(decode_object(row.get(0)?, row.get(1)?, row.get(2)?, &row.get::<_, String>(3)?)?);
    }
    let (total, largest): (u64, u64) = db.query_row(
        "SELECT COALESCE(SUM(length(c.data)),0),COALESCE(MAX(length(c.data)),0)
         FROM asset a JOIN content c ON c.id=a.content WHERE a.page=?1",
        [id.0], |row| Ok((row.get(0)?, row.get(1)?)))?;
    if total > MAX_PAGE_ASSETS || largest > MAX_ASSET {
        return Err("the files on this page exceed the size limit".into());
    }
    let mut query = db.prepare("SELECT a.id,a.mime,c.data FROM asset a JOIN content c ON c.id=a.content WHERE a.page=?1")?;
    let assets = query.query_map([id.0], |row| {
        Ok((row.get(0)?, Asset { mime: row.get(1)?, bytes: row.get::<_, Vec<u8>>(2)?.into() }))
    })?.collect::<rusqlite::Result<BTreeMap<_, _>>>()?;
    let document = Document {
        next_id: data.next_id,
        layers: data.layers,
        objects: objects.into(),
        measurement: data.measurement,
        named_palette: data.named_palette,
        paint_catalog: data.paint_catalog,
        assets: Arc::new(assets),
    };
    document.validate()?;
    Ok(Page { info: PageInfo { id, layout: decode_layout(&layout)? }, document })
}

#[cfg(test)]
mod tests {
    use super::{place, GAP};

    fn moved(stored: &[Option<i64>]) -> usize {
        let placed = place(stored);
        assert_eq!(placed.len(), stored.len());
        assert!(placed.windows(2).all(|pair| pair[0] < pair[1]), "{placed:?}");
        placed.iter().zip(stored).filter(|(new, old)| **old != Some(**new)).count()
    }

    #[test]
    fn placing_changes_only_objects_that_moved() {
        assert_eq!(place(&[None, None]), [GAP, 2 * GAP]);
        assert_eq!(moved(&[Some(1), Some(5), Some(9), None]), 1, "a new object on top");
        assert_eq!(moved(&[None, Some(1), Some(5)]), 1, "a new object at the bottom");
        assert_eq!(moved(&[Some(1), None, Some(5), Some(9)]), 1, "a new object between two");
        assert_eq!(moved(&[Some(100), Some(200), Some(300), Some(1)]), 1, "one object brought to the front");
        assert_eq!(moved(&[Some(300), Some(1), Some(100), Some(200)]), 1, "one object sent to the back");
        assert_eq!(moved(&[]), 0);
        // No room left: everything is numbered again.
        assert_eq!(place(&[Some(1), None, Some(2)]), [GAP, 2 * GAP, 3 * GAP]);
    }
}
