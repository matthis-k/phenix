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

#[no_mangle]
pub unsafe extern "C" fn canvas_page_output(id: *const c_char) -> *mut CanvasPageOutput {
    guard(std::ptr::null_mut(), || {
        let id = PageId::new(unsafe { string(id) }?.parse()?).ok_or("invalid page ID")?;
        let (book,active,document)=session(|s| Ok((s.notebook.clone(),s.page,s.editor.document().clone())))?;
        let notebook=book.as_ref().map(Notebook::read_snapshot).transpose()?.map(Mutex::new);
        let source=std::sync::Arc::new(PageSource {notebook,active,document});
        Ok(Box::into_raw(Box::new(CanvasPageOutput::new(id,source))))
    })
}

#[no_mangle]
pub unsafe extern "C" fn canvas_page_output_related(root:*const CanvasPageOutput,id:*const c_char)->*mut CanvasPageOutput{
    guard(std::ptr::null_mut(),||{
        let root=unsafe{root.as_ref()}.ok_or("missing source notebook")?;
        let id=PageId::new(unsafe{string(id)}?.parse()?).ok_or("invalid page ID")?;
        Ok(Box::into_raw(Box::new(CanvasPageOutput::new(id,root.source.clone()))))
    })
}

// Only used by optional compositors and only after the committed scene loads.
#[no_mangle]
pub unsafe extern "C" fn canvas_page_output_placements(snapshot:*const CanvasPageOutput,kind:*const c_char)->*mut c_char{
    result_string(||{
        let doc=unsafe{snapshot.as_ref()}.and_then(|s|s.loaded.as_ref()).ok_or("missing loaded scene")?;
        let kind=unsafe{string(kind)}?;
        Ok(json!(doc.objects().iter().filter(|o|o.type_id==kind&&doc.layer_access(o.layer,false))
            .map(|o|(o.id.to_string(),o.payload.as_ref())).collect::<BTreeMap<_,_>>()))
    })
}

#[no_mangle]
pub unsafe extern "C" fn canvas_page_output_scene(snapshot: *mut CanvasPageOutput) -> *mut CanvasGeometryPacket {
    guard(std::ptr::null_mut(), || {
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

#[no_mangle]
pub unsafe extern "C" fn canvas_page_output_asset_len(snapshot: *const CanvasPageOutput, id: u64) -> usize {
    unsafe { snapshot.as_ref() }.and_then(|s| s.loaded.as_ref()?.asset(id)).map_or(0, |a| a.bytes.len())
}

#[no_mangle]
pub unsafe extern "C" fn canvas_page_output_asset_copy(snapshot: *const CanvasPageOutput, id: u64, out: *mut u8, len: usize) -> bool {
    let Some(asset) = (unsafe { snapshot.as_ref() }).and_then(|s| s.loaded.as_ref()?.asset(id)) else { return false; };
    if out.is_null() || len != asset.bytes.len() { return false; }
    unsafe { std::ptr::copy_nonoverlapping(asset.bytes.as_ptr(), out, len) };
    true
}

#[no_mangle]
pub unsafe extern "C" fn canvas_page_output_free(snapshot: *mut CanvasPageOutput) {
    if !snapshot.is_null() { drop(unsafe { Box::from_raw(snapshot) }); }
}
