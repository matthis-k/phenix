//! Notebook bookmarks and an app-owned viewport destination provider.
use super::{guard, json, result_string, session, string, PageId, Result, Session, Value, SAVE_LOCK};
use canvas_core::{notebook::{SavedDestination, MAX_DESTINATION_PAYLOAD}, Point, Viewport};
use serde::{Deserialize, Serialize};
use std::ffi::c_char;

const VIEWPORT: &str = "canvas.viewport";
const VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
struct SavedView {
    // Decimal on the wire, avoiding loss when the native UI uses JS numbers.
    page_id: StringId,
    center: [f64; 2],
    // Extent along the camera axes, before zoom. This is not a world-space AABB.
    size: [f64; 2],
    rotation: f64,
}

#[derive(Clone, Copy, Debug)]
struct StringId(PageId);

impl Serialize for StringId {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0.get().to_string())
    }
}

impl<'de> Deserialize<'de> for StringId {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let id = String::deserialize(deserializer)?;
        id.parse().ok().and_then(PageId::new).map(Self)
            .ok_or_else(|| serde::de::Error::custom("invalid saved page ID"))
    }
}

#[derive(Clone, Copy)]
struct ScreenRect { center: Point, size: [f64; 2] }

impl ScreenRect {
    fn new(x: f64, y: f64, w: f64, h: f64) -> Result<Self> {
        let center = Point::new(x + w / 2., y + h / 2.);
        if ![x, y, w, h, center.x, center.y].iter().all(|v| v.is_finite())
            || w <= 0. || h <= 0.
        {
            return Err("invalid drawable screen rectangle".into());
        }
        Ok(Self { center, size: [w, h] })
    }
}

impl SavedView {
    fn capture(page_id: PageId, view: Viewport, rect: ScreenRect) -> Result<Self> {
        view.validate()?;
        let center = view.to_document(rect.center);
        let saved = Self {
            page_id: StringId(page_id),
            center: [center.x, center.y],
            size: rect.size.map(|s| s / view.scale),
            rotation: view.rotation,
        };
        saved.validate()?;
        Ok(saved)
    }

    fn validate(self) -> Result<()> {
        if self.center.iter().any(|v| !v.is_finite())
            || self.size.iter().any(|v| !v.is_finite() || *v <= 0.)
        {
            return Err("invalid saved viewport extent".into());
        }
        Viewport { rotation: self.rotation, ..Viewport::default() }.validate()
    }

    fn fit(self, rect: ScreenRect) -> Result<Viewport> {
        self.validate()?;
        // Contain the old view in the new screen shape, subject to normal
        // camera limits. Keep the same world point at the screen center.
        let factor = (rect.size[0] / self.size[0]).min(rect.size[1] / self.size[1]);
        let mut view = Viewport {
            rotation: self.rotation,
            scale: factor.clamp(0.01, 100.),
            ..Viewport::default()
        };
        let projected = view.to_screen(Point::new(self.center[0], self.center[1]));
        view.offset = Point::new(rect.center.x - projected.x, rect.center.y - projected.y);
        view.validate()?;
        Ok(view)
    }
}

fn viewport_destination(row: &SavedDestination) -> Result<SavedView> {
    if row.provider != VIEWPORT || row.schema != VERSION {
        return Err("unsupported viewport destination".into());
    }
    let saved = serde_json::from_str::<SavedView>(&row.payload)?;
    saved.validate()?;
    Ok(saved)
}

#[no_mangle]
pub extern "C" fn canvas_saved_destinations_json() -> *mut c_char {
    result_string(|| {
        let book = session(|s| Ok(s.notebook.clone()))?;
        let rows = match book {
            Some(book) => book.saved_destinations()?,
            None => Vec::new(),
        };
        Ok(Value::Array(rows.into_iter().map(|row|{
            // An unrecognized provider remains listable even if its payload
            // isn't one of this frontend's JSON objects.
            let payload = serde_json::from_str::<Value>(&row.payload).unwrap_or(Value::Null);
            json!({"id":row.id.to_string(),"label":row.label,"provider":row.provider,
                "schema":row.schema,"payload":payload})
        }).collect()))
    })
}

