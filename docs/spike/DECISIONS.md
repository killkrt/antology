# Decisions

ADR-style log of technical choices made during the spike. Written for a reader who has never seen this repo. Required by `docs/SPIKE_HANDOFF.md` §11. Decisions fixed by the handoff itself (§2: no WASM threads, GPU parallelism, instanced meshes, procedural leg animation, 2D sim / 3D render) are not repeated here.

Confidence: **measured** (backed by a number in `docs/RESULTS.md`), **reasoned** (argued, not measured), **guessed**.

Rules: append and correct; superseded entries stay, with a note pointing to the replacement.

---

## D1 — Web toolchain: Trunk *(backfilled from M0)*

- **Context:** need a Rust → wasm32 → static site build with a configurable public path for GitHub Pages (`/<repo>/`).
- **Options:** Trunk; raw `wasm-bindgen` CLI + `wasm-opt` + hand-written HTML/script; `wasm-pack`.
- **Choice:** Trunk 0.22.2.
- **Reason:** one command does cargo build + wasm-bindgen + wasm-opt + `--public-url` asset rewriting, has a dev server, ships as a Homebrew bottle and a prebuilt Linux release binary (fast CI install). `--public-url` prefixing was verified in M0.
- **Confidence:** reasoned (works; not compared against alternatives).

## D2 — wgpu features: WebGPU + Metal only, no WebGL fallback *(backfilled from M0)*

- **Context:** Q1 must measure real WebGPU support per browser.
- **Options:** wgpu default features (includes the GLES/WebGL2 backend); explicit feature list without `webgl`.
- **Choice:** `default-features = false, features = ["std", "metal", "wgsl", "webgpu"]`.
- **Reason:** a browser without WebGPU must fail visibly instead of silently falling back to WebGL2. Also smaller binary (assumption, not measured).
- **Confidence:** reasoned.

## D3 — Versions: latest stable at time of writing *(backfilled from M0)*

- **Choice:** Rust 1.100 (edition 2024, resolver 3), wgpu 31.0.1, winit 0.30.13 (0.31 was still beta), Trunk 0.22.2.
- **Reason:** handoff §5 asks for the latest stable wgpu; winit beta avoided.
- **Confidence:** reasoned.

## D4 — Device requested with the adapter's full limits *(backfilled from M0)*

- **Context:** later milestones need large storage buffers; the spike must report real per-browser limits.
- **Choice:** `required_limits = adapter.limits()`; adapter info/features/limits logged at startup.
- **Confidence:** reasoned.

## D5 — Deploy: GitHub Actions → Pages artifact, build on every push, deploy only from `main` *(backfilled from M0)*

- **Choice:** `.github/workflows/pages.yml`: build job on every push/PR (catches wasm breakage on feature branches), `upload-pages-artifact` + `deploy-pages` only on `main` (push or manual dispatch). Pages source "GitHub Actions". No COOP/COEP (impossible on Pages).
- **Confidence:** measured (deploy live, works in Safari/Chrome/Firefox, see `docs/RESULTS.md` Q1).

## D6 — Native/web split in one small module *(backfilled from M0)*

- **Choice:** `crates/spike/src/platform.rs` holds clock, async spawn (pollster natively, `spawn_local` on web), window/canvas creation, status output, and (M1) URL / CLI parameters. Everything else is shared.
- **Confidence:** reasoned.

## D7 — M1 fake motion runs in a compute shader writing the shared ant buffer *(M1)*

- **Context:** M1 must measure rendering cost; fake motion must not add CPU work or per-frame uploads that would confound it. M3 requires the render pass to read the simulation buffer directly.
- **Options:** CPU motion + `write_buffer` every frame; analytic motion in the vertex shader; compute pass writing a storage buffer.
- **Choice:** compute pass (`fake_motion.wgsl`) updates `array<Ant>` (16 B: pos.xy, heading, gait phase); the ant vertex shader reads the same buffer via `instance_index`. M2/M3 backends will write the same buffer layout.
- **Confidence:** measured for cost (GPU motion pass ≤ 0.05 ms at 100k natively); layout fitness for M2–M4 reasoned.

