use super::{version, Notebook};
use crate::Result;
use rusqlite::{params, Connection};

const MAX_DESTINATIONS: usize = 512;
const MAX_LABEL: usize = 256;
const MAX_PROVIDER: usize = 96;
/// Size limit of provider-owned encoded payload, in bytes.
pub const MAX_DESTINATION_PAYLOAD: usize = 8192;

/// A notebook-local destination. Only the matching provider interprets payloads;
/// notebook storage retains even unavailable providers and newer schema versions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedDestination {
    pub id: i64,
    pub label: String,
    pub provider: String,
    pub schema: u32,
    pub payload: String,
}

fn validate_label(label: &str) -> Result<()> {
    if label.trim().is_empty() || label.len() > MAX_LABEL || label.chars().any(char::is_control) {
        return Err("invalid saved destination label".into());
    }
    Ok(())
}

fn validate(label: &str, provider: &str, schema: u32, payload: &str) -> Result<()> {
    validate_label(label)?;
    if provider.is_empty() || provider.len() > MAX_PROVIDER
        || !provider.as_bytes()[0].is_ascii_lowercase()
        || !provider.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'.' | b'-' | b'_'))
        || schema == 0 || payload.is_empty() || payload.len() > MAX_DESTINATION_PAYLOAD
    {
        return Err("invalid saved destination metadata".into());
    }
    Ok(())
}

fn exists(db: &Connection) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name='notebook_destination')",
        [], |row| row.get(0),
    )?)
}

// Check byte lengths in SQLite before allocating Rust strings from untrusted files.
const SELECT: &str = "SELECT id,
 CASE WHEN length(CAST(label AS BLOB)) <= 256 THEN label END,
 CASE WHEN length(CAST(provider AS BLOB)) <= 96 THEN provider END,
 schema_version,
 CASE WHEN length(CAST(payload AS BLOB)) <= 8192 THEN payload END
 FROM notebook_destination";

fn row_destination(row: &rusqlite::Row<'_>) -> rusqlite::Result<SavedDestination> {
    Ok(SavedDestination {
        id: row.get(0)?,
        label: row.get(1)?,
        provider: row.get(2)?,
        schema: row.get(3)?,
        payload: row.get(4)?,
    })
}

fn checked(destination: SavedDestination) -> Result<SavedDestination> {
    if destination.id <= 0 {
        return Err("invalid saved destination ID".into());
    }
    validate(&destination.label, &destination.provider, destination.schema, &destination.payload)?;
    Ok(destination)
}

impl Notebook {
    pub fn saved_destinations(&self) -> Result<Vec<SavedDestination>> {
        self.read(|tx| {
            version(tx)?;
            if !exists(tx)? {
                return Ok(Vec::new());
            }
            let mut stmt = tx.prepare(&format!("{SELECT} ORDER BY id LIMIT ?1"))?;
            let mut destinations = Vec::new();
            for row in stmt.query_map([MAX_DESTINATIONS + 1], row_destination)? {
                if destinations.len() == MAX_DESTINATIONS {
                    return Err("too many saved destinations".into());
                }
                destinations.push(checked(row?)?);
            }
            Ok(destinations)
        })
    }

    pub fn saved_destination(&self, id: i64) -> Result<SavedDestination> {
        self.read(|tx| {
            version(tx)?;
            if id <= 0 || !exists(tx)? {
                return Err("saved destination not found".into());
            }
            checked(tx.query_row(&format!("{SELECT} WHERE id=?1"), [id], row_destination)?)
        })
    }

