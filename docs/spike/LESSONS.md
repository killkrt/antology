# Lessons

What went wrong or was surprising during the spike, and what fixed it. Written for a reader (human or Claude agent) who has never seen this repo. Required by `docs/SPIKE_HANDOFF.md` §11.

Rules: record only what actually happened or was measured; label assumptions. Append and correct; never delete — superseded entries keep a note saying what replaced them.

Entry format: **symptom**, **cause** (or "unknown" + what was tried), **fix / workaround**, **seen with** (versions).

---

## L1 — Headless Firefox cannot run WebGPU on macOS *(backfilled from M0)*

- **Symptom:** in headless Firefox, `canvas.getContext('webgpu')` returns `null`, even with `gfx.webgpu.ignore-blocklist = true`. The same page works in headed Firefox.
- **Cause:** unknown. Tried: headless mode with the blocklist pref override. Assumption: headless Firefox has no GPU-backed compositor surface for WebGPU.
- **Fix / workaround:** none. Automated headless browser testing of WebGPU was abandoned (dead end); all browser verification is manual by the owner.
- **Seen with:** Firefox 161, macOS (Apple M4), 2026-12-05.

## L2 — GitHub Pages deploy rejected for `main` *(backfilled from M0)*

- **Symptom:** CI build green, deploy job fails with `Branch "main" is not allowed to deploy to github-pages due to environment protection rules`.
- **Cause:** the first branch pushed to a new repo became the default branch, and GitHub auto-created the `github-pages` environment with a deployment-branch rule allowing only that branch. `main` was created later.
- **Fix:** set the default branch to `main` and allow `main` in the `github-pages` environment's deployment-branch rule (repo Settings → Environments).
- **Seen with:** GitHub Actions, `actions/deploy-pages@v4`, 2026-12-05.

## L3 — Personal machine details leaked into committed docs *(backfilled from M0)*

- **Symptom:** a progress file committed during M0 contained local machine / tooling details; the repo is public.
- **Fix:** history rewritten (`git filter-branch`) and force-pushed. Rule since then: never commit credentials, local paths, or local tool/auth state; the git author email is the only allowed personal detail.
- **Seen with:** 2026-12-05.

## L4 — glam 0.34 removed `Mat4::look_at_rh` / `Mat4::perspective_rh` *(backfilled from M1)*

- **Symptom:** compile error "no associated function `look_at_rh` / `perspective_rh` for `Mat4`".
- **Cause:** glam 0.33.2 moved view/projection constructors into `glam::camera` (deprecated on `Mat4`); 0.34 removed the old methods.
- **Fix:** `glam::camera::rh::view::look_at_mat4` and `glam::camera::rh::proj::directx::perspective` (the "directx" variant is the one documented for WebGPU: Y up, depth in [0, 1]).
- **Seen with:** glam 0.34.3, 2026-12-05.

## L5 — wgpu 31 API details that differ from older examples *(backfilled from M1)*

- `RenderPipelineDescriptor.vertex.buffers` is `&[Option<VertexBufferLayout>]` (wrap in `Some`).
- `TextureDescriptor` has a new required field `texture_binding_view_dimension` (pass `None`).
- `PipelineLayoutDescriptor.bind_group_layouts` is `&[Option<&BindGroupLayout>]`; `immediate_size` replaces push-constant ranges.
- `surface.get_current_texture()` returns the enum `CurrentSurfaceTexture` (Success / Suboptimal / Outdated / Lost / Occluded / Timeout / Validation), not a `Result`.
- **Seen with:** wgpu 31.0.1.

## L6 — Frame-interval p95 is dominated by scheduling jitter, not load *(M1)*

- **Symptom:** native (Metal, vsync) 10-s runs show p50 16.66 ms but p95 ≈ 17.6–17.7 ms and p99 18.4–21 ms **even with 1,000 ants** (GPU render pass ~3 ms). A "p95 ≤ 16.7 ms" (or ≤ 17.5 ms) rule would fail every count.
- **Cause (assumption):** the interval is measured with a clock read at callback time, so OS/event-loop scheduling jitter (±1 ms, occasional 25+ ms) leaks in; mean stays at 16.67 ms, so no frames are actually being lost in most cases.
- **Fix / workaround:** added a dropped-frame metric (interval > 25 ms = 1.5 × 60 Hz period) and made the 60 fps sweep criterion "mean ≤ 17.5 ms and dropped ≤ 1 %". Raw p50/p95/p99 are still recorded. Browser behaviour not yet measured. Owner accepted this criterion and added a 30 fps floor (`DECISIONS.md` D12).
- **Seen with:** native macOS, Apple M4, wgpu 31.0.1 Metal, winit 0.30.13, 2026-12-05.

