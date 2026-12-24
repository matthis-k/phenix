# Automatic renderer optimization contract

Core owns spatial indexing, conservative damage, resource caches, scheduling, resolution policy and render work planning. Backends own native allocation, drawing, submission and resource release. The document remains authoritative and renderer-independent.

Standard plugin primitives automatically receive compatible optimizations. For unknown bounds, use conservative whole-region work; never assume an object is invisible. For dynamic or nonlocal effects, preserve exact ordered rendering unless the contribution provides sufficient dependency information.

Optional mathematical extensions describe facts, not optimization commands:

| Optional mathematics | Core can derive |
| --- | --- |
| Conservative local bounds | Visibility, tile membership, localized damage |
| Bounds of changed geometry | Incremental invalidation and prefix reuse |
| Error bound for approximation at a given scale | Adaptive subdivision and level of detail |
| Analytic contact/coverage evaluation | GPU or CPU brush execution, accumulation |
| Dependency footprint (including neighboring pixels or objects) | Safe cache reuse, scheduling and invalidation |

Existing ObjectType::paint_bounds and ObjectType::contact_segments are examples of such inputs. Do not add an interface until a concrete shared consumer and conservative fallback are implemented. A plugin should never need to know whether the backend selects a tile cache, a GPU texture, or a CPU image. Custom math must not silently bypass the renderer's paint ordering or resource policies.

Interactive resolution buckets are a core policy; the native adapter chooses exact rendering whenever approximation is inappropriate. Final rendering is exact. The first integration is stable bounded hybrid raster runs, not a change to stored geometry or tool interactions.

Future work: generic deadline-aware work scheduler, native GPU raster production, dependency-scoped invalidation and automatic error-bounded geometry subdivision. Implement and verify these mechanisms in shared code before adding tool-specific mathematics.

The hybrid backend retains uploaded tile texture handles in the same generic resource cache used by CPU tiles. Visible scene nodes hold leases; the LRU budget estimates RGBA storage and excludes resources pinned by visible nodes after eviction. Native texture ownership remains on the render thread. Raster creation is still CPU QPainter followed by upload, not native GPU rasterization. Cold strips are materialized lazily on cache miss, with a maximum of one strip plus one cropped tile as CPU staging.

Interactive optional work admission is frame-wide and shared in `canvas_render::schedule::Budget`. Default: 2 ms monotonic elapsed time and four cold resource tasks per frame. Native adapters must not delay required paint: an incomplete tile run uses complete direct rendering, with admitted resources available for the next navigation frame. The settled frame uses exact rendering. This is a soft admission budget, not a hard deadline or preemptive scheduler; one raster task or required fallback can overrun it. No stale queued work is retained, and plugins do not participate in admission.

Shared resource caches support independent byte and entry limits, rather than artificially charging small resources as large ones. LRU metadata shares immutable keys with the resource index, so cache hits and evictions do not copy long paint signatures. Oversized replacements invalidate the prior value; visible resource leases remain valid until their owners release them. Byte costs are estimates of retained payloads, not total process or GPU allocation. Exact-view caching retains up to eight offscreen views within 24 MiB; the current view is separate.

Directional idle prefetch: core selects one offscreen tile band opposite the latest content translation, excluding visible tile identities and prioritizing the leading-edge center. The Qt adapter requests one idle pass 80 ms after exact navigation settle, cancels it on navigation or drawing, and uses the same soft work budget. A separate 4 MiB probationary cache prevents speculative entries from evicting demand resources; matching entries are promoted on demand. Content/scale signatures prevent stale promotion. No plugin-specific implementation and no recurring idle loop. Texture creation may defer actual GPU upload to Qt scene use, so prefetch is raster/texture preparation, not a guaranteed GPU upload. The original demand cache remains 32 MiB.

Analytic contact optimization: any contribution providing the existing `Contact` mathematical representation automatically receives the inverse-mapped kernel support mesh. The shared renderer derives the normalized sweep rectangle and projects it back into paper space, verifying conservative containment after float rounding; the previous oriented bounding box remains the fallback. Material, shader, paint order and indexed topology are unchanged. This reduces geometric fragment footprint for oblique anisotropic contacts, not necessarily frame time; CI unit tests measure area and containment, and existing scene checks exercise the renderer.

## Ordered scene broad phase

Use the shared platform-independent packed bounds hierarchy for editor and renderer queries. Renderer candidates retain authoritative paint-slot order; invalid or missing bounds stay visible, and explicit moving/replacement sources must be included. Stable-slot edits shadow the tree until the bounded overlay needs rebuilding. Structural reordering requires rebuilding. This index only selects candidates, not composition domains: preserve layer boundaries and contact/raster/coverage barriers, account for prefetch reach and conservative device-pixel padding, and compare exact frames against exhaustive traversal before activation. Native host integration is pending.