    pub fn add_saved_destination(
        &self, label: &str, provider: &str, schema: u32, payload: &str,
    ) -> Result<i64> {
        validate(label, provider, schema, payload)?;
        self.write(|tx| {
            version(tx)?;
            tx.execute_batch(
                "CREATE TABLE IF NOT EXISTS notebook_destination (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    label TEXT NOT NULL,
                    provider TEXT NOT NULL,
                    schema_version INTEGER NOT NULL,
                    payload TEXT NOT NULL
                )",
            )?;
            let at_limit = tx.query_row("SELECT EXISTS(SELECT 1 FROM notebook_destination ORDER BY id LIMIT 1 OFFSET ?1)",
                [MAX_DESTINATIONS - 1], |row| row.get::<_, bool>(0))?;
            if at_limit {
                return Err("too many saved destinations".into());
            }
            tx.execute(
                "INSERT INTO notebook_destination (label,provider,schema_version,payload) VALUES (?1,?2,?3,?4)",
                params![label, provider, schema, payload],
            )?;
            Ok(tx.last_insert_rowid())
        })
    }

    pub fn rename_saved_destination(&self, id: i64, label: &str) -> Result<()> {
        validate_label(label)?;
        self.write(|tx| {
            version(tx)?;
            if id <= 0 || !exists(tx)? || tx.execute(
                "UPDATE notebook_destination SET label=?1 WHERE id=?2", params![label, id],
            )? != 1 {
                return Err("saved destination not found".into());
            }
            Ok(())
        })
    }

    pub fn remove_saved_destination(&self, id: i64) -> Result<()> {
        self.write(|tx| {
            version(tx)?;
            if id <= 0 || !exists(tx)? || tx.execute(
                "DELETE FROM notebook_destination WHERE id=?1", [id],
            )? != 1 {
                return Err("saved destination not found".into());
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notebook::{PageId, PageLayout};
    use std::{path::PathBuf, time::{SystemTime, UNIX_EPOCH}};

    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let time = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
            Self(std::env::temp_dir().join(format!("canvas-destinations-{}-{time}.canvas",std::process::id())))
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) { let _ = std::fs::remove_file(&self.0); }
    }

    #[test]
    fn saved_destinations_survive_reopen_snapshot_relabel_and_page_reorder() -> Result<()> {
        let path = Fixture::new();
        let copy = Fixture::new();
        let layout = PageLayout::default();
        let book = Notebook::create(&path.0, layout)?;
        assert!(book.saved_destinations()?.is_empty());
        assert!(!exists(&book.connect(false)?)?);
        let first = PageId::FIRST;
        let second = book.append_page(first, None, layout)?.info.id;
        let payload = format!("{{ \"page_id\" : \"{}\" }}", second.get());
        let bookmark = book.add_saved_destination("Old title", "canvas.viewport", 1, &payload)?;
        // Not interpreted as a known kind, nor rewritten, altered, or skipped.
        let opaque = "something not necessarily JSON";
        let unknown = book.add_saved_destination("Future", "external.widget.v4", 732, opaque)?;
        book.move_page(second, second, first)?;
        book.rename_saved_destination(bookmark, "New title")?;
        book.snapshot_to(&copy.0)?;
        for restored in [Notebook::open(&path.0)?, Notebook::open(&copy.0)?] {
            assert_eq!(restored.catalog()?.pages[0].id, second);
            assert_eq!(restored.saved_destination(bookmark)?, SavedDestination {
                id: bookmark, label: "New title".into(), provider: "canvas.viewport".into(), schema: 1, payload: payload.clone()
            });
            assert_eq!(restored.saved_destination(unknown)?.payload, opaque);
        }
        book.remove_saved_destination(bookmark)?;
        assert!(book.saved_destination(bookmark).is_err());
        let added = book.add_saved_destination("Later", "canvas.viewport", 1, &payload)?;
        assert!(added > unknown);
        assert!(book.add_saved_destination("", "canvas.viewport", 1, &payload).is_err());
        assert!(book.add_saved_destination("large", "canvas.viewport", 1, &"x".repeat(MAX_DESTINATION_PAYLOAD+1)).is_err());
        assert!(book.add_saved_destination("invalid", "INVALID", 0, &payload).is_err());
        Ok(())
    }
    #[test]
    fn oversized_imported_rows_and_overflowing_catalogs_are_rejected() -> Result<()> {
        let path = Fixture::new();
        let book = Notebook::create(&path.0, PageLayout::default())?;
        let row = book.add_saved_destination("Only row", "canvas.external", 1, "{}")?;
        book.write(|tx| {
            tx.execute(
                "UPDATE notebook_destination SET payload=?1 WHERE id=?2",
                params!["x".repeat(MAX_DESTINATION_PAYLOAD + 1), row],
            )?;
            Ok(())
        })?;
        assert!(book.saved_destination(row).is_err());
        assert!(book.saved_destinations().is_err());
        // Remove remains possible without reading or interpreting a bad row.
        book.remove_saved_destination(row)?;
        book.write(|tx| {
            tx.execute(
                "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<?1)
                 INSERT INTO notebook_destination (label,provider,schema_version,payload)
                 SELECT 'Imported', 'canvas.external', 1, '{}' FROM n",
                [MAX_DESTINATIONS],
            )?;
            Ok(())
        })?;
        assert_eq!(book.saved_destinations()?.len(), MAX_DESTINATIONS);
        assert!(book.add_saved_destination("Too many", "canvas.external", 1, "{}").is_err());
        book.write(|tx| {
            tx.execute(
                "INSERT INTO notebook_destination (label,provider,schema_version,payload)
                 VALUES ('Overflow', 'canvas.external', 1, '{}')",
                [],
            )?;
            Ok(())
        })?;
        assert!(book.saved_destinations().is_err());
        Ok(())
    }

    #[test]
    fn legacy_destination_writes_stay_legacy_and_survive_later_promotion() -> Result<()> {
        let path = Fixture::new();
        let copy = Fixture::new();
        let document = crate::Document::default();
        crate::save(&path.0, &document)?;
        let book = Notebook::open(&path.0)?;
        let legacy = version(&book.connect(false)?)?;
        assert!(legacy < super::super::FORMAT);
        assert!(book.saved_destinations()?.is_empty());
        let bookmark = book.add_saved_destination("One", "canvas.viewport", 1, "{\"page_id\":\"1\"}")?;
        assert_eq!(version(&book.connect(false)?)?, legacy);
        book.snapshot_to(&copy.0)?;
        let side = Notebook::open(&copy.0)?;
        assert_eq!(side.active_page()?.document, document);
        assert_eq!(version(&side.connect(false)?)?, legacy);
        assert_eq!(side.saved_destination(bookmark)?, book.saved_destination(bookmark)?);
        side.rename_saved_destination(bookmark, "Only copy")?;
        assert_eq!(book.saved_destination(bookmark)?.label, "One");
        side.append_page(PageId::FIRST, None, PageLayout::default())?;
        assert_eq!(side.saved_destination(bookmark)?.label, "Only copy");
        assert_eq!(version(&side.connect(false)?)?, super::super::FORMAT);
        Ok(())
    }

}