## L7 — GPU timestamp durations are inflated at low GPU load *(M1)*

- **Symptom:** native GPU render-pass time ~3.0 ms with 1,000 ants and ~7 ms with 10,000 ants at 2940×1912, and 50k (13.5 ms) vs 100k (13.0 ms) not proportional. A GPU monitor showed the GPU at ~210 MHz.
- **Cause (assumption):** Apple GPU dynamic clocking — under vsync the GPU is lightly loaded and runs at low clocks, so per-pass durations measure a downclocked GPU. Not verified.
- **Workaround:** treat timestamp durations as upper bounds, not headroom; use the "largest ant count holding 60 fps" sweep as the primary Q2 metric (handoff §6 fallback metric).
- **Seen with:** native macOS, Apple M4, wgpu 31.0.1 Metal, 2026-12-05.

## L8 — zsh does not word-split unquoted variables *(M1, tooling)*

- **Symptom:** a benchmark loop `for a in "--ants=100000 --vsync=0"; do ./spike $a; done` silently ran the default 10,000 ants with vsync.
- **Cause:** zsh passes `$a` as one argument; `--ants=100000 --vsync=0` was parsed as an unknown flag.
- **Fix:** use `${=a}` in zsh (or an array). Always check the ant count printed in the result line.

## L9 — Browser `performance.now()` is coarsened to ~1 ms *(M1)*

- **Symptom:** in Safari and Firefox the HUD shows frame-interval p50/p95/p99 as whole milliseconds (17.00, 18.00) while the mean is 16.61–16.66 ms.
- **Cause (assumption):** timer precision reduction without cross-origin isolation (no COOP/COEP on GitHub Pages or the local Trunk server).
- **Workaround:** rely on the mean interval and the dropped-frame fraction (> 1.5 x period), which are robust to 1 ms quantisation; use GPU timestamp queries for sub-ms costs.
- **Seen with:** Safari and Firefox on macOS (versions not recorded), 2026-12-05.

## L10 — Browser adapter strings differ and are not identifying *(M1)*

- **Symptom:** Safari reports adapter name `apple`; Firefox reports an empty name (`<unnamed adapter>`). Device type is `Other` in both. Screenshots without browser chrome could not be attributed to a browser from the HUD alone.
- **Fix:** for future runs, record the browser name and version with each result (consider printing `navigator.userAgent` in the HUD).
- **Seen with:** Safari, Firefox on macOS, wgpu 31.0.1 WebGPU backend, 2026-12-05.

## L11 — Compute pass much slower in browsers than natively, cause unknown *(M1)*

- **Symptom:** fake-motion pass mean 0.193 ms (Safari, 10k) and 0.613 ms (Firefox, 20k) vs 0.019 ms natively (10k) and 0.040 ms (50k).
- **Cause:** unknown. Not investigated in M1. Proposed experiment (M3): time an empty compute pass vs the motion pass in each browser to separate fixed overhead from per-ant cost.

## L12 — Native window opened behind the editor; occluded window paced at ~120 Hz *(M2)*

- **Symptom:** a native smoke run launched from a background shell opened its window behind VS Code (screenshot showed only the editor). Its `MEASURE` line reported a frame-interval mean of 8.34 ms (sparse, 2k ants), while every visible native run in M1 was vsync-locked at 16.67 ms on the same machine.
- **Cause:** unknown. Assumption: macOS paces presentation differently for an occluded window, so the interval is not the display's vsync.
- **Fix / workaround:** native-only `--ontop` parameter (`WindowLevel::AlwaysOnTop`). Use it for every scripted native run, and treat runs from an occluded window as invalid.
- **Seen with:** macOS, Apple M4, wgpu 31.0.1 Metal, winit 0.30.13, 2026-12-05.