#[no_mangle]
pub extern "C" fn canvas_capture_viewport(x:f64,y:f64,w:f64,h:f64)->*mut c_char{
    result_string(||{
        let rect=ScreenRect::new(x,y,w,h)?;
        session(|s|Ok(json!(SavedView::capture(s.page.id,s.editor.view(),rect)?)))
    })
}
/// Prepare the camera before changing pages. A rejected camera is inert.
///
/// # Safety
/// `target` must point to a readable NUL-terminated UTF-8 string that stays unchanged for the
/// call. Release a non-null result once with `canvas_free_string`.
#[no_mangle]
pub unsafe extern "C" fn canvas_fit_viewport_target(target:*const c_char,x:f64,y:f64,w:f64,h:f64)->*mut c_char{
    result_string(||{
        let mut saved:SavedView=serde_json::from_str(&unsafe {
            // SAFETY: The saved viewport JSON stays NUL-terminated and readable until copied.
            string(target)
        }?)?;
        // Viewport placements permit both endpoints; the editor keeps
        // rotations in [-pi, pi) and represents +pi as -pi.
        if saved.rotation==std::f64::consts::PI{saved.rotation=-std::f64::consts::PI;}
        Ok(json!(saved.fit(ScreenRect::new(x,y,w,h)?)?))
    })
}

/// # Safety
/// `label` must point to a readable NUL-terminated UTF-8 string that stays unchanged for the
/// call.
#[no_mangle]
pub unsafe extern "C" fn canvas_save_viewport_destination(
    label: *const c_char, x: f64, y: f64, w: f64, h: f64,
) -> bool {
    guard(false, || {
        // SAFETY: The destination label stays NUL-terminated and readable until copied.
        let label = unsafe { string(label) }?;
        let rect = ScreenRect::new(x, y, w, h)?;
        let _save = SAVE_LOCK.lock().map_err(|_| "save lock poisoned")?;
        session(|s| {
            let saved = SavedView::capture(s.page.id, s.editor.view(), rect)?;
            if !s.file.exists() { s.save()?; }
            s.notebook.as_ref().ok_or("notebook has not been saved")?.add_saved_destination(&label, VIEWPORT, VERSION, &serde_json::to_string(&saved)?)?;
            Ok(true)
        })
    })
}

/// The payload stays inert until opened by a supported provider.
///
/// # Safety
/// `label`, `provider` and `payload_json` must each point to a readable NUL-terminated UTF-8
/// string that stays unchanged for the call.
#[no_mangle]
pub unsafe extern "C" fn canvas_add_saved_destination(
    label: *const c_char, provider: *const c_char, schema: u32, payload_json: *const c_char,
) -> bool {
    guard(false, || {
        // SAFETY: The destination label stays NUL-terminated and readable until copied.
        let label = unsafe { string(label) }?;
        // SAFETY: The provider id stays NUL-terminated and readable until copied.
        let provider = unsafe { string(provider) }?;
        // SAFETY: The destination payload stays NUL-terminated and readable until copied.
        let payload = unsafe { string(payload_json) }?;
        if payload.len() > MAX_DESTINATION_PAYLOAD || !serde_json::from_str::<Value>(&payload)?.is_object() {
            return Err("destination payload must be a bounded JSON object".into());
        }
        if provider == VIEWPORT && schema == VERSION {
            serde_json::from_str::<SavedView>(&payload)?.validate()?;
        }
        let _save = SAVE_LOCK.lock().map_err(|_| "save lock poisoned")?;
        session(|s| {
            if !s.file.exists() { s.save()?; }
            s.notebook.as_ref().ok_or("notebook has not been saved")?.add_saved_destination(&label, &provider, schema, &payload)?;
            Ok(true)
        })
    })
}

fn restore_viewport(s: &mut Session, id: i64, rect: ScreenRect) -> Result<()> {
    let notebook = s.notebook.as_ref().ok_or("notebook has not been saved")?;
    let row = notebook.saved_destination(id)?;
    let saved = viewport_destination(&row)?;
    // The frontend selects the destination page through its ordinary
    // page-switch path, keeping its page-view cache and UI in sync.
    if s.page.id != saved.page_id.0 {
        return Err("select the saved destination's page before restoring its view".into());
    }
    s.set_view(saved.fit(rect)?)
}

#[no_mangle]
pub extern "C" fn canvas_restore_viewport_destination(
    id: i64, x: f64, y: f64, w: f64, h: f64,
) -> bool {
    guard(false, || {
        let rect = ScreenRect::new(x, y, w, h)?;
        let _save = SAVE_LOCK.lock().map_err(|_| "save lock poisoned")?;
        session(|s| {
            restore_viewport(s, id, rect)?;
            Ok(true)
        })
    })
}

/// # Safety
/// `label` must point to a readable NUL-terminated UTF-8 string that stays unchanged for the
/// call.
#[no_mangle]
pub unsafe extern "C" fn canvas_rename_saved_destination(id: i64, label: *const c_char) -> bool {
    guard(false, || {
        // SAFETY: The replacement label stays NUL-terminated and readable until copied.
        let label = unsafe { string(label) }?;
        let _save = SAVE_LOCK.lock().map_err(|_| "save lock poisoned")?;
        let book=session(|s|s.notebook.clone().ok_or_else(||"notebook has not been saved".into()))?;
        book.rename_saved_destination(id, &label)?;
        Ok(true)
    })
}