The first native integration uses the ordered index for ordinary raster candidates in the Qt GPU scene. Contact and coverage groups and the first ordinary group after contact remain unconditional candidates to preserve run boundaries. Candidate queries conservatively include full raster tiles and the prefetch band. Missing/invalid bounds remain visible. Transform/replacement previews and direct-paint parity retain exhaustive traversal. Stable prefix edits and changed slots (including the next slot's barrier status) use sparse index updates; shifted order triggers rebuild. CPU traversal and culling of contact/coverage groups are not yet optimized. PR #129 measurements (100,128 groups: ~110 ms inclusive traversal, ~1.5 ms raster planning) establish the baseline. Verify exact pixel parity and cache-reuse counters before further expansion.

CPU integration reuses the same scene index for committed raster repaint, cached damage, pan boundary expansion and stable coverage replay. The query encloses all device-region corners with conservative padding. Append suffixes remain cheap; transformed/replacement previews and direct-paint comparison stay exhaustive. CPU visited-group counts and inclusive traversal timings join the existing scene-stage artifact. CPU contact and coverage groups remain conservative unconditional candidates. GPU and CPU runtime speedups are not established until CI parity and benchmark measurements pass.

Scale-regression gate: fixed local-prefix fixtures keep remote ordinary pen paths beyond (4096,4096). Assert the rotated viewport's conservative candidate query contains at most the local count plus one possible contact barrier, and observed group traversal stays within four local-prefix passes on cold and settled local frames. These are fixture-specific deterministic work-count bounds, not hardware-dependent frame-time targets. Existing pixel comparisons remain mandatory. Mixed remote contact/coverage scenes are intentionally outside this assertion until their compositing broad phase is implemented.

Indexed preview traversal: the ordinary scene broad phase also includes all explicit hidden/transformed source slots plus their immediate successors. This retains moved-in objects and the first surviving boundary after consecutive hidden objects, including replacements that introduce contact geometry. CPU and GPU use the same required-slot query; direct reference paths remain exhaustive. The fixed-prefix work-count gate now includes live edit previews. PR #132 GPU scale CI confirmed median small-pan 7.05 ms and rotate/zoom 14.68 ms at 100,128 objects; the remaining exhaustive eraser preview visited all 100,128 groups. Preview improvements require fresh parity and work-count verification.

## Composition-aware culling

CPU contact groups with known bounds can use the same spatial index because they paint in place; GPU contact runs continue to keep unconditional barriers. Standalone offscreen GPU contacts avoid node synchronization only after flushing the preceding raster run, using the union of semantic and native contact bounds. The direct reference and culling counter paths retain their original behavior. CPU coverage retains every source and global color order while skipping expensive union/paint work for entire disconnected components outside the actual device extent; overlapping chains remain indivisible. A render-contract fixture verifies that dropping a remote component does not change pixel output or global color order. Large mixed-scene candidate counts are still not viewport bounded: GPU contact runs and coverage input collection/partitioning require further work. CI pending.

GPU coverage compilation now also skips complete disconnected components outside a conservative full-frame raster/prefetch envelope. The filter is frame-wide rather than strip-local because compiled fills are shared across strips; component keys, global color order, complete overlap chains and unsupported fallback primitives remain intact. The coverage-order regression uses two distinct translucent colors and asserts that incorrectly reordering them changes pixels. No timing claims before CI. Input collection and partitioning still scan all coverage sources.

User-test graphite placement follow-up: committed contact tile runs previously reconstructed an axis-aligned camera from m11, losing rotation and settled fractional phase. The committed contact executor now uses the full physical camera linear map, includes that map and settled fractional phase in tile identity, and preserves integer translation reuse. The real-window contact benchmark captures rotated, zoomed, fractionally translated live/committed strokes when entering the three-member tile-run path; changed-pixel support must overlap by >85% (allowing minor raster intensity/antialias differences). CI pending; this is a confirmed transform defect but the user's exact device reproduction remains unverified.

Compact native scene transport can append a suffix when the authoritative
change contains only new, visible objects at the end of paint order. The
consumer checks the base revision and both retained array lengths before
applying it. Replacement, reordering, skipped revisions, and reset still
send full order arrays. Ordinary JSON and noncompact native consumers
retain their existing contract. This optimizes scene publication, not
document persistence or the cost of the editor transaction.
