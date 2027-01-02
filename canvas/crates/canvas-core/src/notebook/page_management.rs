//! Transactional visibility, removal and notebook-local clipboard operations.
use super::*;
use std::collections::HashSet;
use std::io::{self, Write};

const MAX_COPY_BYTES: usize = 256 * 1024 * 1024;

/// The selection does not fit into a page copy.
#[derive(Debug)]
pub struct CopyTooLarge;
impl std::fmt::Display for CopyTooLarge {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("page clipboard exceeds size limit")
    }
}
impl std::error::Error for CopyTooLarge {}

/// An immutable page clipboard; page-local objects and assets are copied in
/// catalog order. Notebook-local link targets remain addressed to originals.
#[derive(Clone, Debug)]
pub struct PageCopies {
    notebook: String,
    pages: Vec<(PageEntry, Document)>,
}

impl PageCopies {
    pub fn len(&self) -> usize { self.pages.len() }
    pub fn is_empty(&self) -> bool { self.pages.is_empty() }
}

/// What a deletion removed, and where it stood, so that it can be undone.
#[derive(Clone, Debug)]
pub struct DeletedPages {
    copies: PageCopies,
    order: Vec<PageId>,
    active: PageId,
}

impl DeletedPages {
    pub fn len(&self) -> usize { self.copies.len() }
    pub fn is_empty(&self) -> bool { self.copies.is_empty() }
}

fn selected(catalog: &PageCatalog, ids: &[PageId]) -> Result<HashSet<PageId>> {
    let set: HashSet<_> = ids.iter().copied().collect();
    if set.is_empty() || set.len() != ids.len() ||
        catalog.pages.iter().filter(|page| set.contains(&page.id)).count() != set.len()
    {
        return Err("invalid notebook page selection".into());
    }
    Ok(set)
}

/// Keep the active page visible; when it leaves, prefer the next visible
/// page and otherwise the previous one. Reject removing all visible pages.
fn successor(catalog: &PageCatalog, removed: &HashSet<PageId>) -> Result<Option<PageId>> {
    let at = catalog.pages.iter().position(|page| page.id == catalog.active)
        .ok_or("active notebook page is missing")?;
    if !removed.contains(&catalog.active) { return Ok(None); }
    let available = |page: &&PageEntry| !page.hidden && !removed.contains(&page.id);
    let next = catalog.pages[at + 1..].iter().find(available)
        .or_else(|| catalog.pages[..at].iter().rev().find(available))
        .ok_or("keep at least one visible page in the notebook")?;
    Ok(Some(next.id))
}

fn book_id(db: &Connection) -> Result<String> {
    Ok(db.query_row("SELECT id FROM notebook", [], |row| row.get(0))?)
}

// Count encoded data without allocating a large intermediate JSON buffer.
struct Budget(usize);
impl Write for Budget {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.0 = self.0.checked_sub(data.len())
            .ok_or_else(|| io::Error::other(CopyTooLarge))?;
        Ok(data.len())
    }
    fn flush(&mut self) -> io::Result<()> { Ok(()) }
}

impl Notebook {
    /// Hide/unhide a selection. The destination editor is prepared before
    /// committing if visibility changes the active page.
    pub fn set_pages_hidden_prepared<T>(
        &self, expected: PageId, outgoing: Option<&Document>, ids: &[PageId],
        hidden: bool, prepare: impl FnOnce(Page) -> Result<T>,
    ) -> Result<Option<T>> {
        self.write(|tx| {
            require_active(tx, expected)?;
            let catalog = read_catalog(tx)?;
            let selection = selected(&catalog, ids)?;
            let next = if hidden { successor(&catalog, &selection)? } else { None };
            if next.is_some() { save_outgoing(tx, expected, outgoing)?; }
            for id in ids { store_page_hidden(tx, *id, hidden)?; }
            if let Some(id) = next {
                let page = read_page(tx, id)?;
                tx.select(&page)?;
                Ok(Some(prepare(page)?))
            } else { Ok(None) }
        })
    }