## D8 — Ant mesh: 204 triangles, legs animated around a per-vertex hip pivot *(M1)*

- **Choice:** procedural mesh in `ant_mesh.rs`: three UV ellipsoids (6×4, 36 tris each), six two-segment legs and two antennae as open triangular prisms. Each vertex stores position, normal, hip pivot, leg index (-1 = rigid). Vertex shader applies a tripod gait: swing about the vertical axis plus lift about the body axis during the forward swing, phase advanced by distance travelled. 40 B/vertex, 252 vertices, u16 indices. Back-face culling off (open prisms).
- **Confidence:** reasoned (looks right in native close-up screenshots).

## D9 — World size scales with ant count; camera frames the whole world *(M1)*

- **Choice:** constant density of one ant per 4 square units (`half_world = sqrt(N)`, min 20); on every count change the camera re-frames the whole world, so all ants are on screen. This is the worst case for vertex work and makes ants sub-pixel at ≥ 100k.
- **Consequence:** rendering numbers depend on framing and canvas resolution; both are shown in the HUD and must be recorded with each result.
- **Confidence:** reasoned.

## D10 — "Holds 60 fps" = mean ≤ 17.5 ms and ≤ 1 % dropped frames *(M1; superseded by D12 for the target fps, criterion shape kept)*

- **Context:** see `LESSONS.md` L6: p95 of frame intervals is ~17.7 ms natively even at 1k ants (jitter), so a p95 rule cannot discriminate.
- **Options:** p95 ≤ 16.7 ms (handoff §6 Go rule); p95 ≤ 17.5 ms; mean + dropped-frame fraction.
- **Choice:** sweep criterion mean ≤ 17.5 ms (60 Hz + 5 %) and dropped (interval > 25 ms) ≤ 1 %. Raw percentiles still recorded.
- **Confidence:** reasoned from native measurements; browser behaviour not yet measured. Needs owner sign-off because it reinterprets the Go rule.

## D11 — GPU timings via timestamp queries with a non-blocking readback pool *(M1)*

- **Choice:** request `TIMESTAMP_QUERY` when the adapter has it; one query set (compute begin/end, render begin/end), resolve + copy into one of 4 readback buffers per frame, `map_async` after submit, drain mapped buffers on later frames; skip when all are in flight. Never blocks. The compute pass always runs (empty when paused) so its timestamps stay valid.
- **Caveat:** durations are inflated under low load (`LESSONS.md` L7).
- **Confidence:** reasoned.

## D12 — Report the largest count at both 60 fps and 30 fps; criterion = mean + dropped frames *(M1, owner decision 2026-12-05)*

- **Context:** D10 needed owner validation. Owner chose the mean + dropped-frame criterion, and added that the rule should not be too strict: 30 fps at full load can be acceptable.
- **Choice:** the sweep takes a target `F` (`?sweep=60`, `?sweep=30`, keys `B` / `V`). Pass = mean interval ≤ (1000/F) × 1.05 and ≤ 1 % of intervals > (1000/F) × 1.5. Both the 60 fps and 30 fps limits are reported for every runtime. Raw p50/p95/p99 still recorded.
- **Consequence for the Go rule (handoff §6):** the p95 ≤ 16.7 ms wording is replaced by this criterion; the 30 fps result is reported alongside as an acceptable floor at full load. Recorded as a deviation in `docs/RESULTS.md`.
- **Confidence:** owner decision; criterion shape reasoned from native measurements (`LESSONS.md` L6).

## D13 — Close M1 with partial browser data; browser upper limits in M5 *(M1, owner decision 2026-12-05)*

