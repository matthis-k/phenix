//! Independent, read-only page snapshots for the UI's thumbnails and output.
//! Opening a preview never changes the active page, editor, or scene delta.
use super::*;

pub struct CanvasPageOutput {
    info: PageInfo,
    source: std::sync::Arc<PageSource>,
    loaded: Option<Document>,
}

struct PageSource {
    notebook: Option<Mutex<canvas_core::notebook::NotebookReadSnapshot>>,
    active: PageInfo,
    document: Document,
}
impl CanvasPageOutput {
    fn new(id: PageId, source: std::sync::Arc<PageSource>) -> Self {
        let info = if id == source.active.id { source.active }
            else { PageInfo { id, layout: PageLayout::default() } };
        Self { info, source, loaded: None }
    }
}

/// # Safety
/// `id` must point to a readable NUL-terminated UTF-8 string that stays unchanged for the call.
/// Release a non-null result once with `canvas_page_output_free`.
#[no_mangle]
pub unsafe extern "C" fn canvas_page_output(id: *const c_char) -> *mut CanvasPageOutput {
    guard(std::ptr::null_mut(), || {
        let id = PageId::new(unsafe {
            // SAFETY: The page id stays NUL-terminated and readable until copied.
            string(id)
        }?.parse()?).ok_or("invalid page ID")?;
        let (book,active,document)=session(|s| Ok((s.notebook.clone(),s.page,s.editor.document().clone())))?;
        let notebook=book.as_ref().map(Notebook::read_snapshot).transpose()?.map(Mutex::new);
        let source=std::sync::Arc::new(PageSource {notebook,active,document});
        Ok(Box::into_raw(Box::new(CanvasPageOutput::new(id,source))))
    })
}

/// # Safety
/// Keep `root` live and shared during this call. `id` must point to a readable NUL-terminated
/// UTF-8 string that stays unchanged for the call. The returned page owns its own reference to
/// the source. Release a non-null result once with `canvas_page_output_free`.
#[no_mangle]
pub unsafe extern "C" fn canvas_page_output_related(root:*const CanvasPageOutput,id:*const c_char)->*mut CanvasPageOutput{
    guard(std::ptr::null_mut(),||{
        // SAFETY: The caller holds the root live while its shared source is cloned for the
        // related page.
        let root=unsafe{root.as_ref()}.ok_or("missing source notebook")?;
        let id=PageId::new(unsafe {
            // SAFETY: The related page id stays NUL-terminated and readable until copied.
            string(id)
        }?.parse()?).ok_or("invalid page ID")?;
        Ok(Box::into_raw(Box::new(CanvasPageOutput::new(id,root.source.clone()))))
    })
}

// Only used by optional compositors and only after the committed scene loads.
/// # Safety
/// Keep the loaded page snapshot live and immutable for the call. `kind` must point to a
/// readable NUL-terminated UTF-8 string that stays unchanged for the call. Release a non-null
/// result once with `canvas_free_string`.
#[no_mangle]
pub unsafe extern "C" fn canvas_page_output_placements(snapshot:*const CanvasPageOutput,kind:*const c_char)->*mut c_char{
    result_string(||{
        // SAFETY: The page stays live and cannot be reloaded while these placements borrow its
        // document.
        let doc=unsafe{snapshot.as_ref()}.and_then(|s|s.loaded.as_ref()).ok_or("missing loaded scene")?;
        // SAFETY: The placement type stays NUL-terminated and readable until copied.
        let kind=unsafe{string(kind)}?;
        Ok(json!(doc.objects().iter().filter(|o|o.type_id==kind&&doc.layer_access(o.layer,false))
            .map(|o|(o.id.to_string(),o.payload.as_ref())).collect::<BTreeMap<_,_>>()))
    })
}