    /// Capture `pages_to_delete` first to offer an undo. Page children are removed
    /// explicitly, and shared resource bytes are retained. The whole mutation
    /// rolls back if the new active page cannot be prepared.
    pub fn delete_pages_prepared<T>(
        &self, expected: PageId, ids: &[PageId], prepare: impl FnOnce(Page) -> Result<T>,
    ) -> Result<Option<T>> {
        self.write(|tx| {
            require_active(tx, expected)?;
            let catalog = read_catalog(tx)?;
            let selection = selected(&catalog, ids)?;
            let replacement = if let Some(id) = successor(&catalog, &selection)? {
                let page = read_page(tx, id)?;
                tx.select(&page)?;
                Some(prepare(page)?)
            } else { None };
            for id in ids {
                tx.execute("DELETE FROM object WHERE page=?1", [id.0])?;
                tx.execute("DELETE FROM asset WHERE page=?1", [id.0])?;
                changed_page(tx.execute("DELETE FROM page WHERE id=?1", [id.0])?)?;
            }
            let order: Vec<_> = catalog.pages.iter().map(|page| page.id)
                .filter(|id| !selection.contains(id)).collect();
            store_page_order(tx, &order)?;
            drop_unused_content(tx)?;
            Ok(replacement)
        })
    }

    /// Capture pages right before they are deleted.
    pub fn pages_to_delete(&self, expected: PageId, outgoing: Option<&Document>, ids: &[PageId]) -> Result<DeletedPages> {
        let copies = self.copy_pages(expected, outgoing, ids)?;
        let order = self.catalog()?.pages.iter().map(|page| page.id).collect();
        Ok(DeletedPages { copies, order, active: expected })
    }

    /// Undo a deletion: pages return under their own IDs, so links to them
    /// work again, next to the neighbour they still have. Page IDs are never
    /// reused. The page that was being edited is selected again.
    pub fn restore_pages_prepared<T>(
        &self, expected: PageId, outgoing: Option<&Document>, deleted: &DeletedPages,
        prepare: impl FnOnce(Page) -> Result<T>,
    ) -> Result<Option<T>> {
        self.write(|tx| {
            if deleted.copies.notebook != book_id(tx)? {
                return Err("the deleted pages belong to another notebook".into());
            }
            save_outgoing(tx, expected, outgoing)?;
            let mut order: Vec<_> = read_catalog(tx)?.pages.iter().map(|page| page.id).collect();
            for (entry, document) in &deleted.copies.pages {
                insert_page_as(tx, entry, document)?;
                let before = deleted.order.iter().take_while(|id| **id != entry.id);
                let at = before.filter_map(|id| order.iter().position(|other| other == id)).last()
                    .map_or(0, |at| at + 1);
                order.insert(at, entry.id);
            }
            store_page_order(tx, &order)?;
            let Some((entry, document)) = deleted.copies.pages.iter()
                .find(|(entry, _)| entry.id == deleted.active && !entry.hidden)
                else { return Ok(None); };
            let page = Page {
                info: PageInfo { id: entry.id, layout: entry.layout },
                document: document.clone(),
            };
            tx.select(&page)?;
            Ok(Some(prepare(page)?))
        })
    }

    /// Capture selected pages, including the current unsaved drawing snapshot.
    pub fn copy_pages(&self, expected: PageId, outgoing: Option<&Document>, ids: &[PageId]) -> Result<PageCopies> {
        self.copy_pages_within(MAX_COPY_BYTES, expected, outgoing, ids)
    }

