//! Notebook-wide source files, independent of any page's placed objects.
use super::{drop_unused_content, store_content, Notebook};
use crate::Result;
use rusqlite::{params, OptionalExtension};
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
            let mut query = tx.prepare(
                "SELECT r.id, CASE WHEN octet_length(r.name) <= 512 THEN r.name END,
                        CASE WHEN octet_length(r.mime) <= 128 THEN r.mime END,
                        CASE WHEN octet_length(r.url) <= 4096 THEN r.url END, COALESCE(length(c.data),0)
                 FROM resource r LEFT JOIN content c ON c.id=r.content ORDER BY r.id DESC LIMIT ?1",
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
            let content = if bytes.is_empty() { None } else { Some(store_content(tx, bytes)?) };
            if let Some(id) = tx.query_row(
                "SELECT MIN(id) FROM resource WHERE mime=?1 AND url=?2 AND content IS ?3",
                params![mime, url, content], |row| row.get::<_, Option<i64>>(0),
            )? { return Ok(id); }
            let (count, total): (usize,usize) = tx.query_row(
                "SELECT COUNT(*), COALESCE(SUM(length(c.data)), 0) FROM resource r LEFT JOIN content c ON c.id=r.content",
                [], |row| Ok((row.get(0)?,row.get(1)?)),
            )?;
            if count >= MAX_ITEMS || total.saturating_add(bytes.len()) > MAX_TOTAL_BYTES {
                return Err("notebook resource library is full".into());
            }
            tx.execute(
                "INSERT INTO resource (name,mime,url,content) VALUES (?1,?2,?3,?4)",
                params![name, mime, url, content],
            )?;
            Ok(tx.last_insert_rowid())
        })
    }

    pub fn resource_bytes(&self, id: i64) -> Result<Vec<u8>> {
        self.read(|tx| {
            Ok(tx.query_row(
                "SELECT c.data FROM resource r JOIN content c ON c.id=r.content
                 WHERE r.id=?1 AND length(c.data)<=?2",
                params![id, MAX_RESOURCE_BYTES], |row| row.get(0),
            ).optional()?.ok_or("resource not found")?)
        })
    }

    pub fn remove_resource(&self, id: i64) -> Result<()> {
        self.write(|tx| {
            if tx.execute("DELETE FROM resource WHERE id=?1", [id])? != 1 {
                return Err("resource not found".into());
            }
            drop_unused_content(tx)
        })
    }
}
