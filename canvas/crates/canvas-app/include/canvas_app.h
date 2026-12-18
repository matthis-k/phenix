#pragma once
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif
// Returned strings belong to Rust; release them with canvas_free_string.
// Consume the last synchronous native error on this thread, or null.
char *canvas_take_error(void);
bool canvas_open(const char *path);
bool canvas_open_with_paper(const char *path, uint8_t r, uint8_t g, uint8_t b);
// Creates a new standalone copy of committed data; ignores live editor state.
bool canvas_notebook_snapshot_to(const char *source, const char *destination);
bool canvas_notebook_check_open(const char *path);
// Negotiate an alternate contact mesh in typed scene and preview packets.
bool canvas_contact_rendering(bool enabled);
char *canvas_tools(void);
char *canvas_frontend_presenters(const char *manifest);
// Test-only replay, using the ordinary session and renderer.
char *canvas_scenario_catalog(void);
bool canvas_scenario_replay(const char *tool,size_t index,const char *temporary_path);
bool canvas_benchmark_fixture(const char *path,size_t visible,size_t remote,size_t detail,uint64_t seed,bool randomized,bool mixed_remote);
char *canvas_scene(const char *tool);
char *canvas_scene_update(const char *tool, bool reset);
// On an unchanged revision, order and live_ids are omitted.
char *canvas_scene_delta(const char *tool, bool reset);
char *canvas_hover(const char *tool, double x, double y);
bool canvas_control_hit(const char *tool, double x, double y);
char *canvas_preview(const char *tool, const char *samples, int64_t epoch, size_t start);
char *canvas_preview_delta(const char *tool, const char *samples, int64_t epoch, size_t start);
bool canvas_commit(const char *tool, const char *samples);
// Typed pointer batches borrow caller memory for the duration of the call.
// Absent optional channels are indicated by flags, not synthetic values.
typedef struct CanvasPointerSample {
    double x,y,pressure,inclination,azimuth,time_ms,input_speed;
    uint32_t flags;
} CanvasPointerSample;
char *canvas_hover_sample(const char *tool,const CanvasPointerSample *sample);
enum { CANVAS_SAMPLE_TILT=1, CANVAS_SAMPLE_AZIMUTH=2,
       CANVAS_SAMPLE_TIME=4, CANVAS_SAMPLE_SPEED=8 };
// Latch temporary settings before a pointer gesture. Null id cancels.
bool canvas_gesture_invocation(const char *id,const char *input);
char *canvas_preview_samples(const char *tool,const CanvasPointerSample *samples,size_t count,int64_t epoch,size_t start);
bool canvas_commit_samples(const char *tool,const CanvasPointerSample *samples,size_t count);
// Immutable packet; borrowed metadata and numeric data live until free.
// Sequence descriptors contain offset/count in doubles. Commands have
// stride 7 (opcode 0 move, 1 line, 2 cubic, 3 close), points stride 2,
// ribbons stride 5. Patch base_len/keep retain the JSON sequence units.
typedef struct CanvasGeometryPacket CanvasGeometryPacket;
// A compact packet may carry order_append {base_revision, order_prefix,
// live_prefix, ids} instead of order/live_ids. Match the retained revision
// and both array lengths before appending ids to both. Retain scene_revision
// only after applying a packet. On mismatch, request a reset.
CanvasGeometryPacket *canvas_scene_geometry(const char *tool,bool reset,bool compact);
CanvasGeometryPacket *canvas_preview_geometry(const char *tool,const CanvasPointerSample *samples,size_t count,int64_t epoch,size_t start);
const char *canvas_geometry_metadata(const CanvasGeometryPacket *packet);
const double *canvas_geometry_data(const CanvasGeometryPacket *packet);
size_t canvas_geometry_count(const CanvasGeometryPacket *packet);
void canvas_geometry_free(CanvasGeometryPacket *packet);