- **Context:** owner ran Safari (10k measure, partial) and Firefox (60 fps sweep, partial at 20k); Chrome not run.
- **Choice:** Q2 is answered for the 10k target (holds 60 fps in Safari, Firefox and natively; native limit 134,500 at 60 fps). Per-browser 60/30 fps limits and Chrome (including its `timestamp-query`) move to the M5 test matrix.
- **Confidence:** measured for 10k (partial windows); browser limits not measured.

## D14 — Ant record grows to 24 B with a `flags` word *(M2)*

- **Context:** the CPU backend has a per-ant state (searching / carrying) that is worth seeing on screen to verify foraging; D7 fixed a 16 B layout.
- **Options:** keep 16 B and hide the flag in `phase` (e.g. +2π offset, invisible to sin/cos); add `flags: u32` + pad (24 B).
- **Choice:** `struct Ant { pos: vec2<f32>, heading: f32, phase: f32, flags: u32, pad: u32 }` (24 B, `common.wgsl`; Rust mirror `antsim::AntOut`). Bit 0 = carrying; the ant fragment shader tints carrying ants yellow-green.
- **Consequence:** M1 rendering numbers were taken with 16 B records; the extra 8 B per ant is assumed negligible for the vertex fetch (not measured).
- **Confidence:** reasoned.

## D15 — CPU simulation in a dependency-free crate `antsim`, plus a headless bench *(M2)*

- **Context:** Q3 asks for the single-threaded **WASM** cost of the CPU step. In-browser timings go through `performance.now()`, coarsened to ~1 ms (`LESSONS.md` L9), and every browser run needs the owner.
- **Choice:** `crates/antsim` (no dependencies) holds world layout, initial placement, parameters, PRNG and `CpuSim`; the spike depends on it. `antsim/src/bin/simbench.rs` runs the step headless and prints `SIMBENCH` lines; it builds natively and for `wasm32-wasip1`, run under Node's built-in WASI (`tools/run_wasi.mjs`). Node uses V8, the engine of Chrome, with a microsecond clock, so it is a V8/WASM reference without browser timer coarsening. Safari (JavaScriptCore) and Firefox (SpiderMonkey) numbers still come from the in-browser HUD / `MEASURE` lines.
- **Caveat:** Node WASI is not a browser; the number is a proxy for Chrome's WASM speed, not a Chrome measurement.
- **Confidence:** reasoned.

## D16 — Behaviour model and scenarios *(M2)*

- **Behaviour (per ant per step):** wander (hash noise × 8 rad/s); if the current target circle (nearest food when searching, nest when carrying) is within r + 5 units, steer straight at it (5 rad/s max), else sense the followed channel at three points 2.5 units ahead (±0.6 rad) and turn towards the stronger side if it beats the centre and exceeds 0.002; inside the target → flip state, turn 180°, reset the trail timer (delivery counted at the nest); deposit `exp(-0.03 · t)` per second (t = seconds since the last target) on the other channel, capped at 5 per cell; move at the per-ant speed (1.5–3 units/s); bounce off walls. Field: evaporation 0.05/s, diffusion 0.2/s (4-neighbour). Food never depletes.
- **Sparse:** ants uniform over the world (1 per 4 sq units), searching; initial trail timer = distance to nest / 2.25 so early to-home deposits form a gradient towards the nest. Nest at the centre (r = 6 % of half-size), 4 food circles at 65 % of half-size.
- **Dense:** ants start uniform in a disc of area = N ant discs at 80 % packing, all "carrying" with infinite sight of the nest centre and no state flip, so every ant pushes towards one point forever (handoff §6 worst case for contacts). Sensing is skipped (sight always wins), so behaviour is cheaper than in sparse.
- **Confidence:** guessed (hand-tuned; foraging works in a unit test: food is delivered within 60 s at 2,000 ants).

## D17 — Fixed simulation step: one step of 1/60 s per rendered frame *(M2)*