    fn copy_pages_within(&self, limit: usize, expected: PageId, outgoing: Option<&Document>, ids: &[PageId]) -> Result<PageCopies> {
        self.read_current(|tx| {
            require_active(tx, expected)?;
            let catalog = read_catalog(tx)?;
            let selection = selected(&catalog, ids)?;
            let mut budget = Budget(limit);
            let mut pages = Vec::with_capacity(ids.len());
            for entry in catalog.pages.into_iter().filter(|page| selection.contains(&page.id)) {
                let document = match outgoing {
                    Some(doc) if entry.id == expected => doc.clone(),
                    _ => {
                        // Reject a large stored page before decoding it into memory.
                        let bytes: u64 = tx.query_row(
                            "SELECT (SELECT octet_length(data) FROM page WHERE id=?1)
                                + (SELECT COALESCE(SUM(octet_length(data)),0) FROM object WHERE page=?1)
                                + (SELECT COALESCE(SUM(length(c.data)),0) FROM asset a JOIN content c ON a.content=c.id WHERE a.page=?1)",
                            [entry.id.0], |row| row.get(0))?;
                        if bytes > budget.0 as u64 { return Err(CopyTooLarge.into()); }
                        read_page(tx, entry.id)?.document
                    }
                };
                document.validate()?;
                // Only the budget can refuse a write here.
                serde_json::to_writer(&mut budget, &document)
                    .map_err(|error| if error.is_io() { CopyTooLarge.into() } else { Box::<dyn std::error::Error + Send + Sync>::from(error) })?;
                for (_, asset) in document.assets() {
                    budget.0 = budget.0.checked_sub(asset.bytes.len())
                        .ok_or(CopyTooLarge)?;
                }
                pages.push((entry, document));
            }
            Ok(PageCopies { notebook: book_id(tx)?, pages })
        })
    }

    /// Paste creates fresh, visible, unbookmarked pages, retaining contents,
    /// title, and paper layout. Cross-notebook addresses are not portable.
    pub fn paste_pages_prepared<T>(
        &self, expected: PageId, outgoing: Option<&Document>, after: PageId,
        copies: &PageCopies, prepare: impl FnOnce(Page) -> Result<T>,
    ) -> Result<T> {
        self.write(|tx| {
            if copies.notebook != book_id(tx)? || copies.is_empty() {
                return Err("page clipboard belongs to another notebook or is empty".into());
            }
            save_outgoing(tx, expected, outgoing)?;
            let mut anchor = after;
            let mut first = None;
            for (entry, document) in &copies.pages {
                anchor = insert_page_after(tx, Some(anchor), entry.layout, &entry.title, document)?;
                first.get_or_insert_with(|| Page {
                    info: PageInfo { id: anchor, layout: entry.layout },
                    document: document.clone(),
                });
            }
            let page = first.ok_or("empty page clipboard")?;
            tx.select(&page)?;
            prepare(page)
        })
    }

    /// A cut is staged until paste; relocation keeps original IDs, links,
    /// visibility, and metadata. No page is ever temporarily removed.
    pub fn move_pages_after(&self, expected: PageId, ids: &[PageId], after: PageId) -> Result<()> {
        self.write(|tx| {
            require_active(tx, expected)?;
            let catalog = read_catalog(tx)?;
            let selection = selected(&catalog, ids)?;
            let order: Vec<_> = catalog.pages.iter().map(|page| page.id).collect();
            let moved: Vec<_> = order.iter().copied().filter(|id| selection.contains(id)).collect();
            let mut remaining: Vec<_> = order.into_iter().filter(|id| !selection.contains(id)).collect();
            let at = remaining.iter().position(|id| *id == after)
                .ok_or("paste after a page outside the cut selection")? + 1;
            remaining.splice(at..at, moved);
            store_page_order(tx, &remaining)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_full_budget_reports_a_copy_as_too_large() -> Result<()> {
        let file = std::env::temp_dir().join(format!("canvas-copy-limit-{}.canvas", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let book = Notebook::create(&file, PageLayout::default())?;
        let first = PageId::FIRST;
        let copy = |limit, unsaved: Option<&Document>, ids: &[PageId]| book.copy_pages_within(limit, first, unsaved, ids);
        let unsaved = Document::default();
        assert!(copy(MAX_COPY_BYTES, None, &[first]).is_ok());
        assert!(copy(1, None, &[first]).unwrap_err().is::<CopyTooLarge>());
        assert!(copy(1, Some(&unsaved), &[first]).unwrap_err().is::<CopyTooLarge>());
        assert!(!copy(1, None, &[]).unwrap_err().is::<CopyTooLarge>());
        drop(book);
        let _ = std::fs::remove_file(&file);
        Ok(())
    }
}
