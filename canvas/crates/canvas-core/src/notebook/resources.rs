//! Notebook-wide source files, independent of any page's placed objects.
use super::{version, Notebook};
use crate::Result;
use rusqlite::{params, Connection};
use serde::Serialize;

pub const MAX_RESOURCE_BYTES: usize = 64 * 1024 * 1024;
const MAX_TOTAL_BYTES: usize = 256 * 1024 * 1024;
const MAX_ITEMS: usize = 2048;

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct NotebookResource {
    pub id: String,
    pub name: String,
    pub mime: String,
    pub url: String,
    pub size: usize,
}

fn exists(db: &Connection) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name='notebook_resource')",
        [], |row| row.get(0),
    )?)
}

fn validate(name: &str, mime: &str, url: &str, size: usize) -> Result<()> {
    let sane = |s: &str, max| s.len() <= max && !s.chars().any(char::is_control);
    if name.trim().is_empty() || !sane(name, 512) || mime.is_empty() || !sane(mime, 128)
        || !sane(url, 4096) || size > MAX_RESOURCE_BYTES
        || (size == 0 && url.is_empty()) || (size > 0 && !url.is_empty())
    {
        return Err("invalid notebook resource".into());
    }
    Ok(())
}

impl Notebook {
    pub fn resources(&self) -> Result<Vec<NotebookResource>> {
        self.read(|tx| {
            version(tx)?;
            if !exists(tx)? { return Ok(Vec::new()); }
            let mut query = tx.prepare(
                "SELECT id, CASE WHEN length(CAST(name AS BLOB)) <= 512 THEN name END,
                        CASE WHEN length(CAST(mime AS BLOB)) <= 128 THEN mime END,
                        CASE WHEN length(CAST(url AS BLOB)) <= 4096 THEN url END, length(data)
                 FROM notebook_resource ORDER BY id DESC LIMIT ?1",
            )?;
            let mut rows = query.query([MAX_ITEMS + 1])?;
            let mut result = Vec::new();
            while let Some(row) = rows.next()? {
                if result.len() >= MAX_ITEMS { return Err("too many notebook resources".into()); }
                let id: i64 = row.get(0)?;
                if id <= 0 { return Err("invalid notebook resource identifier".into()); }
                let entry = NotebookResource {
                    id: id.to_string(), name: row.get(1)?, mime: row.get(2)?,
                    url: row.get(3)?, size: row.get(4)?,
                };
                validate(&entry.name, &entry.mime, &entry.url, entry.size)?;
                result.push(entry);
            }
            Ok(result)
        })
    }

    pub fn add_resource(&self, name: &str, mime: &str, url: &str, bytes: &[u8]) -> Result<i64> {
        validate(name, mime, url, bytes.len())?;
        self.write(|tx| {
            version(tx)?;
            tx.execute_batch(
                "CREATE TABLE IF NOT EXISTS notebook_resource (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    name TEXT NOT NULL, mime TEXT NOT NULL, url TEXT NOT NULL, data BLOB NOT NULL
                )",
            )?;
            if let Some(id) = tx.query_row(
                "SELECT MIN(id) FROM notebook_resource WHERE mime=?1 AND url=?2 AND length(data)=?3 AND data=?4",
                params![mime, url, bytes.len(), bytes], |row| row.get::<_, Option<i64>>(0),
            )? { return Ok(id); }
            let (count, total): (usize,usize) = tx.query_row(
                "SELECT COUNT(*), COALESCE(SUM(length(data)), 0) FROM notebook_resource",
                [], |row| Ok((row.get(0)?,row.get(1)?)),
            )?;
            if count >= MAX_ITEMS || total.saturating_add(bytes.len()) > MAX_TOTAL_BYTES {
                return Err("notebook resource library is full".into());
            }
            tx.execute(
                "INSERT INTO notebook_resource(name,mime,url,data) VALUES (?1,?2,?3,?4)",
                params![name, mime, url, bytes],
            )?;
            Ok(tx.last_insert_rowid())
        })
    }

    pub fn resource_bytes(&self, id: i64) -> Result<Vec<u8>> {
        self.read(|tx| {
            version(tx)?;
            if id <= 0 || !exists(tx)? { return Err("resource not found".into()); }
            Ok(tx.query_row(
                "SELECT data FROM notebook_resource WHERE id=?1 AND length(data) BETWEEN 1 AND ?2",
                params![id, MAX_RESOURCE_BYTES], |row| row.get(0),
            )?)
        })
    }

    pub fn remove_resource(&self, id: i64) -> Result<()> {
        self.write(|tx| {
            version(tx)?;
            if id <= 0 || !exists(tx)? ||
                tx.execute("DELETE FROM notebook_resource WHERE id=?1", [id])? != 1
            { return Err("resource not found".into()); }
            Ok(())
        })
    }
}