- **Context:** M1 fake motion used the measured frame interval as dt.
- **Choice:** every backend advances exactly one step of `SIM_DT = 1/60 s` per rendered frame. When the frame rate drops the simulation slows down instead of taking bigger steps.
- **Reason:** identical work per frame for CPU and GPU backends, deterministic and comparable contact behaviour (PBD stability depends on the step size).
- **Confidence:** reasoned.

## D18 — CPU contact solver details *(M2)*

- **Grid:** exact counting sort (count, inclusive prefix sum, backward scatter) over a uniform grid covering the whole world, cell = ant diameter (0.6). No fixed-capacity bins, so no overflow on the CPU (the GPU backend may use bins, handoff §5). Built once per step on the predicted positions; all Jacobi iterations use that grid.
- **Jacobi:** each ant sums ½·penetration·normal over overlapping neighbours in its 3×3 cells, then moves by `omega · sum / k` (k = number of contacts; `omega` = 1.5), reading from one buffer and writing the other (ping-pong). Coincident ants get a deterministic antisymmetric direction from a hash. Heading is not changed by contacts. Default 3 iterations (param `iters`, 1–8).
- **Stats:** overlapping-pair count and mean / max penetration measured inside the last iteration (zero extra cost); the GPU backend should use the same definition so Q4 can compare.
- **Gait:** phase advances with the actual displacement after contacts and wall clamp.
- **Confidence:** reasoned.

## D19 — Pheromone field as a storage buffer uploaded every frame *(M2)*

- **Choice:** two channels interleaved, `array<vec2<f32>>` row-major, cell = 1 world unit, capped at 512 cells per side (above ~65k ants the cell grows). The CPU backend uploads the whole field with `write_buffer` every step; the ground fragment shader reads it by cell index (nearest, no filtering) and blends blue (to-home) and red (to-food) with gain `1 - exp(-v)` (gain 3 saturated the whole world blue in the first native run).
- **Reason:** a storage buffer works for both the CPU upload and the M4 GPU variants (compute writes or atomics); avoids texture-format limits (`rg32float` is unfilterable).
- **Cost note:** 1.6 MB per frame at 50k ants (448² cells); timed as part of the `upload` stage.
- **Confidence:** reasoned.

## D20 — Backend seam: `SimBackend` trait *(M2)*

- **Choice:** `trait SimBackend { fn step(&mut self, queue, compute_pass); fn stats(&self) -> SimStats; fn set_params(&mut self, Params) }` in `crates/spike/src/sim.rs`. The renderer owns the shared ant and field buffers and recreates them, with the backend, on every count / backend / scenario change. CPU backends upload through the queue; GPU backends record into the frame's compute pass (bracketed by timestamps, reported as "GPU sim pass"). The M1 fake motion is kept as backend `fake` (rendering-only reference). All backends start from `antsim::initial_ants`.
- **Confidence:** reasoned (validated with one CPU and one GPU-side backend).

## D21 — M2 browser runs: Safari and Firefox only, run by the agent *(M2, owner decision 2026-12-05)*

- **Context:** Q3 needed browser numbers; the owner asked the agent to run them itself and to skip Chrome.
- **Choice:** the agent opens `http://localhost:8080/?ants=10000&scenario=<sparse|dense>&measure=60` (local `trunk serve --release`) in Safari and Firefox with `open -a`, waits 80 s and reads the finished `last run:` line from a screenshot of the HUD. Chrome is not run in M2 (V8 is covered by the Node WASI headless proxy, D15). Whether Chrome is still in the M5 matrix is not decided; ask the owner in M5.
- **Confidence:** owner decision.

## D22 — Option B measured only through its readback round trip *(M3, owner decision 2026-12-05)*

