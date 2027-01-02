//! Notebook page clipboard and management orchestration. Storage and ordering
//! rules belong to canvas-core; the session owns transient clipboard state.
use super::*;
use canvas_core::notebook::PageCopies;

#[derive(Debug)]
pub(super) enum PageClipboard {
    Copy(PageCopies),
    Cut(Vec<PageId>),
}

impl PageClipboard {
    pub(super) fn wire(&self) -> Value {
        match self {
            Self::Copy(copies) => json!({"kind":"copy","count":copies.len()}),
            Self::Cut(ids) => json!({"kind":"cut","count":ids.len(),"ids":
                ids.iter().map(|id| id.get().to_string()).collect::<Vec<_>>()}),
        }
    }
}

fn id(value: &Value) -> Result<PageId> {
    PageId::new(value.as_str().ok_or("missing page ID")?.parse()?)
        .ok_or_else(|| "invalid page ID".into())
}

pub(super) fn apply(s: &mut Session, action: &str, input: &Value) -> Result<bool> {
    if action == "clear_page_clipboard" {
        s.page_clipboard = None;
        return Ok(true);
    }
    if action == "forget_deleted_pages" {
        s.deleted_pages = None;
        return Ok(true);
    }
    if s.diagnostic.is_some() {
        return Err("stop diagnostic recording before managing pages".into());
    }
    let ids = if matches!(action, "paste_pages" | "restore_pages") { Vec::new() } else {
        let ids = input["ids"].as_array().ok_or("missing page selection")?;
        if ids.is_empty() || ids.len() > 10_000 { return Err("invalid page selection".into()); }
        let ids = ids.iter().map(id).collect::<Result<Vec<_>>>()?;
        if ids.iter().collect::<BTreeSet<_>>().len() != ids.len() {
            return Err("duplicate page ID".into());
        }
        ids
    };
    let anchor = if action == "paste_pages" { Some(id(&input["after"])?) } else { None };
    let hidden = if action == "hide_pages" {
        Some(input["hidden"].as_bool().ok_or("missing visibility")?)
    } else { None };
    if s.awaiting_first_save { s.save()?; }
    let book = s.notebook.clone().ok_or("notebook has not been saved")?;
    let active = s.page.id;
    let outgoing = s.dirty.then_some(s.editor.document());
    if action == "copy_pages" {
        s.page_clipboard = Some(PageClipboard::Copy(book.copy_pages(active, outgoing, &ids)?));
        return Ok(true);
    }
    if action == "cut_pages" {
        book.verify_editor_revision()?;
        let catalog = book.catalog()?;
        if catalog.active != active || ids.len() >= catalog.pages.len() ||
            ids.iter().any(|id| !catalog.pages.iter().any(|page| page.id == *id))
        {
            return Err("cut needs a destination outside the selected pages".into());
        }
        s.page_clipboard = Some(PageClipboard::Cut(ids));
        return Ok(true);
    }
    if let ("paste_pages", Some(PageClipboard::Cut(cut))) = (action, s.page_clipboard.as_ref()) {
        book.move_pages_after(active, cut, anchor.unwrap())?;
        s.page_clipboard = None;
        return Ok(true);
    }
    let contributions = canvas_standard::contributions()?;
    let prepare = |page: Page| Ok((page.info, Editor::new(page.document, contributions)?));
    if action == "delete_pages" {
        // Without a copy the deletion is final, which the caller must ask for.
        let copy = book.pages_to_delete(active, outgoing, &ids);
        s.deleted_pages = if input["permanent"] == true { copy.ok() } else { Some(copy?) };
    }
    let replacement = match action {
        "hide_pages" => book.set_pages_hidden_prepared(active, outgoing, &ids, hidden.unwrap(), prepare)?,
        "delete_pages" => book.delete_pages_prepared(active, &ids, prepare)?,
        "restore_pages" => {
            let deleted = s.deleted_pages.as_ref().ok_or("no deleted pages to restore")?;
            book.restore_pages_prepared(active, outgoing, deleted, prepare)?
        }
        "paste_pages" => match s.page_clipboard.as_ref() {
            Some(PageClipboard::Copy(copies)) => Some(book.paste_pages_prepared(active, outgoing, anchor.unwrap(), copies, prepare)?),
            _ => return Err("page clipboard is empty".into()),
        },
        _ => return Err("unknown page management action".into()),
    };
    if let Some((page, editor)) = replacement { s.install_page(page, editor); }
    if action == "restore_pages" { s.deleted_pages = None; }
    if action == "delete_pages" {
        s.page_history.entries.retain(|(page, _, _)| !ids.contains(page));
        if matches!(s.page_clipboard.as_ref(), Some(PageClipboard::Cut(cut)) if cut.iter().any(|id| ids.contains(id))) {
            s.page_clipboard = None;
        }
    }
    Ok(true)
}