/// # Safety
/// Give this call exclusive access to a live page snapshot while loading the scene. The
/// returned packet owns its views. Release a non-null result once with `canvas_geometry_free`.
#[no_mangle]
pub unsafe extern "C" fn canvas_page_output_scene(snapshot: *mut CanvasPageOutput) -> *mut CanvasGeometryPacket {
    guard(std::ptr::null_mut(), || {
        // SAFETY: The caller grants exclusive page access while the snapshot populates its lazy
        // scene.
        let snapshot = unsafe { snapshot.as_mut() }.ok_or("missing page snapshot")?;
        if snapshot.loaded.is_none() {
            let doc = if snapshot.info.id == snapshot.source.active.id {
                snapshot.source.document.clone()
            } else {
                let page=snapshot.source.notebook.as_ref().ok_or("page has not been saved")?
                    .lock().map_err(|_| "snapshot lock poisoned")?.page(snapshot.info.id)?;
                snapshot.info = page.info;
                page.document
            };
            snapshot.loaded = Some(doc);
        }
        let doc = snapshot.loaded.as_ref().unwrap();
        let editor = Editor::new(doc.clone(), canvas_standard::contributions()?)?;
        let contributions = editor.contributions();
        let mut geometry = Some(Vec::new());
        let mut contacts = BTreeMap::new();
        let mut paths = BTreeSet::new();
        let order: Vec<_> = editor.visible_objects().map(|o| o.id).collect();
        for object in editor.visible_objects() {
            if let Some(mesh) = contributions.contact_segments(object, doc.named_palette())? {
                let (packet, _) = contact_group(object.transform, &mesh, Some(object.id), None, &mut geometry);
                contacts.insert(object.id, packet);
            } else {
                paths.insert(object.id);
            }
        }
        let scene = editor.render_subset(&paths)?;
        let mut packet = scene_wire_with(&scene, None, &mut geometry);
        let mut groups: BTreeMap<_, _> = packet["groups"].as_array_mut().unwrap().drain(..)
            .filter_map(|group| Some((group["object"].as_u64()?, group))).collect();
        groups.append(&mut contacts);
        packet["groups"] = json!(order.into_iter().filter_map(|id| groups.remove(&id)).collect::<Vec<_>>());
        attach_coverage_policy(&editor, &mut packet);
        packet["page"] = page_wire(snapshot.info);
        packet["paper_rgb"] = json!(doc.paint_catalog().paper.as_ref().map(|p| p.resolve(doc.named_palette())));
        geometry_packet(packet, geometry)
    })
}

/// # Safety
/// A non-null `snapshot` must be a live page output with no concurrent load or release.
#[no_mangle]
pub unsafe extern "C" fn canvas_page_output_asset_len(snapshot: *const CanvasPageOutput, id: u64) -> usize {
    // SAFETY: The page is held read-only for the duration of this asset lookup.
    unsafe { snapshot.as_ref() }.and_then(|s| s.loaded.as_ref()?.asset(id)).map_or(0, |a| a.bytes.len())
}

/// # Safety
/// Keep the page snapshot live and immutable during the copy. A non-null `out` must be
/// exclusively writable for `len` bytes and disjoint from the page and its assets.
#[no_mangle]
pub unsafe extern "C" fn canvas_page_output_asset_copy(snapshot: *const CanvasPageOutput, id: u64, out: *mut u8, len: usize) -> bool {
    let Some(asset) = (unsafe {
        // SAFETY: The caller retains the immutable loaded page while its asset bytes are
        // borrowed.
        snapshot.as_ref()
    }).and_then(|s| s.loaded.as_ref()?.asset(id)) else { return false; };
    if out.is_null() || len != asset.bytes.len() { return false; }
    // SAFETY: The asset length matches len and the caller provides separate writable storage
    // for all len bytes.
    unsafe { std::ptr::copy_nonoverlapping(asset.bytes.as_ptr(), out, len) };
    true
}

/// # Safety
/// Pass null or an original handle from `canvas_page_output` or `canvas_page_output_related`.
/// Finish all uses of this handle first and release it only once.
#[no_mangle]
pub unsafe extern "C" fn canvas_page_output_free(snapshot: *mut CanvasPageOutput) {
    if !snapshot.is_null() { drop(unsafe {
        // SAFETY: Both page constructors return boxed handles. Ownership returns once, after
        // page readers finish.
        Box::from_raw(snapshot)
    }); }
}