- **Context:** handoff §3 asks to measure Option B (behaviour on the CPU, contacts on the GPU) before dismissing it. In a browser the CPU cannot wait for the GPU synchronously; a hybrid needs the post-contact positions back on the CPU every frame.
- **Options:** full `hybrid` backend; measure only the decisive cost (per-frame readback round trip); skip.
- **Choice:** measure the round trip only. In-app: param `readback` copies the whole ant buffer (24 B/ant) to a mappable buffer every frame (pool of 3) and records submit → map-callback wall time. Headless native (`--gpubench --readback`): synchronous step + copy + map + read wall time per step.
- **Confidence:** owner decision.

## D23 — GPU backend structure *(M3)*

- **Choice:** `crates/spike/src/gpu_sim.rs` + `gpu_sim.wgsl` + `scan.wgsl`. One step = clear → behaviour → insert → [scan + scatter] → contacts × iterations → finish, all dispatches in one compute pass by default. Positions ping-pong between two `vec2<f32>` buffers (A = predicted, then A↔B per Jacobi iteration); the shared `Ant` buffer keeps the start-of-step position until `finish` writes the final one (gait phase from the actual displacement, as on the CPU). Explicit bind group layouts (group 0 = state, group 1 = pos in/out, two variants), pipeline-overridable constants `SORTED` / `LAST` select the grid mode and the stats-collecting last iteration. Workgroup size 64.
- **Behaviour:** the CPU behaviour minus pheromone sensing / deposit (M4). Dense never senses on the CPU either, so dense is the same logic on both backends (validated: positions agree to 4e-6 after one step).
- **Stats:** per-step atomics with per-workgroup reduction (pairs, penetration sum as 64-bit fixed point 1/65536, max as f32 bits, overflow, max cell occupancy, carrying; delivered cumulative), copied to a pool of 3 mappable buffers, read without blocking; the HUD / MEASURE only accumulate frames whose readback is new.
- **Confidence:** measured (correctness, see `docs/RESULTS.md` Q4).

## D24 — GPU grid: counting sort by default, bins kept as an option *(M3)*

- **Context:** handoff §5 suggests fixed-capacity bins (8 slots, atomic counters) and counting sort as the fallback "if bins misbehave".
- **Measured:** in the dense scenario the crowd compresses (`LESSONS.md` L14) to 30+ ants per 0.6 cell after 300 steps and 120+ after 720 steps. With 8-slot bins, 641 ants overflow at step 300 and 5,368 (54 %) at step 720 (10k); overflowed ants are invisible to their neighbours, so they pile up further (max cell 1,050–1,650) and the contact result diverges from the CPU (37k overlapping pairs instead of 387k). Counting sort (atomic count, 3-level-capable exclusive scan of 1024-element blocks, scatter by rank) matches the CPU at every checkpoint.
- **Choice:** `grid=sort` is the default; `grid=bins` (key G) stays for comparison. Sort costs more in the grid stage (10k: 0.026 vs 0.005 ms; 100k: 0.20 vs 0.07 ms, split-pass timestamps) but contacts dominate the step anyway.
- **Confidence:** measured.

## D25 — GPU stage timings via one compute pass per stage (opt-in) *(M3)*

- **Context:** WebGPU timestamps are per pass; per-dispatch timing is not in core WebGPU.
- **Choice:** param `gpustages` / key T records each stage (clear, behaviour, grid, contacts, finish) in its own compute pass with its own timestamp slots (`gpu_timer.rs`, slots 4 + 2k / 5 + 2k); default is one pass (total only), because extra passes add overhead.
- **Confidence:** reasoned.

## D26 — Headless GPU throughput = wall clock over back-to-back steps *(M3)*

- **Context:** waiting for the GPU after every step keeps it partly idle and the Apple GPU clocks down (`LESSONS.md` L7): the same 10k dense step read 2.7 ms with CPU work between steps vs 1.0 ms without. Timestamps resolved in the same command buffer were also stale for the last encoder on Metal (`LESSONS.md` L20).
- **Choice:** `--gpubench` submits the steps of a window back to back (no wait), syncs only on the window's last step, and reports wall ms/step as the GPU throughput; timestamps are kept as secondary information. The CPU runs the same steps afterwards, so contact stats are compared at identical step counts.
- **Confidence:** reasoned (wall ≈ timestamp mean at 10k: 0.405 vs 0.401 ms).

