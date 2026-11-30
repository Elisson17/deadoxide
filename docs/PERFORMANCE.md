# Streaming and rendering performance

The desktop renderer still draws original sprites and depth maps. It does
not replace them with approximate meshes or reduce the simulation tick rate.

## Run and diagnose

```sh
cargo build -p zomboid-client
PZ_ROOT="$HOME/GOG Games/Project Zomboid/game/projectzomboid"
RUST_LOG=warn,zomboid_scene=debug,zomboid_client=debug \
  target/debug/zomboid-client "$PZ_ROOT" 32_45 \
  --player 8284.5 11658.5 --stream-radius 6 --no-zombies \
  --equipment-demo --profile --profile-output target/frame-profile.csv
```

`--profile` records frame intervals, CPU phases, simulation ticks, commits,
upload sizes, draw submission, surface acquisition, presentation, UI and
position. Intervals include pacing; CPU phases are wall-clock measurements,
not GPU timestamps. Close the window normally to flush the CSV and print
nearest-rank percentiles (excluding the first interval).

```sh
target/debug/zomboid-client "$PZ_ROOT" 32_45 \
  --player 8284.5 11658.5 --stream-radius 6 --no-zombies \
  --stream-benchmark 720 --profile-output target/stream-benchmark.csv
```

This benchmark uses the actual async stream publication scheduler and GPU
world renderer at 1280x720, an automated camera route in the reported problem
area, 60 Hz pacing and a final 60 stationary frames. GPU completion is
explicitly waited for; it excludes player input, simulation, animation,
window presentation and UI. It is not an interactive FPS benchmark.

## Implemented

- TextureCatalog decoded-page LRU (128 MiB per catalog), indexed source pages,
  decode reuse, global packing and bounded adjacent patch coalescing.
- Depth preparation on a dedicated worker. FIFO snapshots cannot become
  visible before color uploads and their actual depth data are ready.
- Color staging batches capped at 2 MiB aligned bytes / 128 rectangles
  (one larger indivisible rectangle is permitted). R8 depth transfers are
  batched too. The default 4 ms publication budget is soft: an atomic commit
  or GPU operation can exceed it.
- GPU texture growth copies the previous array on the GPU. In async desktop
  mode only the initial RGBA prefix remains on the CPU, while subsequent
  layers retain compact alpha-hit masks (one bit per pixel). Full CPU
  storage remains available on worker/offline/synchronous paths. The async
  consumer deliberately refuses synchronous streaming with partial CPU
  storage and stops on failed publication instead of drawing stale data.
- Bounded completion backlog; worker and foreground preserve FIFO and
  mutation order. Removed chunks are moved rather than cloned.
- Incremental presentation bands, reused GPU buffers and a bounded
  32 MiB/32-buffer recycle pool. Conservative viewport culling uses actual
  sprite rectangles, including overhangs.
- Visual interpolation at render frequency from the two last 30 Hz poses.
  Parent transforms and equipment are rebuilt from the same interpolated
  pose. Simulation, collisions and event timing remain authoritative.
- Optional per-band render-command bundles (`--depth-bundles`), disabled
  by default. This is not a framebuffer image cache.
- Default layered rendering uses original texture-pack page residency and
  a GPU chunk framebuffer cache, rather than the repacked GPU color atlas.
  `--direct-depth` selects the previous renderer for diagnostics.
- Source-page identity is the pack and PNG range, independent of physical
  GPU residence. Color uses the original hardware dimensions, source UVs,
  premultiplied RGBA8 and the ImageData mip chain. R8 depth is aligned to
  the source rectangles. A bounded asynchronous decode queue prepares the
  complete prospective working set before FIFO publication. Generations,
  active/staged pins, and LRU eviction prevent stale page references.
- Each admitted 8x8 chunk/two-level group is rasterized into its own
  premultiplied color and local-depth textures. Geometry and depth changes
  dirty the affected cache groups; unchanged frames reuse the actual
  framebuffer pixels. World items and translucent objects remain separate
  passes. Zoom-dependent rasters, color mipmaps, Depth16 local attachments,
  and a recycle pool are backed by real GPU resources.
- The original dry floor and ordinary W/N wall seam masks, preset maps
  and roof join metadata produce extra local raster draws. Parent depth
  maps use stable slots in a separately bounded R8 atlas. Classification
  caches square-local owner metadata by chunk revision; roof links are
  translated to the current global instance indices on each publication.
  Neighbor changes invalidate dependencies, while unaffected metadata
  survives streaming. Removed chunk metadata is pruned.

`--stream-budget-ms N` sets a positive soft publication budget.
`--no-interpolation` disables presentation interpolation for diagnostics.
`--no-async-stream` retains the synchronous diagnostic path.

## Original architecture and remaining differences

Original Java references include Texture, TextureIDAssetManager,
TexturePackDevice, TileDepthTextures.loadDepthTextureImages,
RenderThread.flushInvokeQueue, FBORenderChunk, FBORenderLevels,
FBORenderChunkManager and FBORenderCell.performRenderTiles.