#[no_mangle]
pub extern "C" fn canvas_remove_saved_destination(id: i64) -> bool {
    guard(false, || {
        let _save = SAVE_LOCK.lock().map_err(|_| "save lock poisoned")?;
        let book=session(|s|s.notebook.clone().ok_or_else(||"notebook has not been saved".into()))?;
        book.remove_saved_destination(id)?;
        Ok(true)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: Point, b: Point) {
        assert!((a.x - b.x).hypot(a.y - b.y) < 1e-8, "{a:?} != {b:?}");
    }

    #[test]
    fn saved_view_keeps_rotated_center_and_contains_original_across_aspect_changes() -> Result<()> {
        let view = Viewport { scale: 2., rotation: 1.1, offset: Point::new(-19., 32.) };
        let landscape = ScreenRect::new(20., 60., 800., 400.)?;
        let portrait = ScreenRect::new(100., 8., 300., 850.)?;
        let saved = SavedView::capture(PageId::new(9007199254740993).unwrap(), view, landscape)?;
        let saved_wire = serde_json::to_value(saved)?;
        assert_eq!(saved_wire["page_id"], "9007199254740993");
        let saved: SavedView = serde_json::from_value(saved_wire)?;
        let same = saved.fit(landscape)?;
        near(same.offset, view.offset);
        assert_eq!(same.scale, view.scale);
        let restored = saved.fit(portrait)?;
        assert_eq!(restored.rotation, view.rotation);
        assert_eq!(restored.scale, 0.75);
        near(restored.to_document(portrait.center), view.to_document(landscape.center));
        for x in [20., 820.] {
            for y in [60., 460.] {
                let point = restored.to_screen(view.to_document(Point::new(x, y)));
                assert!((100.-1e-8..=400.+1e-8).contains(&point.x));
                assert!((8.-1e-8..=858.+1e-8).contains(&point.y));
            }
        }
        assert!(ScreenRect::new(0., 0., f64::NAN, 1.).is_err());
        assert!(SavedView { size: [0., 1.], ..saved }.fit(portrait).is_err());
        assert!(SavedView { rotation: 4., ..saved }.fit(portrait).is_err());
        Ok(())
    }
    #[test]
    fn foreign_and_newer_destination_types_are_inert() -> Result<()> {
        let saved = SavedView::capture(PageId::FIRST, Viewport::default(), ScreenRect::new(0., 0., 100., 100.)?)?;
        let mut row = SavedDestination {
            id: 1,
            label: "Example".into(),
            provider: "canvas.pdf".into(),
            schema: 1,
            payload: serde_json::to_string(&saved)?,
        };
        // A payload that could decode as a viewport must not make an
        // unrelated provider or version eligible to open as a viewport.
        assert!(viewport_destination(&row).is_err());
        row.provider = VIEWPORT.into();
        row.schema = 2;
        assert!(viewport_destination(&row).is_err());
        row.schema = 1;
        assert_eq!(viewport_destination(&row)?.page_id.0, PageId::FIRST);
        Ok(())
    }

    #[test]
    fn restoring_only_changes_the_active_page_view_after_explicit_navigation() -> Result<()> {
        use canvas_core::notebook::{Notebook, PageLayout};

        struct TempFile(std::path::PathBuf);
        impl Drop for TempFile {
            fn drop(&mut self) { let _ = std::fs::remove_file(&self.0); }
        }
        let path = TempFile(std::env::temp_dir().join(format!(
            "canvas-restore-view-{}-{}.canvas", std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos()
        )));
        let book = Notebook::create(&path.0, PageLayout::default())?;
        let first = PageId::FIRST;
        let second = book.append_page(first, None, PageLayout::default())?.info.id;
        let rect = ScreenRect::new(0., 0., 800., 400.)?;
        let view = Viewport { rotation: -1.2, scale: 3., offset: Point::new(400., 300.) };
        let saved = SavedView::capture(first, view, rect)?;
        let id = book.add_saved_destination("Page One", VIEWPORT, VERSION, &serde_json::to_string(&saved)?)?;
        let mut s = Session::open(path.0.clone())?;
        assert!(restore_viewport(&mut s, id, rect).is_err());
        assert_eq!(s.page.id, second);
        assert_eq!(s.editor.view(), Viewport::default());
        let target = book.switch_page(second, None, first)?;
        s.replace_page(target, canvas_standard::contributions()?)?;
        restore_viewport(&mut s, id, rect)?;
        assert_eq!(s.page.id, first);
        assert_eq!(s.editor.view().rotation, view.rotation);
        near(s.editor.view().offset, view.offset);
        assert!(!s.dirty);
        Ok(())
    }

}