## D27 — Agent-run browser batches report through `sendBeacon` *(M3)*

- **Context:** M2 read browser results from HUD screenshots (slow, error-prone) and left tabs simulating after the runs (owner noticed CPU load).
- **Choice:** web param `report=PORT`: when a `MEASURE` / `SWEEP` finishes, the app sends the line with `navigator.sendBeacon` to `http://localhost:PORT/` and stops rendering (no more frames). A tiny local listener (Python `http.server` on 127.0.0.1, not in the repo) appends the lines to a file; a zsh script opens one URL per run with `open -a <Browser>`, waits for the new line, and closes Safari tabs via AppleScript. Firefox tabs stay open but idle.
- **Confidence:** measured (18 runs collected, Safari 27.2 and Firefox 161).

## D28 — M3 browser runs: Safari and Firefox, agent-run *(M3, owner decision 2026-12-05)*

- **Choice:** owner allowed on-screen runs (native + browsers) and confirmed the machine idle; Chrome skipped again. Whether Chrome is in the M5 matrix is still open (ask in M5).
- **Confidence:** owner decision.

## D29 — CPU and GPU pheromone model: sense the previous step's field, double-buffered deposits *(M4)*

- **Context:** M2's CPU behaviour deposited in place during the ant loop (later ants sensed same-step deposits of earlier ants); GPU ants run in parallel (`LESSONS.md` L26).
- **Options:** keep the CPU as is and accept a model difference; GPU atomics read during the same pass (racy, non-deterministic); double-buffer on both.
- **Choice:** both backends sense the field as it was at the end of the previous step; deposits go to a per-step buffer (`antsim::cpu` `deposit`, GPU `dep` / raster texture) applied as `min(field + deposits, cap)` right before evaporation + diffusion. Same order on both: behaviour (sense, deposit) → grid → contacts → finish → apply deposits → diffuse/evaporate. The ant record's padding word became the trail `timer` (f32) so the GPU knows the deposit intensity.
- **Confidence:** measured (positions agree to 7.6e-6 after one step, field to 7e-8).

## D30 — GPU deposit: both handoff variants built, atomic is the default *(M4)*

- **Context:** handoff §5: (a) render ants as points with additive blending into a texture ("try first"), (b) `atomic<u32>` fixed point.
- **Choice:** both, param `deposit=atomic|raster`, key D. Atomic: `atomicAdd(u32(amount * 2^24 + 0.5))` per ant into 2 counters per cell, cleared with `atomicExchange` in `field_apply` (resolution 6e-8, ≤ 256 units per cell and channel per step). Raster: behaviour writes (cell | channel << 31, amount bits) per ant; a point-list render pass with additive blend into a field-sized `Rg32Float` target (or `Rg16Float` without `float32-blendable`), cleared by the pass; `field_apply_raster` reads it with `textureLoad`. Default **atomic**: cheaper headless (+0.1 ms at 10k, +0.2–0.4 ms at 100k for raster), in-app native (0.71 vs 1.77 ms GPU sim, 10k sparse) and in Safari (pheromone stage 0.09 vs 0.75 ms), one compute pass, no optional feature.
- **Confidence:** measured.

## D31 — Pheromone kernels in their own module and bind group layout *(M4)*

- **Choice:** `sim_common.wgsl` (SimParams 192 B, Stats, pcg, wrap helpers) is prepended to every simulation module (`gpu_sim::sim_source`); behaviour moved from `gpu_sim.wgsl` to `pheromones.wgsl` with its own group 0 (params, ants, stats, field, field_tmp, dep, dep_rec = 6 storage) + the shared pos group (2 storage) = 8 storage buffers per stage, the WebGPU default limit (browsers may not raise it; not checked per browser). Raster `field_apply_raster` uses a third group with the texture. Stage `pheromones` added to split timing (6 stages); in raster mode the step spans compute → render → compute and the sim timestamps put begin on the first pass and end on the last (`StepCtx::compute_pass_ts`).
- **Confidence:** reasoned.