GPU page residency is bounded by `DEADOXIDE_GPU_PAGE_MIB` (default 1536
MiB), accounting for all color mip levels and the aligned R8 depth level.
The active and prospective sets must fit together; otherwise publication
reports a budget error rather than evicting live references. The FBO cache
has a separate 256 MiB budget, including transient raster space. The packed
parent-depth cache is separately bounded. These are Rust-side budget policy
choices, not measured limits from the Java renderer. Driver overhead and
CPU-side caches are not included in these GPU byte counts.

The CPU atlas remains for placement and picking compatibility; its packed
color image is not uploaded in the default page path. Depth crop/result
caches and CPU presentation data can still grow. Initial upload and atomic
snapshot publication can exceed the soft frame budget. Geometry extending
beyond admitted chunk bounds uses the explicit direct fallback instead of
being clipped. The current world presentation does not implement all Java
dynamic cutaway, lighting, water, wind, and model-dependent render branches.
NW split-wall and water shoreline seams, vegetation flattening and some
generic sprite offsets/scaling likewise remain outside the admitted static
path. The legacy diagnostic atlas does not implement supplemental inherited
depth and seam draws. Source pack selection follows the original 2x mount
precedence, with unmounted packs retained only as a compatibility fallback.
This is not a claim of complete pixel parity with the original game.

To verify actual cache reuse, mutation and zoom on installed map assets:

```sh
target/debug/zomboid-client "$PZ_ROOT" 32_45 \
  --player 8284.5 11658.5 --stream-radius 6 --no-zombies --fbo-trace
```

The trace reads GPU pixels back, checks stable frame identity, and checks
opaque and translucent door mutations separately. It also renders a
high-resolution zoom variant. The ignored GPU tests in `gpu_pages` check
source-page uploads, mip readback, incremental R8 upload and generation-safe
eviction, including sharing a color texture across conflicting depth generations.

## Measured result (RX 7600, debug profile with optimization)

The initial interactive log contained a 267 ms frame and a 251.1 ms
render-upload peak. The first automated route after async preparation and
batching completed 103 commits in 780 frames; P99 interval was 17.0 ms,
maximum 59.2 ms. Instrumentation then isolated the remaining atlas expansion:
48.22 ms to expand the foreground RGBA backing from one layer to two.

After retaining only alpha bits for the new foreground layers, the expansion
on the same automated route took 0.26 ms. The route again completed 103
commits in 780 frames. Interval P50/P95/P99 were 16.74/16.77/16.98 ms,
maximum 17.50 ms; CPU phase total maximum 10.86 ms, combined color and
depth/instance update maximum 6.15 ms, and zero intervals above 33 ms.
Results are in `target/stream-benchmark-alpha.csv` and
`target/stream-benchmark-alpha.log`. The earlier interactive observation
is not a controlled baseline for the automated route.

With original source pages, local FBO depth and packed inherited-depth
slots enabled, the same 780-frame route completed 101 publications, with
21,319 cache hits, 76 persistent raster builds, 36 transient rasters and
46 cached raster evictions. No group required the direct fallback. The
final source-page working set contained 172 resident / 151 pinned pages,
approximately 1,089 MiB, and the FBO pool accounted for 227 MiB. At a
deliberately tighter 1,050 MiB source-page budget the route still completed
with seven source-page evictions and 165 resident / 151 pinned pages.
The default-budget run measured intervals P50/P95/P99 of
16.74/40.75/50.76 ms (including first-frame startup outliers). This version
therefore reduces repeated raster work but regresses streaming-frame
latency relative to the earlier direct renderer: classification and
geometry preparation remain CPU work on snapshot publication. Logs:
`target/stream-benchmark-fbo-packed.*` and
`target/stream-benchmark-fbo-pressure.*`. These measurements preceded the
subsequent seam rendering and per-chunk metadata cache work.

The consolidated build (seams, original pack precedence and chunk
metadata revisions) completed the route again with 101 publications,
21,414 cache hits, 76 persistent builds, 36 transient rasters and zero
direct fallbacks. It reused 1,172,963 square classifications and recomputed
107,126, with median classification time 4.69 ms. P50/P95/P99 frame
intervals were 16.74/33.13/46.16 ms; the cold first raster was responsible
for the maximum interval of 292.93 ms. The 1,150 MiB source-page budget
contained 172 resident / 151 pinned pages at the end (no evictions on
this run). The previous tighter-budget eviction run and explicit GPU
eviction/readback tests validate the eviction path separately. The final
route still has publication-latency regressions versus the earlier direct
renderer; the FBO is not an unconditional speedup. See
`target/stream-benchmark-fbo-consolidated.*` and
`target/fbo-trace-consolidated.log`.

### Shared depth regression and zoom-out cap (2026-11-30)

