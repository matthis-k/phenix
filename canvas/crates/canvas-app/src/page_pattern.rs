//! Page patterns for the interface: what each one offers, the values of the
//! open page, previews and changes. Built-in and contributed patterns look the
//! same from here on. Only their storage differs: the page layout holds a
//! built-in lattice until the page gets a contributed pattern. From then on
//! the document paint holds every choice, so that undo finds the way back.
use super::*;
use canvas_core::{built_in_patterns, edit_lattice, lattice_values, PagePattern, StoredPattern};

/// The pattern the page shows and its current values.
fn current(s: &Session) -> (&PagePattern, Value) { shown(&s.editor, &s.page.layout) }

fn shown<'a>(editor: &'a Editor, layout: &PageLayout) -> (&'a PagePattern, Value) {
    let document = editor.document();
    if let Some(stored) = editor.contributions().stored_pattern(document) { return stored; }
    let grid = layout.paper.grid();
    let mut values = lattice_values(grid);
    values["rule"] = json!(document.paint_catalog().pattern);
    (&built_in_patterns()[grid.pattern as usize], values)
}

/// A pattern with edited values. Settings with the same key keep their value
/// when the pattern changes. An edit that belongs to the page layout also
/// returns its lattice.
fn edited<'a>(s: &'a Session, id: &str, patch: &Value) -> Result<(&'a PagePattern, Value, Option<PaperGrid>)> {
    let pattern = s.editor.contributions().page_pattern(id).ok_or("unknown page pattern")?;
    let patch = patch.as_object().ok_or("invalid pattern settings")?;
    pattern.resolve(&json!(patch))?;
    let (shown, mut values) = current(s);
    let Some(index) = built_in_patterns().iter().position(|p| p.id == id) else {
        if shown.id != id { values = pattern.fit(&values); }
        values.as_object_mut().ok_or("invalid pattern settings")?.extend(patch.clone());
        return Ok((pattern, pattern.resolve(&values)?, None));
    };
    let in_layout = match &s.editor.document().paint_catalog().page_pattern {
        None => true,
        // The layout stands in for a missing plugin. Its own settings can
        // change, and choosing another pattern replaces the stored one.
        Some(stored) => s.editor.contributions().page_pattern(&stored.id).is_none() && shown.id == id,
    };
    let layout = s.page.layout.paper.grid();
    let built_in = built_in_patterns().iter().any(|p| p.id == shown.id);
    let from = if built_in { shown.first_lattice(&values).unwrap_or(layout) } else { layout };
    let mut change = json!(patch);
    if !built_in && !patch.contains_key("spacing") {
        change["spacing"] = values["spacing"].clone();
    }
    let kind = PaperGrid::new(index as u32, 32., 32.).ok_or("invalid grid")?.pattern;
    let grid = edit_lattice(from, kind, &change).ok_or("invalid paper spacing")?;
    let mut next = lattice_values(grid);
    next["rule"] = patch.get("rule").or(values.get("rule")).cloned().unwrap_or_default();
    if in_layout { Ok((pattern, next, Some(grid))) } else { Ok((pattern, pattern.resolve(&pattern.fit(&next))?, None)) }
}

pub(crate) fn painted_layers(editor: &Editor, layout: &PageLayout) -> Value {
    let (pattern, values) = shown(editor, layout);
    json!(pattern.paint(&values, editor.document()))
}

/// `{"patterns":[{id,label,groups}],"active":id,"values":{...},"layers":[...]}`
#[no_mangle]
pub extern "C" fn canvas_page_pattern() -> *mut c_char {
    result_string(|| session(|s| {
        let (pattern, values) = current(s);
        let patterns: Vec<_> = s.editor.contributions().page_patterns()
            .map(|p| json!({"id": p.id, "label": p.label, "groups": p.groups})).collect();
        Ok(json!({"patterns": patterns, "active": pattern.id, "values": values, "layers": pattern.paint(&values, s.editor.document())}))
    }))
}

/// The lattices of a pattern with some settings changed, without storing them.
///
/// # Safety
/// `id` and `settings` must be readable NUL-terminated UTF-8 strings that stay unchanged for the call.
#[no_mangle]
pub unsafe extern "C" fn canvas_page_pattern_preview(id: *const c_char, settings: *const c_char) -> *mut c_char {
    result_string(|| {
        // SAFETY: The caller keeps both strings readable until they are copied here.
        let (id, settings) = unsafe { (string(id)?, string(settings)?) };
        session(|s| {
            let (pattern, values, _) = edited(s, &id, &serde_json::from_str(&settings)?)?;
            Ok(json!({"values": values, "layers": pattern.paint(&values, s.editor.document())}))
        })
    })
}

/// Choose a pattern or change some of its settings.
///
/// # Safety
/// `id` and `settings` must be readable NUL-terminated UTF-8 strings that stay unchanged for the call.
#[no_mangle]
pub unsafe extern "C" fn canvas_set_page_pattern(id: *const c_char, settings: *const c_char) -> bool {
    guard(false, || {
        // SAFETY: The caller keeps both strings readable until they are copied here.
        let (id, settings) = unsafe { (string(id)?, string(settings)?) };
        let _save = SAVE_LOCK.lock().map_err(|_| "save lock poisoned")?;
        session(|s| set(s, &id, &serde_json::from_str(&settings)?).map(|()| true))
    })
}

fn set(s: &mut Session, id: &str, patch: &Value) -> Result<()> {
    let (_, values, grid) = edited(s, id, patch)?;
    let mut catalog = s.editor.document().paint_catalog().clone();
    if let Some(grid) = grid {
        catalog.pattern = serde_json::from_value(values["rule"].clone())?;
        let layout = PageLayout { paper: PagePaper::new(grid, s.page.layout.paper.snap()), ..s.page.layout };
        if layout != s.page.layout {
            if s.awaiting_first_save { s.save()?; }
            let notebook = s.notebook.clone().ok_or("notebook has not been saved")?;
            s.set_layout(&notebook, layout)?;
        }
    } else {
        catalog.page_pattern = Some(StoredPattern { id: id.into(), values });
    }
    if s.editor.set_paint_catalog(catalog)? {
        s.live = None;
        s.dirty = true;
        s.mark_recording_partial("page pattern changed during recording");
    }
    Ok(())
}

#[cfg(test)]
#[path = "page_pattern_tests.rs"]
mod tests;