## D32 — Chrome removed from the test matrix *(owner decision 2026-12-05, M4)*

- **Choice:** owner: "rimuovi chrome". Chrome is no longer run in M4 or M5; the handoff Go rule's "Safari and Chrome" is read as Safari and Firefox. Owner also: browser performance runs belong to M5; M4 browser runs were limited to Safari (Firefox batch stopped before producing results).
- **Confidence:** owner decision. Assumption (agent's reading): removal applies to M5 too.

## D33 — HUD split into panels with clickable buttons; time acceleration *(owner request 2026-12-05, between M4 and M5, branch `feature/hud-panels`)*

- **Context:** owner: the single `#status` text block was invasive and unreadable, it was unclear which keys to use, and whether time could be accelerated (it could not: one step per frame, D17).
- **Choice:** `index.html` `#hud` = corner panels (`<details>`, collapsible): Simulation (state, pause/restart, speed, ants + presets, engine, scenario), Performance (fps, frame p50/95/99, sim step, GPU render, encode), Timing breakdown (collapsed), Colony (carrying, delivered, contacts, grid), View (camera help, frame, pheromones, hide all), Benchmark / Advanced / Device (collapsed; Benchmark auto-opens when a run starts). Every button has `data-cmd`; a click pushes it onto `window.antCmds`, drained once per frame by `platform::take_commands`; keys map to the same command strings (`App::key_command` → `App::handle_command`), so keys and buttons share one path. Rust writes values with `platform::hud_set/hud_class/hud_visible/hud_active` (cached: unchanged values cause no DOM writes). `mousedown` on buttons is `preventDefault`ed so the canvas keeps keyboard focus. Native has no panels (no-ops; title bar shows fps + speed). `#status` stays for loading / error / halted text.
- **Time acceleration:** `speed` ∈ {1, 2, 4, 8, 16} steps per frame (keys `,` / `.`, buttons, URL `speed=N`). Extra steps go in their own untimed submissions before the frame (backends write per-step uniforms via `queue.write_buffer`, which would collapse to the last value within one submission); the frame's own step is the GPU-timed one. HUD shows sim time and the effective rate (`speed × fps / 60`). Changing speed cancels a running measurement/sweep and resets stats. Result lines append ` speed N` only when N > 1, so 1× lines keep the M1–M4 format. **M5 measurements must run at speed 1.**
- **Risk:** the panels are DOM overlays over the canvas; if M5 browser numbers look worse than M4's, try `H` (hide all) to rule out compositing cost.
- **Confidence:** reasoned; layout checked in Safari 27.2 (screenshots, not committed), GPU 10k sparse at 8× held 60 fps.

## D34 — M5 reduced to three 60-s Safari runs *(owner decision 2026-12-06, M5)*

- **Context:** the planned M5 matrix (handoff §6: counts × backends × scenarios × Safari/Firefox/native, 10-minute sustained run, 60/30 fps sweeps, Q3 re-measure) would occupy the owner's machine for a long time.
- **Choice:** owner: "I don't want to block my PC for so long, let's simplify: one 1-minute test with 10k, one with 20k, one with 50k, Safari only". Agent chose the GPU backend (CPU already ruled out); owner chose the sparse (foraging) scenario over dense or both.
- **Consequences:** the Go rule is verified for 60-s runs only (thermal behaviour untested); Firefox data stops at M3 (no pheromones); Q3 stays provisional. Cold-load download time was measured with curl (no on-screen time). The recommendation (Option C) is written on M2–M5 evidence, with these gaps listed as risks in `docs/RESULTS.md`.
- **Confidence:** owner decision.