The character render pass now stores shared world depth rather than
leaving its contents undefined before the FBO translucent pass. Private
character depth can still be discarded. The real-asset RX 7600 FBO trace
at (8284.5, 11658.5) compares the world-only image to the image with the
3D player: 331 changed pixels inside the model region and zero outside.
Opening an ordinary window changed 2371 pixels; the door mutation and
zoom checks also passed (`FBO TRACE OK`, `target/window-fbo-fixed.log`).
The corrected image is `target/fbo-world-with-player.png`.

Desktop scroll zoom now caps zoom-out at reciprocal scale 0.5 (200%
original world-pixel zoom), rather than 0.05 (2000%). The installed Java
`MultiTextureFBO2` configured with `Core.initOptionsINI`'s default 2x zoom
levels returned maximum 2.0, including after 100 zoom-out requests. The
Rust scroll-limit test passed. Continuous scrolling, the existing zoom-in
limit and explicit diagnostic screenshot zoom are unchanged. Optional
original 225%/250% settings and exact stepped zoom behavior are not
implemented by this change. No new interactive FPS measurement is claimed.

### Incremental FBO geometry and source remapping (2026-11-30)

The interactive release profile `target/performance-novo.csv` recorded 7,726
frames, 93 stream publications, P50/P95/P99 of 16.67/16.96/28.21 ms,
and a median 21.48 ms in depth/instance synchronization on publication
frames after startup. This is CPU synchronization time, not a GPU timestamp.

The FBO now retains immutable chunk-local sprite metadata and placement
summaries keyed by scene revision. Roof joins identify square+sprite ordinal,
not moving global indices. Stream publication merges prospective depth usage
without sorting the entire sprite stream. A per-placement index preserves
first-occurrence depth fallback in global painter order. Geometry sync replaces
only dirty chunks, including removal of absent opaque and dynamic groups.
Dependencies include changed source page generations, recycled parent-depth
slots, and cross-chunk roof joins. Exact geometry comparisons still decide
whether cached rasters are dirty. Source UV/depth remaps are reused only while
name, kind, placement, and active residency generation match; parent texture
bindings are created once per page. This does not change render quality,
stream radius, simulation rate or the configured FBO/page budgets.

A controlled release baseline at 1280x720, 200% zoom-out, radius 6 and
1,150 MiB source-page budget (`target/stream-benchmark-release-before-incremental.*`)
completed 780 frames / 103 commits, with P50/P95/P99 of 16.74/27.19/31.34 ms.
Median publication depth/instance sync was 21.70 ms. The first incremental
version (`target/stream-benchmark-release-incremental.*`) completed the same
780 frames / 103 commits and identical FBO builds/hits and source uploads.
Its P50/P95/P99 were 16.74/16.81/21.05 ms, median publication sync 8.66 ms.
It rebuilt 6.82% of resident sprite geometry across steady-state publications;
median 1,554 of 24,511 sprites and 10 dirty chunks. Median geometry batching
fell from 7.14 to 0.52 ms. Seven release FBO-trace PNGs were byte-identical to
the saved pre-change release trace, including the player, doors, windows
and high-resolution zoom. The comparison establishes port-to-port regression
coverage, not original Java pixel parity. Cold startup and interactive FPS
require separate measurement.

The final incremental version (`target/stream-benchmark-release-incremental-final.*`)
completed 780 frames / 103 publications with the same 21,414 FBO hits,
76 builds, 46 raster evictions, 36 transient rasters, zero direct fallbacks,
and identical source-page upload counts. P50/P95/P99 were
16.74/16.76/16.96 ms; median publication depth/instance sync fell to
6.50 ms (70.1% lower than the controlled release baseline). Median geometry
batching was 0.45 ms; remapping 1.49 ms. Excluding the first three frames,
maximum interval was 19.97 ms (baseline 34.69 ms). The cold maximum was
140.49 ms; this is not a zero-hitch startup claim. A tighter 1,050 MiB budget
completed all 103 publications with seven source-page evictions, no direct
fallback, and P99 18.12 ms (`target/stream-benchmark-release-incremental-pressure.*`).
The final release `--fbo-trace` again produced seven byte-identical PNGs
compared with the original Rust release baseline. Scene tests: 66 passed,
10 ignored; client tests: 47 passed, 5 ignored. Final release build and
`git diff --check` passed. Interactive player simulation and zoom changes
are excluded from this controlled offscreen benchmark and must be reprofiled
in a normal desktop run.

### Streamed collision correctness follow-up (2026-11-30)

Incremental publication previously omitted the aggregate square property pass
performed by initial loading. Affected resident chunks now recalculate properties
after WorldGen postprocessing and before publishing their collision matrices.
This is confined to the existing affected-chunk set, not an additional per-frame
world scan or global rendering rebuild. The original-asset regression now blocks
movement against streamed authored fences, solid furniture and walls; the two
existing batching/presentation equivalence tests also pass. The cost of the
additional property pass has not yet been profiled interactively.