## L13 — Benchmarks contaminated by other workloads on the machine *(M2, process)*

- **Symptom:** the owner warned mid-session that other agents were running on the same machine (the menu bar showed ~25 % CPU while it was otherwise idle).
- **Fix / workaround:** ask the owner whether the machine is idle before any timing run. Label numbers taken under unknown load as exploratory, or as "contaminated" if the owner says to run anyway, and re-measure them in M5.

## L14 — Jacobi PBD with averaged corrections cannot hold a crowd under constant inward push *(M2)*

- **Symptom:** in the dense scenario (every ant walks towards one point forever), 10k ants with 3 iterations keep a mean penetration of ~0.11–0.13 (about 20 % of the 0.6 diameter) and a max close to a full diameter. More iterations help only slowly: 8 iterations still give ~0.09–0.10 mean. Sparse stays at ~0.006 mean.
- **Cause (reasoned):** dividing each ant's summed correction by its contact count (constraint averaging) makes pressure spread through the crowd about one ant per iteration, while every ant re-applies its full inward speed each step. The outer rings push faster than the corrections can travel to the centre.
- **Status:** these numbers are exploratory (unknown machine load; see L13), but the overlap values do not depend on timing. This is the "jitter / stability in dense crowds" input for Q4: the GPU backend must use the same scheme and the same overlap definition (`DECISIONS.md` D18). Things to try if the real project needs dense crowds: no averaging (plain sum with omega < 1), more iterations only near high k, Gauss-Seidel on the CPU, or behaviour that stops pushing when blocked (velocity from the PBD displacement).
- **Seen with:** `antsim` simbench, native, 2026-12-05.

## L15 — CPU time is dominated by contacts in dense crowds and is roughly linear in iterations *(M2, exploratory)*

- **Observation (unknown machine load, not a result):** native, 10k dense: contacts ~1.4–1.8 ms per Jacobi iteration; behaviour ~0.2 ms; grid ~0.3 ms. 10k sparse: behaviour ~0.6 ms (3 field samples plus atan2/exp/sin/cos per ant), contacts ~0.8 ms. Grid build cost scales with world area (dense array of cells over the whole world: 111k cells at 10k ants), not with crowd density.
- **Status:** to be replaced by the clean Q3 numbers in `docs/RESULTS.md`.

## L16 — In-app CPU step time is 2–3x the headless benchmark for the same code *(M2)*

- **Symptom:** native, 10k sparse: `simbench` total 1.43 ms per step, but the same `CpuSim` inside the spike (vsync, 60 fps) reports 4.14 ms (behaviour 1.40 vs 0.49 ms, contacts 1.77 vs 0.64 ms). Same build profile, same machine, same batch (under load, see L13).
- **Cause:** unknown. Assumption: at 60 fps the main thread sleeps between frames, so the CPU runs at lower clocks or on efficiency cores, while the headless loop keeps a performance core busy (compare L7 for the GPU).
- **Workaround:** use in-app numbers for frame-budget decisions; use headless numbers to compare code changes and runtimes. Proposed experiment (M5): in-app `vsync=0` vs vsync at 10k sparse.
- **Seen with:** native macOS, Apple M4, Rust 1.100 release, 2026-12-05.

## L17 — Dense-scenario cost grows with run length *(M2)*

- **Symptom:** 10k dense, 3 iterations: about 54k overlapping pairs per step after a 300-step exploratory run, 143k after 720 steps (headless), 227k in a 20-s in-app run; contact time grew with them (5.3 → 9.5 → 14.2 ms), with p95 about 2x the mean.
- **Cause:** see L14. The crowd keeps compressing, so more ants share each grid cell and the neighbour loops grow.
- **Fix / workaround:** always report the run length / warm-up with dense numbers, and compare backends after the same number of steps.

## L18 — Firefox returns equal timestamps for an empty compute pass *(M2)*

- **Symptom:** with the CPU backend (empty compute pass) Firefox's HUD stayed at "GPU timings: waiting…" for whole 60-s runs; Safari reported 0.022 ms for the same empty pass.
- **Cause:** Firefox writes equal begin and end timestamps for an empty pass, and `gpu_timer.rs` treated `end <= begin` as invalid, dropping the whole sample (the render pass too).
- **Fix:** accept `end == begin` as a zero duration. Applied after the M2 browser runs, so Firefox render times are missing for M2.
- **Seen with:** Firefox 161.0, macOS, wgpu 31.0.1 WebGPU backend, 2026-12-05.