bool canvas_action(const char *tool, const char *input);
char *canvas_set_parameter(const char *id,const char *key,const char *value);
char *canvas_action_result(const char *tool, const char *input);
char *canvas_object_properties(const char *tool, const char *object_id);
bool canvas_view(const char *input);
bool canvas_input_precision(double factor);
bool canvas_set_fallback_paper(uint8_t r,uint8_t g,uint8_t b);
bool canvas_set_paper_grid(uint32_t pattern,double x,double y);
typedef void (*CanvasPaperMarkCallback)(void *user,bool dot,double ax,double ay,double bx,double by);
void canvas_paper_visit(uint32_t pattern,double x,double y,double scale,double left,double top,double right,double bottom,
    CanvasPaperMarkCallback emit_mark,void *user);
bool canvas_activate_tool(const char *tool);
bool canvas_interaction_profile(bool construction);
bool canvas_set_quick_draw(bool enabled);
bool canvas_screen_extent(double width,double height);
bool canvas_navigate(const char *base, double from_x, double from_y, double to_x, double to_y, double factor, double rotation);
char *canvas_document_paint(void);
bool canvas_set_document_paint(const char *catalog_json);
char *canvas_stage_pdf_notebook(const char *path, const char *input_json);
char *canvas_pdf_frame_create(const char *source_path,const char *input_json);
char *canvas_pdf_frame_update(uint64_t id,const char *input_json);
char *canvas_pdf_frames(void);
char *canvas_media_frame_create(const char *source_path,const char *input_json);
char *canvas_media_frames(void);
char *canvas_frame_rows(const char *type_id);
char *canvas_index_placements(const char *types);
char *canvas_context_placement(double x,double y,bool selected);
char *canvas_manage_placement(const char *id,const char *op,const char *label);
bool canvas_reveal_placement(const char *id,double x,double y,double width,double height);
char *canvas_saved_destinations_json(void);
char *canvas_notebook_resources_json(void);
bool canvas_notebook_resource_add(const char *expected, const char *name, const char *mime, const char *url, const char *source);
bool canvas_notebook_resource_materialize(const char *expected, int64_t id, const char *target);
bool canvas_notebook_resource_remove(int64_t id);
char *canvas_capture_viewport(double x,double y,double width,double height);
char *canvas_fit_viewport_target(const char *json,double x,double y,double width,double height);
bool canvas_save_viewport_destination(const char *label,double x,double y,double width,double height);
bool canvas_restore_viewport_destination(int64_t id,double x,double y,double width,double height);
bool canvas_add_saved_destination(const char *label,const char *provider,uint32_t schema,const char *payload_json);
bool canvas_rename_saved_destination(int64_t id,const char *label);
bool canvas_remove_saved_destination(int64_t id);
bool canvas_select_named_brush_color(const char *tool,const char *key);
bool canvas_undo(void);
bool canvas_redo(void);
bool canvas_save(void);
// Explicit local diagnostic recording. Stop returns an owned JSON string.
bool canvas_diagnostic_start(const char *build);
char *canvas_diagnostic_stop(bool *partial);
bool canvas_diagnostic_verify(const char *build,const char *bundle);
bool canvas_diagnostic_native_start(const char *build,const char *bundle,const char *scratch);
bool canvas_diagnostic_native_finish(const char *bundle);
char *canvas_notebook_pages(void);
typedef struct CanvasPageOutput CanvasPageOutput;
CanvasPageOutput *canvas_page_output(const char *id);
CanvasPageOutput *canvas_page_output_related(const CanvasPageOutput *root,const char *id);
char *canvas_page_output_placements(const CanvasPageOutput *snapshot,const char *kind);
CanvasGeometryPacket *canvas_page_output_scene(CanvasPageOutput *snapshot);
size_t canvas_page_output_asset_len(const CanvasPageOutput *snapshot,uint64_t id);
bool canvas_page_output_asset_copy(const CanvasPageOutput *snapshot,uint64_t id,uint8_t *out,size_t len);
void canvas_page_output_free(CanvasPageOutput *snapshot);
bool canvas_notebook_page_action(const char *input);
bool canvas_recover_notebook(const char *path);
bool canvas_export_notebook(const char *path);
size_t canvas_asset_len(uint64_t id);
bool canvas_asset_copy(uint64_t id, uint8_t *dst, size_t len);
char *canvas_menu(const char *tool);
typedef struct CanvasParameterPreviewSnapshot CanvasParameterPreviewSnapshot;
CanvasParameterPreviewSnapshot *canvas_parameter_preview_snapshot(void);
void canvas_parameter_preview_snapshot_free(CanvasParameterPreviewSnapshot *snapshot);
char *canvas_parameter_preview_sweeps(const CanvasParameterPreviewSnapshot *snapshot,const char *requests);
size_t canvas_parameter_preview_asset_len(const CanvasParameterPreviewSnapshot *snapshot,uint64_t id);
bool canvas_parameter_preview_asset_copy(const CanvasParameterPreviewSnapshot *snapshot,uint64_t id,uint8_t *dst,size_t len);
char *canvas_context_menu(const char *tool, double x, double y, bool global);
char *canvas_pen_context_menu(const char *tool, double x, double y);
char *canvas_hold_settings(const char *tool, double x, double y);
char *canvas_touch_context_menu(const char *tool,double x,double y);
char *canvas_keyboard_selection_context(const char *tool);
void canvas_free_string(char *value);
// Per-frontend input router, independent of the open notebook.
typedef struct CanvasInputRouter CanvasInputRouter;
char *canvas_input_defaults(void);
CanvasInputRouter *canvas_input_new(const char *profile);
char *canvas_input_update(CanvasInputRouter *router, const char *frame);
int32_t canvas_input_touch_tap(CanvasInputRouter *router, int32_t phase, uint64_t time, const char *contacts);
void canvas_input_reset(CanvasInputRouter *router);
void canvas_input_free(CanvasInputRouter *router);
// Platform-independent renderer policies and coverage. All arrays are
// borrowed for the call; the destination must be writable and disjoint.
typedef struct CanvasDamageRect { double left,top,right,bottom; } CanvasDamageRect;
typedef struct CanvasOrderedBounds CanvasOrderedBounds;
typedef struct CanvasOrderedQuery CanvasOrderedQuery;
typedef struct CanvasOrderedQueryView { const size_t *indices; size_t count; } CanvasOrderedQueryView;
CanvasOrderedBounds *canvas_ordered_bounds_new(const CanvasDamageRect *bounds,size_t count);
void canvas_ordered_bounds_free(CanvasOrderedBounds *index);
void canvas_ordered_bounds_set(CanvasOrderedBounds *index,size_t slot,CanvasDamageRect bounds);
void canvas_ordered_bounds_remove(CanvasOrderedBounds *index,size_t slot);
bool canvas_ordered_bounds_should_rebuild(const CanvasOrderedBounds *index);
CanvasOrderedQuery *canvas_ordered_bounds_query(const CanvasOrderedBounds *index,CanvasDamageRect bounds,const size_t *required,size_t count);
CanvasOrderedQueryView canvas_ordered_query_view(const CanvasOrderedQuery *query);
void canvas_ordered_query_free(CanvasOrderedQuery *query);
typedef struct CanvasDamagePixels { int32_t x,y,width,height; bool full; } CanvasDamagePixels;
CanvasDamagePixels canvas_render_damage(const CanvasDamageRect *rects,size_t count,bool known,double width,double height,double padding);
// Physical-pixel lattice: 256px interior plus 4px gutter on each edge.
enum { CANVAS_RASTER_TILE_SIDE=256, CANVAS_RASTER_TILE_GUTTER=4, CANVAS_RASTER_MAX_TILES=256 };
typedef struct CanvasRasterTile { int64_t key_x,key_y; double screen_x,screen_y; } CanvasRasterTile;
size_t canvas_render_raster_tiles(CanvasDamageRect extent,double offset_x,double offset_y,CanvasRasterTile *out,size_t capacity);
typedef struct CanvasRasterPlan CanvasRasterPlan;
typedef struct CanvasRasterBatches CanvasRasterBatches;
typedef struct CanvasRasterWork { CanvasRasterTile tile; size_t member_start,member_count; } CanvasRasterWork;
typedef struct CanvasRasterBatch { size_t first,count,member_start,member_count; } CanvasRasterBatch;
typedef struct CanvasRasterPlanView { const CanvasRasterWork *work; size_t count; const size_t *members; size_t member_count; } CanvasRasterPlanView;
typedef struct CanvasRasterBatchView { const CanvasRasterBatch *work; size_t count; const size_t *members; size_t member_count; } CanvasRasterBatchView;
CanvasRasterPlan *canvas_raster_plan(CanvasDamageRect extent,double x,double y,const CanvasDamageRect *objects,size_t count);
CanvasRasterPlan *canvas_raster_prefetch_plan(CanvasDamageRect extent,double x,double y,double dx,double dy,const CanvasDamageRect *objects,size_t count);
CanvasRasterPlanView canvas_raster_plan_view(const CanvasRasterPlan *plan);
void canvas_raster_plan_free(CanvasRasterPlan *plan);
CanvasRasterBatches *canvas_raster_batches(const CanvasRasterPlan *plan,const uint8_t *cold,size_t count);
CanvasRasterBatchView canvas_raster_batches_view(const CanvasRasterBatches *batches);
void canvas_raster_batches_free(CanvasRasterBatches *batches);
enum { CANVAS_RETAINED_TILE_SIDE=128 };
size_t canvas_render_complete_tiles(int64_t x,int64_t y,int32_t w,int32_t h,CanvasRasterTile *out,size_t capacity);
bool canvas_render_tile_contained(int64_t x,int64_t y,int64_t tx,int64_t ty,int32_t w,int32_t h);
// Thread-confined native resource cache. The core releases each resource
// via its backend destructor, including rejected insertions.
typedef struct CanvasTileCache CanvasTileCache;
typedef struct CanvasNativeTileKey { int64_t x,y; const uint8_t *scope; size_t scope_len; } CanvasNativeTileKey;
typedef void (*CanvasTileRelease)(void *);
CanvasTileCache *canvas_tile_cache_new(size_t budget,int32_t side,size_t max_entries);
CanvasTileCache *canvas_tile_cache_clone(const CanvasTileCache *cache);
typedef struct CanvasNativeTileCoord { int64_t x,y; } CanvasNativeTileCoord;
size_t canvas_tile_cache_keys(const CanvasTileCache *cache,const uint8_t *scope,size_t scope_len,CanvasNativeTileCoord *out,size_t capacity);
void canvas_tile_cache_free(CanvasTileCache *cache);
void canvas_tile_cache_clear(CanvasTileCache *cache);
size_t canvas_tile_cache_bytes(const CanvasTileCache *cache);
bool canvas_tile_cache_contains(const CanvasTileCache *cache,CanvasNativeTileKey key);
const void *canvas_tile_cache_get(CanvasTileCache *cache,CanvasNativeTileKey key);
void canvas_tile_cache_put(CanvasTileCache *cache,CanvasNativeTileKey key,void *value,size_t bytes,CanvasTileRelease release);
typedef struct CanvasTileLease CanvasTileLease;
typedef struct CanvasTileCreated { void *value; size_t bytes; } CanvasTileCreated;
typedef CanvasTileCreated (*CanvasTileCreate)(void *context);
CanvasTileLease *canvas_tile_cache_acquire(CanvasTileCache *cache,CanvasNativeTileKey key,void *context,CanvasTileCreate create,CanvasTileRelease release,bool *hit);
// Stable composition key + authoritative ordered member revisions.
// The callback loads the immutable prior resource (if non-null) and
// executes the indicated suffix, returning a distinct complete resource.
typedef struct CanvasCompositionMember { uint64_t id,revision; } CanvasCompositionMember;
typedef CanvasTileCreated (*CanvasTileCompose)(void *context,const void *base,size_t first,size_t count);
CanvasTileLease *canvas_tile_cache_compose(CanvasTileCache *cache,CanvasNativeTileKey key,const CanvasCompositionMember *members,size_t count,bool append,void *context,CanvasTileCompose compose,CanvasTileRelease release,uint8_t *kind);
const void *canvas_tile_lease_value(const CanvasTileLease *lease);
void canvas_tile_lease_free(CanvasTileLease *lease);
void canvas_tile_cache_remove(CanvasTileCache *cache,CanvasNativeTileKey key);
size_t canvas_tile_cache_invalidate(CanvasTileCache *cache,const uint8_t *scope,size_t scope_len,const CanvasDamageRect *damage,size_t count);
bool canvas_render_optional_work_allowed(uint64_t elapsed_ns,size_t completed,size_t requested);
double canvas_render_interactive_scale(double scale,bool interactive);
int32_t canvas_render_image_level(int32_t width,int32_t height,double projected_x,double projected_y);
typedef struct CanvasCoverageVertex { double x,y,alpha; } CanvasCoverageVertex;
typedef struct CanvasCoverageTriangle {
    CanvasCoverageVertex vertices[3];
    int32_t left,top,right,bottom;
    double area;
} CanvasCoverageTriangle;
typedef struct CanvasCoverageTile { int32_t x,y,width,height; } CanvasCoverageTile;
bool canvas_render_coverage(CanvasCoverageTile tile,const CanvasCoverageTriangle *triangles,size_t count,const size_t *indices,size_t index_count,uint8_t *out,size_t out_len);
// Experimental renderer-neutral swept contact mesh. Vertices are packed
// float attributes matching the generic shader pipeline.
typedef struct CanvasTexturedMesh CanvasTexturedMesh;
typedef struct CanvasTexturedVertex { float position[2],sweep[3],transfer[4],grain[4],material[4]; } CanvasTexturedVertex;
CanvasTexturedMesh *canvas_textured_mesh(const char *payload);
// 20 doubles per contact; at most 128 contacts per indexed chunk.
typedef struct CanvasContactChunk CanvasContactChunk;
typedef struct CanvasContactChunkView { const CanvasTexturedVertex *vertices; size_t vertex_count; const uint16_t *indices; size_t index_count; } CanvasContactChunkView;
CanvasContactChunk *canvas_contact_chunk(const double *values,size_t count);
CanvasContactChunkView canvas_contact_chunk_view(const CanvasContactChunk *mesh);
void canvas_contact_chunk_free(CanvasContactChunk *mesh);
typedef struct CanvasContactAccumulationPlan { bool clear; size_t first,end,live_first,live_end,checkpoint; } CanvasContactAccumulationPlan;
CanvasContactAccumulationPlan canvas_contact_accumulation_plan(bool has_cache,size_t cached,bool same_target,size_t common,size_t stable,size_t count);
size_t canvas_contact_accumulation_bytes(uint32_t width,uint32_t height,size_t bytes_per_pixel,size_t budget);
const CanvasTexturedVertex *canvas_textured_vertices(const CanvasTexturedMesh *mesh,size_t *count);
void canvas_textured_free(CanvasTexturedMesh *mesh);
// Local-space geometry is retained independently of the chosen renderer.
// Values are a suffix of five doubles per section; keep counts sections.
typedef struct CanvasRibbonGeometry CanvasRibbonGeometry;
typedef struct CanvasRibbonSection { double left_x,left_y,right_x,right_y,alpha; } CanvasRibbonSection;
CanvasRibbonGeometry *canvas_ribbon_prepare(const CanvasRibbonGeometry *prior,size_t keep,const double *values,size_t count);
void canvas_ribbon_free(CanvasRibbonGeometry *ribbon);
const CanvasRibbonSection *canvas_ribbon_sections(const CanvasRibbonGeometry *ribbon,size_t *count);
bool canvas_ribbon_uniform(const CanvasRibbonGeometry *ribbon);
bool canvas_ribbon_contour_safe(const CanvasRibbonGeometry *ribbon);
bool canvas_ribbon_changed_bounds(const CanvasRibbonGeometry *ribbon,const CanvasRibbonGeometry *prior,size_t keep,CanvasDamageRect *out);
// A CPU coverage plan is created at paint time, not during scene preparation.
typedef struct CanvasCoveragePlan CanvasCoveragePlan;
typedef struct CanvasRenderAffine { double xx,xy,yx,yy,tx,ty; } CanvasRenderAffine;
// Ordered CPU contact paint; initialized premultiplied RGBA float pixels.
// Pixel coordinates map to local paper via paper_from_pixel.
bool canvas_contact_paint_tile(const double *values,size_t count,CanvasRenderAffine paper_from_pixel,size_t width,size_t height,float (*rgba)[4],size_t pixel_count);
bool canvas_contact_chunk_paint_tile(const CanvasContactChunk *chunk,CanvasRenderAffine paper_from_pixel,size_t width,size_t height,float (*rgba)[4],size_t pixel_count);
typedef struct CanvasTileKey { int32_t x,y; } CanvasTileKey;
typedef struct CanvasTileWork {
    CanvasTileKey key;
    CanvasCoverageTile tile;
    size_t index_start,index_count;
} CanvasTileWork;
typedef struct CanvasCoveragePlanView {
    const CanvasCoverageTriangle *triangles;
    size_t triangle_count;
    const size_t *indices;
    size_t index_count;
    const CanvasTileWork *tiles;
    size_t tile_count;
} CanvasCoveragePlanView;
CanvasCoveragePlan *canvas_ribbon_plan(const CanvasRibbonGeometry *ribbon,CanvasRenderAffine transform,int32_t width,int32_t height,const CanvasCoverageTile *dirty,size_t dirty_count,const CanvasTileKey *cached,size_t cached_count,bool tight,bool cull);
CanvasCoveragePlan *canvas_ribbon_mapped_plan(const CanvasRibbonSection *sections,size_t count,int32_t width,int32_t height,const CanvasCoverageTile *dirty,size_t dirty_count,bool tight);
CanvasCoveragePlanView canvas_coverage_plan_view(const CanvasCoveragePlan *plan);
void canvas_coverage_plan_free(CanvasCoveragePlan *plan);
// Immutable local geometry, independent of native path and polygon objects.
// keep counts complete records (seven doubles for commands, two for points).
typedef struct CanvasRenderGeometry CanvasRenderGeometry;
enum { CANVAS_GEOMETRY_COMMANDS=0, CANVAS_GEOMETRY_POINTS=1 };
typedef struct CanvasRenderGeometryView { const double *values; size_t count; } CanvasRenderGeometryView;
typedef struct CanvasPointSpan { size_t start,count; } CanvasPointSpan;
CanvasRenderGeometry *canvas_render_geometry_prepare(uint32_t kind,const CanvasRenderGeometry *prior,size_t keep,const double *tail,size_t count);
void canvas_render_geometry_free(CanvasRenderGeometry *geometry);
CanvasRenderGeometryView canvas_render_geometry_view(const CanvasRenderGeometry *geometry);
CanvasPointSpan canvas_render_visible_points(const CanvasRenderGeometry *geometry,CanvasDamageRect query);
#ifdef __cplusplus
}
#endif