## L19 — Fixed-capacity grid bins (8 slots) overflow massively in the dense scenario *(M3)*

- **Symptom:** GPU backend with `grid=bins`, 10k dense: 641 ants overflow at step 300 and 5,368 (54 %) at step 720; max cell occupancy 1,050–1,650; overlapping pairs 37k vs 387k on the CPU at the same step.
- **Cause:** the dense crowd compresses (L14): with counting sort the busiest 0.6 × 0.6 cell holds 30+ ants after 300 steps and 120+ after 720. Overflowed ants are not in the grid, so nobody pushes them away and they pile up further (positive feedback).
- **Fix:** exact counting sort on the GPU (`DECISIONS.md` D24), default `grid=sort`. Bins are fine in sparse (max cell 2–3, zero overflows).
- **Seen with:** native, Apple M4, wgpu 31.0.1 Metal, 2026-12-05.

## L20 — Metal (wgpu native): timestamps of the last encoder before a same-command-buffer resolve can be stale *(M3)*

- **Symptom:** headless bench in split-stage mode (one compute pass per stage, then a stats copy, an empty compute pass, then `resolve_query_set` in the same command buffer): the last stage's begin/end values were those of the previous step (smaller than the first stage's begin), so samples were dropped as negative durations; the empty compute pass's slots stayed 0 (never written).
- **Cause:** unknown. Assumption: on Apple GPUs the counter sample of the last compute encoder is written after the blit encoder that resolves the counters has already read the sample buffer (no dependency between them). Empty passes are not encoded at all, so they write nothing.
- **Workaround:** headless bench: rely on wall clock over back-to-back steps (`DECISIONS.md` D26) and treat timestamps as secondary. In-app the render pass follows the sim passes, so the sim samples are not last; a stale render sample would be one frame old (harmless for means). An empty compute pass is not a valid "zero" timing source on native Metal.
- **Seen with:** native macOS, Apple M4, wgpu 31.0.1 Metal, 2026-12-05.

## L21 — GPU step time doubles when the GPU idles between steps (DVFS), headless too *(M3)*

- **Symptom:** the same 10k dense GPU step (step 600–720) measured 2.74 ms (timestamps) when the CPU simulation ran between GPU steps, ~1.0 ms when the GPU steps ran back to back (wall clock and split timestamps agree).
- **Cause (assumption, consistent with L7):** Apple GPU dynamic clocking; an idle GPU drops its clock and the next step runs slow.
- **Fix / workaround:** headless throughput is measured with back-to-back submissions (`DECISIONS.md` D26). In-app timestamps at 60 fps include this effect; they are the number the frame budget sees, not the GPU's capacity.

## L22 — WGSL reserved words and hidden shader errors *(M3, tooling)*

- **Symptom:** wgpu's default error handler only printed "Shader 'gpu sim' parsing error"; the cause was a local variable named `target`, a reserved word in WGSL.
- **Fix:** wrap `create_shader_module` in `device.push_error_scope(Validation)` and print `module.get_compilation_info()` messages natively (`gpu_sim.rs`, `log_compilation`). Installing `naga-cli` was not possible in this environment.
- **Also:** zsh does not split `$B` with several flags (L8) — use an array `B=(...)` and `"${B[@]}"` in benchmark scripts; it bit again in M3.

## L23 — The M1 browser compute-pass numbers did not reproduce on an idle machine; empty-pass timestamps are meaningless *(M3, follows L11)*

- **Observation:** idle machine, fake-motion pass at 10k: Safari 0.065 ms, Firefox 0.039 ms (M1: 0.193 and 0.613 ms, from owner sessions with unknown machine state). An empty compute pass reads a constant 0.870 ms in Safari 27.2, 0.000 in Firefox 161 and natively (on native Metal the empty pass is not encoded at all, L20).
- **Status of L11:** the "10–30x slower in browsers" gap is not present on an idle machine (browsers within 1.5–2.5x of native for the motion pass). Cause of the M1 values remains unknown; assumption: load / GPU clocking during those sessions.
- **Rule:** never use an empty pass as a timing baseline; compare passes with real work.

## L24 — Browser map_async round trip is 12–18 ms for a 234 KB buffer *(M3)*

- **Observation:** GPU backend, 10k dense, copying the whole ant buffer back every frame: submit → map callback 11.96 ms mean in Safari 27.2, 18.05 ms in Firefox 161; frame rate unaffected. Natively the in-app value equals the frame period because callbacks only run at the next `device.poll`; synchronous native round trip is ~0.4–0.5 ms above the GPU step.
- **Consequence:** any design that needs GPU results on the CPU in the same frame (Option B) is not viable in browsers; GPU → CPU data must be occasional and latency-tolerant (HUD stats, as done here).

## L25 — Metal (wgpu native): timestamps split across passes come back stale headless *(M4, follows L20)*

- **Symptom:** headless `--gpubench` in raster deposit mode (step = compute pass with the begin slot → render pass → compute pass with the end slot): most samples had end < begin (end value from the previous step) and were dropped (0–9 of ~20 kept per window). In split-stage raster mode the `finish` stage and the pheromone end slot were often stale too. Atomic mode (one pass) kept ~8–20 samples per window.
- **Cause:** unknown; same family as L20 (counter samples of later encoders not yet written when the same-command-buffer resolve reads them). Assumption, not verified.
- **Workaround:** headless costs from wall clock over back-to-back steps (`DECISIONS.md` D26). In-app raster timestamps looked plausible (render pass follows the sim passes) but are noisier.
- **Seen with:** native macOS, Apple M4, wgpu 31.0.1 Metal, 2026-12-05.

## L26 — Sequential in-place updates in the CPU reference cannot be reproduced on the GPU *(M4)*

- **Symptom (anticipated before coding, confirmed by reading `antsim::cpu`):** M2's CPU behaviour deposited pheromone into the field inside the per-ant loop, so ant i+1 sensed ant i's deposit of the same step (a single deposit, 0.0167, exceeds the sensing threshold 0.002). A parallel GPU kernel cannot do this, so step-1 positions would have differed for ants sensing a freshly deposited cell.
- **Fix:** double-buffered deposits on both backends (`DECISIONS.md` D29). After the fix, sparse positions agree to 7.6e-6 after one step.
- **Rule:** write the reference model for parallel updates (read old state, write new state) from the start when a GPU port is planned.

## L27 — WebGPU binding size checks catch placeholder buffers *(M4, tooling)*

- **Symptom:** `Validation Error ... the buffer bound at binding index 6 is bound with size 4 where the shader expects 8` at the first dispatch.
- **Cause:** an unused variant buffer (raster deposit records in atomic mode) was created with the 4-byte minimum, but the shader declares `array<vec2<u32>>` (element size 8). The minimum binding size is one element of the runtime array.
- **Fix:** placeholder buffers must be at least one element of the declared type.

## L28 — Safari 27.2 exposes `float32-blendable`; rendering into float targets works for GPU scatter *(M4)*

- **Observation:** Safari 27.2 and native Metal (wgpu 31) both offer `float32-blendable`; the raster deposit (points with additive blending into an `Rg32Float` target) matches the atomic version to 6e-8 per cell after 10 steps. Firefox 161 not checked (M5).
- **But:** the raster path is slower than `atomicAdd` everywhere measured (extra render pass and pass breaks): Safari pheromone stage 0.75 vs 0.09 ms at 10k sparse.

## L29 — With the simulation on the GPU, rendering becomes the bottleneck *(M5)*

- **Observation:** Safari 27.2, gpu sparse, 60 s: GPU sim pass 0.37 / 1.05 / 1.42 ms at 10k / 20k / 50k, GPU render pass 3.9 / 8.9 / 10.8 ms. At 50k the frame still holds 60 fps but ~12 ms of the 16.7 ms budget is GPU work, ~90 % of it rendering (204-triangle instanced ants on a 2648x1742 canvas).
- **Implication for the real project:** for more ants or richer scenes, invest in ant rendering (LOD / impostors at distance, fewer triangles, canvas resolution) before optimising the simulation. Dense crowds are the exception (contact solver cost, L14).
- **Confidence:** measured, one browser, one machine.
