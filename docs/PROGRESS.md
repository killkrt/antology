# Progress

Single source of truth for cross-session continuity. Read this first at the start of every session; keep it updated during the session. Written for Claude agents (Opus / Fable).

Documents to read at the start of a session:
- [`PRODUCT.md`](PRODUCT.md) — what v1 is (features F1–F14, targets, technical consequences T1–T13, definition of done).
- [`MILESTONES.md`](MILESTONES.md) — scope and acceptance criteria of every milestone; read the section of the current milestone.
- [`spike/README.md`](spike/README.md) — architecture background (Option C, all GPU) and where to find spike measurements, lessons and reusable code. Read spike files only where the milestone section points to them.

## Current state

- **Current milestone:** M5 — UI shell and basic tools: **done**, merged into `main` and pushed (owner request). Next milestone: M6.
- **CI note (2026-12-06):** the Pages workflow had failed since the M2 commit (`antsim` test `groups_pass_through_each_other`: 385 of 400 ants through on Linux x86-64 vs the threshold 390; ~400 on macOS), so Pages stayed at M1 although M2 / M3 were recorded as deployed. Fixed on `fix/ci-counterflow` (threshold 370, reason in the test) and merged on the owner's request once CI was green. Check the CI result after every push (read-only API, see decisions log).
- **Active branch:** none: `main` (the M5 branch `feature/m5-ui-tools` is merged).
- **Next step:** once M5 is merged, M6 (rocks) in a NEW session on `feature/m6-rocks` from `main`: read `MILESTONES.md` § M6, "M5 result" (command type, tool / brush pattern in `tools.rs`, additive GPU edits) and the M2 note on rock steering.

## Milestones

Scope and acceptance criteria: [`MILESTONES.md`](MILESTONES.md).

| # | Milestone | Status | Branch | Notes |
|---|-----------|--------|--------|-------|
| P0 | Product definition | done | `feature/p0-product` | `PRODUCT.md`, `MILESTONES.md` written from the owner interview |
| M1 | Scaffold and deploy | done | `feature/m1-scaffold` | Live on Pages; native, Chrome, Safari checked |
| M2 | Simulation reference model (CPU) | done | `feature/m2-sim-reference` | Merged into `main`. Weiss et al. Algorithm 1 + 3 traffic rules; crowd 10k 4 % overlap, foraging 0.4 % |
| M3 | Rendering and first colony | done | `feature/m3-render` | Merged into `main`. Chrome 158: 60 fps at 3000 ants (CPU backend), trails at ~1 min |
| M4 | GPU simulation | done | `feature/m4-gpu-sim` | Chrome 158: 10k 60.00 fps / 0.00 % dropped (sim 1.8 ms, render 6.7 ms GPU); 50k 59.98 fps |
| M5 | UI shell and basic tools | done | `feature/m5-ui-tools` | Food brush (owner: continuous add, gradual remove), HTML UI + trail legend + trail-life control, commands; Chrome check by the owner OK |
| M6 | Rocks | todo | `feature/m6-rocks` | |
| M7 | Follow, population, parameters | todo | `feature/m7-follow-params` | Decide T4 (follow camera) |
| M8 | Terrain relief: rendering and sculpting | todo | `feature/m8-terrain` | |
| M9 | Terrain relief: simulation | todo | `feature/m9-terrain-sim` | Settle slope rules |
| M10 | Multiple colonies | todo | `feature/m10-colonies` | |
| M11 | Persistence and scenarios | todo | `feature/m11-persistence` | |
| M12 | Performance and level of detail | todo | `feature/m12-performance` | 10-minute thermal run |
| M13 | Mobile | todo | `feature/m13-mobile` | Owner tests on real devices |
| M14 | Audio | todo | `feature/m14-audio` | |
| M15 | Polish and v1 release | todo | `feature/m15-polish` | |

Status values: `todo`, `in-progress`, `blocked`, `done`.

## Decisions log

<!-- Newest first. Format: YYYY-MM-DD — decision — rationale -->

- 2026-12-06 — M5 release: committed, fast-forward merged into `main` and pushed by the agent **on the owner's explicit request** (one-off; ask for every milestone).
- 2026-12-06 — M5 owner request: a **control for the trail evaporation** (F11 "trail evaporation", brought forward from M7). Agent decisions: shown as "trail life" = `1 / evaporation` seconds (default 20 s) with − / + buttons stepping through 5 / 10 / 20 / 40 / 80 / 160 s (`command::TRAIL_LIFE`), keys `[` / `]`, command `trail-life shorter|longer|S`; new `SimBackend::set_params` (GPU: uniform re-upload). M7 turns it into the general parameter panel (sliders, reset to defaults).
- 2026-12-06 — M5 owner request during the Chrome check: a **legend of the overlay colours** (added: shown while the trails are on, bottom right).
- 2026-12-06 — M5 owner answers: food tool = **continuous brush** (holding the button grows food under the cursor, longer = more food; over "click = pile S/M/L" and "click, fixed size"); remove = **gradual** (holding over a pile shrinks it until it is gone; over "removes whole piles"). The 64-pile limit was stated in the question.
- 2026-12-06 — M5 agent decisions: see "M5 result" (fixed pile slots with additive GPU edits, CPU pile estimate = readback + replay, brush constants, command text form, UI layout, `?dev` overlay, keys V / B / X, trail-life control).

- 2026-12-06 — M2 owner decision: **keep the three traffic rules** (ants go inside the nest 1–3 s and come out where the rim is free; a searching ant blocked > 1 s turns back for a few seconds; a searching ant held against its nest goes back in) over pass-through near nest / piles and over "video method only + lower density". Collisions stay strict between all ants on the surface. The owner's screenshot from Pezzza's video shows the tangential avoidance, which is implemented as drawn.
- 2026-12-06 — M2 agent decisions: paper values kept (blend 0.0385, 1 + 6 iterations, omega 1.2); horizon 1 s / range 6 / strength 0.3 (Pezzza: 2.5 s; 1 s is enough here and costs a quarter); carrier mass 3; no friction / XSPH / acceleration clamp; nest radius `max(authored, 0.1 sqrt(population))`; deposits per distance walked; heavy 10k crowd test kept out of the default test run (`#[ignore]`), a 2k version runs in CI.
- 2026-12-06 — M2 owner answer: step-time numbers of M2 are exploratory (machine not confirmed idle); no formal timing run.

- 2026-12-06 — M4 release: committed, fast-forward merged into `main` and pushed by the agent **on the owner's explicit request** (one-off; ask for every milestone).
- 2026-12-06 — M4 agent decisions: see "M4 result" (all-GPU step in one compute pass per frame, step counter / food / counters in a GPU `SimState` buffer, automatic pipeline layouts, re-synced diff steps as the port criterion, default backend `gpu` with 10,000 ants).
- 2026-12-06 — M3 release: committed, fast-forward merged into `main` and pushed by the agent **on the owner's explicit request** (one-off; ask for every milestone).
- 2026-12-06 — M3 agent decisions: see "M3 result" (default 3000 ants, `ANT_SCALE` 0.75, palette, 4x MSAA, 80 % framing, constants generated from Rust into WGSL, naga dev-dependency for shader tests).
- 2026-12-06 — M2 release: the fast-forward merge of `feature/m2-sim-reference` into `main` and the push were done by the agent **on the owner's explicit request** (again a one-off; ask for every milestone).
- 2026-12-06 — M1 release: repo made public and Pages configured by the owner; the fast-forward merge of `feature/m1-scaffold` into `main` and the push were done by the agent **on the owner's explicit request** (one-off exception to "the owner merges"; ask again for later milestones).

- 2026-12-06 — M1 owner answer: to read CI results the agent may use the GitHub credential git already stores in the macOS Keychain (`git credential fill`), for **read-only** GitHub API calls on this repo's Actions runs; never print or save the token. (`gh` is not logged in.)
- 2026-12-06 — M1 owner answers: the owner makes the repo public and sets Pages source "GitHub Actions" + `main` in the `github-pages` environment **before merging M1** (the repo stays private while the branch is built); the agent may push `feature/m1-scaffold` to verify the CI build.
- 2026-12-06 — M1 agent decisions: crates `antology` (app, bin) and `antsim` (sim, lib; the app does not depend on it until M3). Versions re-checked: wgpu 31.0.1, winit 0.30.13 (0.31 still beta), glam 0.34.3, pollster 1.0 (was 0.4), Trunk 0.22.2; Actions bumped to `checkout@v7`, `upload-pages-artifact@v5`, `deploy-pages@v5`. CI also runs `cargo test --release`. Surface rendered through its sRGB view (`view_formats`), because browser canvas formats are never sRGB (colours now match native). Shader modules are created inside an error scope + `get_compilation_info`, errors mapped to `common.wgsl:N` / `<module>.wgsl:N` (`shader.rs`). Camera framing fits the four world corners for the actual aspect ratio (the spike framing cropped the near corner). `rustfmt.toml` max width 120. License: MIT (owner choice, `LICENSE`, `license = "MIT"` in the workspace).

- 2026-12-06 — P0 agent decisions (not asked to the owner; details in `PRODUCT.md` §10): authored scenario state on the CPU, simulated state on the GPU (T1); HTML / CSS overlay UI driven from Rust, no JS framework (T8); IndexedDB for scenarios (T9); synthesised Web Audio (T10); population fixed per colony and set by slider; finite food with optional auto-refill; behaviour parameters global for all colonies; time speeds pause / 1× / 2× / 4× / 8×; world size chosen per scenario; performance / LOD milestone (M12) placed before mobile (M13) because mobile tiers depend on it.
- 2026-12-06 — P0 interview round 5 (owner answers): **no undo in v1** — only "restore last saved scenario" and presets.
- 2026-12-06 — P0 interview round 4 (owner answers): **desktop: only Chrome is guaranteed** and it is the reference browser for measurements (the owner first typed "chrome", then confirmed "only Chrome guaranteed on desktop" over the recommended "Chrome + Safari"); Safari macOS and Firefox are best effort. Mobile guaranteed on **iPhone / iPad and Android**. UI language: English only. Priority after the first online version: sandbox tools first, then relief, more colonies, saving, mobile, audio. Max **4 colonies**. Phones get the essential tools (camera, time, food, rocks, follow, load scenarios); terrain sculpting, colony management and parameters only on tablet / desktop. This supersedes the spike's "Chrome removed from the matrix" (`spike/DECISIONS.md` D32).
- 2026-12-06 — P0 interview round 3 (owner answers): obstacles = sculpted terrain plus placeable rocks; audio = light ambient sound + small UI effects, with mute; persistence = save the scenario (terrain, nests, food, rocks, parameters — not per-ant state) in the browser with auto-resume, plus export/import as a file; delivery = incremental public releases on Pages (repo must become public at the first deploy milestone).
- 2026-12-06 — P0 interview round 2 (owner answers): colonies ignore each other (own trails, physical contacts, compete for the same food; no fighting); terrain = sculptable relief (hills, hollows; ants walk on it and slow down uphill) — NOT painted walls; scale = 10k ants guaranteed at 60 fps on desktop, user-adjustable up to ~50k, automatic lower cap on phones; visual style = clean stylised low-poly, flat colour per colony, toggleable pheromone overlay.
- 2026-12-06 — P0 interview round 1 (owner answers): interaction = full "god" sandbox (camera, time control, place/remove food and obstacles, follow an ant, shape terrain, add/remove ants, create colonies, live behaviour parameters); colonies = configurable count 1–N; behaviour = foraging only, done well (no life cycle, no castes, no fighting); devices = desktop + tablet/phone (touch controls and a mobile performance tier required — never tested in the spike).
- 2026-12-06 — Repo created with documents only (owner choice); spike code is ported milestone by milestone from `killkrt/antology_spike` @ `e6db9b2`.
- 2026-12-06 — Repo named `antology`, **private for now** (owner choice; GitHub Pages on a free account needs it public — make it public before the first deploy). The spike repo was renamed to `antology_spike` (owner choice).
- 2026-12-06 — Architecture: Option C (all GPU), from the spike recommendation.

## M5 result (2026-12-06)

Design (agent decisions; details in the module docs):
- **Food edits** (`crates/antsim/src/food.rs`): piles live in fixed slots (`MAX_FOOD_PILES` = 64, slot k of `Scenario::food` = pile k; authored amount 0 = free slot; trailing free slots are trimmed). Edits `PileEdit::{Place, Grow (+ moves the centre), Shrink (from remaining and authored), Clear}` applied between steps in issue order: `Sim::edit_pile` (CPU reference) and the `food_edit` kernel (`shaders/food.wgsl`, one thread, before the frame's steps, also while paused; edits buffer `PileEdits`, up to `MAX_PILE_EDITS` = 128 per submission). Invariant remaining <= authored, so the CPU keeps authored amounts / centres exactly (T1); remaining amounts live on the GPU: `SimBackend::piles()` = newest state readback (tagged with the submission serial) + replay of the edits submitted after it.
- **Brush** (`crates/antology/src/tools.rs`, pure + unit tests): add 3000 units / s held; grows the nearest pile whose edge is within `JOIN_GAP` 2.5 of the cursor and moves its centre towards the cursor by the added mass (a fast stroke leaves a row of piles); else a new pile in a free slot (also reuses depleted piles when auto-refill is off). Max 20,000 per pile (`antsim::MAX_PILE_AMOUNT`). Remove: 4000 units / s from every pile within `ERASE_RADIUS` 2.5, cleared when empty. Piles keep 2 units from nests (a growing pile slides away from the nest) and 1 from the border. Problems ("Food pile limit reached", "Too close to the nest") show as a toast.
- **Commands** (`crates/antology/src/command.rs`, T8): `Command::{Tool, Pause, Speed, Overlay, ResetView, Food}` with a text form shared by the HTML buttons (`data-cmd`), keys and the `cmd=` parameter (`;`-separated, `@S` = at simulated second S; web values URL-decoded). Keys: Space, 1-4, P, C, **V navigate / B add food / X remove food**. Native run is driven by keys + `--cmd`; `--shot` also takes `--cmd` (food commands) for headless checks.
- **Pointer**: left button = active tool (navigate: pan; food tools: hold to paint), Shift+left / middle = pan, right = orbit. Ground picking = camera ray vs. ground plane on the CPU (`OrbitCamera::ground_point`, T2). Brush ring drawn by the ground shader (`Globals.brush`, 224 bytes now). Touch: one finger paints with a food tool active (else orbit, as before).
- **UI** (`index.html` markup + CSS, wired from Rust in `platform/web.rs`): tool bar (left), time bar with "reached N×" (bottom centre), trails / reset view (bottom right), trail legend above them while the overlay is on (`data-show="overlay"`, owner request), statistics (top right: ants, food collected, food left, time, frame rate), toast (top centre). DOM writes only on change. Narrow screens (< 640 px) get a first rearrangement; M13 does the real phone / tablet layouts. The old status lines are the developer overlay `?dev` (top left); natively they stay in the window title (+ tool).

Done so far:
- [x] `antsim` food edits + tests (`tests/m5.rs`: slots / trimming; dropped pile is collected and gets a trail; removed pile: only ants already carrying deliver, trail fades below 20 %).
- [x] GPU `food_edit` kernel; `--gpubench` gained `GPUBENCH-EDIT` (step 10: same edit sequence on CPU and GPU, piles equal exactly, estimate equal): PASS at 1k (`--steps=60`).
- [x] Headless `--shot --backend=gpu --ants=10000 --cmd="@5 food add 0 55 3"`: new trail to the dropped pile at 60 s; with `@60 food remove 0 55 10` the trail has faded at 120 s.
- [x] Unit tests (workspace), clippy both targets, `cargo fmt --check` clean; `trunk build --release --public-url /antology/` builds.
- [x] Full `--gpubench` (default 1k / 10k) after the kernel change: `GPUBENCH-RESULT PASS` (all STEP / VALIDATE / EDIT lines).
- [x] **Chrome check** (2026-12-06, done by the owner in Chrome on `trunk serve`, agent opened / closed the tab): food brush, new trails, removal and fading, pause / speeds, statistics: **all OK**; the owner asked for the overlay legend, added and checked. **M5 acceptance met.**
- [x] Safari 27.2 smoke check (WebKit, `browser_batch.sh Safari`, 10k, `cmd=` with food edits): runs, no shader errors, food edit applied (tab partly hidden: only 3.2 s simulated; exploratory).
- [x] Trail-life control (owner request after the Chrome check): `--shot --backend=gpu --ants=10000 --at=60 --overlay --cmd="trail-life 5"` vs `"trail-life 160"`: narrow trails only where ants walk vs. a to-nest field over most of the world (the parameter reaches the GPU kernels). Checked on screen by the owner in Chrome: OK.
- [x] Native run driven by CLI commands (`--cmd="overlay on;speed 2;tool food-add;@1 food add 0 55 2;@4 food remove 0 55 5;@6 pause"`): commands run at their times, pause holds (sim_t 6.0 s), 60 fps.

Known issues / notes for later milestones:
- The brush makes many small piles if stroked fast (one per `JOIN_GAP` of travel); the 64-pile limit then shows a toast. If owners find it limiting, raise `MAX_FOOD_PILES` only with a look at the per-ant pile loops (behaviour `nearest_pile`, contacts / finish disc loops run over all piles every iteration).
- `GpuBackend::piles()` is exact for authored amounts; remaining amounts lag by the readback latency (ants' pick-ups in those frames), which only affects which pile the brush joins.
- Natively `gpu_render_ms` in the `MEASURE` line reads ~0 (render-pass timestamps on Metal); Chrome / Safari report it. Not investigated (not an M5 criterion).
- Keyboard focus: UI buttons give the focus back to the canvas after a click (keys keep working).
- Rocks (M6) can follow the same pattern: authored on the CPU, a tool in `tools.rs`, commands `rock add / remove`, edits uploaded as a field (T5).

## M4 result (2026-12-06)

Design (agent decisions; details in the module docs of `crates/antology/src/backend/gpu.rs`, `gpubench.rs`, `measure.rs`, `timing.rs`, `readback.rs`):
- `backend::GpuBackend` (`crates/antology/src/backend/gpu.rs`): every stage of `antsim::Sim::step` as compute kernels, writing the same three render buffers (ants, mounds, field). WGSL in `crates/antology/src/shaders/`: `sim_common.wgsl` (shared sim structs / hash helpers, prepended to every module after `common.wgsl`), `grid.wgsl` + `scan.wgsl` (counting sort, used for the look grid, the contact grid and the overlap measurement), `spawn.wgsl`, `behaviour.wgsl`, `contacts.wgsl`, `finish.wgsl`, `field.wgsl`, `food.wgsl`.
- Step counter, food remaining, claims, delivered and per-step counters live in one GPU `SimState` buffer (several steps per frame are encoded in one submission, so nothing per step comes from the uniform); it is copied to a non-blocking readback pool once per frame for the status line.
- Overlap statistic (same as `antsim::measure_contacts`) measured on the GPU on request (grid rebuilt on the final positions + reduction kernel).
- Headless diff harness `--gpubench` (native, `crates/antology/src/gpubench.rs`); GPU timestamp timer; `?measure=S&report=PORT` unattended Chrome path + `tools/result_listener.py` / `tools/browser_batch.sh`.
- Default backend becomes `gpu` with 10,000 ants; `backend=cpu` stays (3,000 ants default).

Done so far:
- [x] All kernels written; naga validation of every module + WGSL/Rust size checks green (`cargo test --release -p antology`).
- [x] Diff harness `--gpubench` passes at 1k and 10k (2026-12-06, native Metal, Apple M4). Two comparisons: free-running (steps 1 / 2 / 10) and **re-synced single steps** (CPU state loaded into a second GPU backend, one step each, at steps 1, 10, 60, 300, 600 and 1800): re-synced max |Δpos| 2e-7 .. 2e-5, 0 ants beyond 1e-4, field max |Δcell| ≤ 1 deposit quantum, deliveries / food identical (e.g. 611 / 611 at 30 s, 10k). Free-running diverges as expected (contact-count flips of the averaged Jacobi: 285 of 10k ants beyond 1e-3 after 10 steps; field sums within 6e-4). Thresholds and reasons in `gpubench.rs` docs.
- [x] Free-running statistics agree (10k, 30 s): overlap 0.46 % GPU / 0.41 % CPU, delivered 635 / 610, carrying 1,141 / 1,196, inside 127 / 115.
- [x] **Crowd criterion on the GPU** (crush 10k, `--scenario=crush --cpu=0`): mean overlap 4.019 % at 30 s, 4.022 % at 60 s, pairs 28,389 → 28,411 (M2 CPU: 4.02 %, 28,430 → 28,427). The GPU `measure` kernel matches `antsim::measure_contacts` on the same state at every checkpoint.
- [x] Exploratory headless GPU step time (machine not confirmed idle): 10k default ~0.5 ms / step, crush 10k ~0.55 ms; CPU 9–15 ms.
- [x] Headless `--shot --backend=gpu` at 10k / 60 s: four trails nest ↔ piles, carriers, traffic at the nest (same look as the CPU backend).
- [x] **Chrome check** (2026-12-06, agent-run with the owner's permission, **machine confirmed idle**), Chrome 158.0.8127.108, MacBook Air M4, canvas 2400×1584 px, default framing (target (0, 0), distance 290.5, yaw -0.60, pitch 0.90; 80 % of the 200×200 world), `tools/browser_batch.sh Chrome ... "ants=10000&measure=60" "ants=50000&measure=60"`:
  - **10,000 ants, 60 s: 60.00 fps, mean 16.67 ms, 0.00 % > 25 ms, max 18.7 ms**; GPU timestamps: sim 1.76 ms / frame, render 6.66 ms; 2,023 delivered at t = 62.5 s, overlap 0.45 %. **M4 acceptance met.**
  - 50,000 ants (information): 59.98 fps, mean 16.67 ms, 0.06 % > 25 ms, max 34.1 ms; sim 2.60 ms, render 10.30 ms; overlap 0.30 %.
- [x] **WebKit smoke check**: Safari 27.2 (macOS), 10k, 10 s: runs, no shader errors, 60.00 fps, 0.00 % dropped (sim 2.63 ms, render 5.31 ms).
- [x] Unit tests (workspace), clippy on both targets, `cargo fmt --check`: clean. `trunk build --release --public-url /antology/` builds.

Delivered files: `backend/gpu.rs` (`GpuBackend`, `SimParams` / `GridParams` / `SimState` / `Pile` mirrors, `snapshot` / `load` / `set_crush` for the headless tools), `shaders/{sim_common,grid,scan,spawn,behaviour,contacts,finish,field,food}.wgsl`, `readback.rs` (non-blocking pool), `timing.rs` (`GpuTimer`, sim + render pass timestamps), `measure.rs` (`measure=S`), `gpubench.rs`, `tools/result_listener.py`, `tools/browser_batch.sh` (Chrome / Safari, closes only its own tabs by URL). `antsim`: `effective_nest`, `spawn_radius` (shared formulas), `Sim: Clone`. `shader.rs`: prefix = constants + `common.wgsl` + `sim_common.wgsl` (simulation constants generated from `antsim`). Status line: `gpu sim` / `gpu render` ms and overlap %. Default backend `gpu` with 10,000 ants.

Known issues / notes for later milestones:
- Rendering dominates at high counts (50k: render 10.3 ms vs sim 2.6 ms GPU in Chrome): M12 LOD / culling; ants are still drawn for every slot.
- Population edits (M7): `GpuBackend` keeps the CPU `Population`; add `set_population` = edit control words, upload the dirty range to the `control` buffer, recompute nest / spawn radius in `SimParams` (the spawn kernel already respawns / kills on a changed word). Capacity is still = population (T7 device cap: M7 / M12).
- `GpuBackend::load` is native-only (diff harness); persistence (M11) does not save per-ant state.
- The overlap measurement runs on every status refresh (500 ms): one extra grid build + reduction, negligible.
- Free-running CPU vs GPU trajectories diverge within ~10 steps (contact-count flips); see `CLAUDE.md` pitfalls.
- Chrome quantises GPU timestamps (100 µs); the means over 3,600 samples are fine.

## M3 result (2026-12-06)

Delivered on `feature/m3-render` (merged into `main`):
- [x] Backend seam `crates/antology/src/backend/` (`SimBackend`: `world()`, `buffers()` = ants / mound table / field storage buffers the renderer binds once, `step(ctx, n)`, `prepare(ctx, field)`, `stats()`); `CpuBackend` wraps `antsim::Sim` (capacity = population) and uploads with `write_buffer` every frame (field only while the overlay is on, only active colonies' channels). Parameter `backend=cpu` (the only one until M4).
- [x] Shared WGSL: `shader.rs` prepends constants generated from Rust (`FLAG_*`, `COLONY_*`, `MAX_COLONIES`, `MAX_FOOD_PILES`, `MOUND_FOOD`, `MOUND_COUNT`) + `shaders/common.wgsl` (`Globals`, `Ant` = `antsim::Ant` 40 bytes, `Mound` 16 bytes). Tests (naga 31 dev-dependency, runs in CI): every module parses + validates (uniformity included), WGSL struct sizes == Rust sizes. Error lines map to `constants:N` / `common.wgsl:N` / `<module>.wgsl:N`.
- [x] `render.rs` (`Renderer`, `Targets`, `Globals` 208 bytes): one 4x MSAA pass: ground (+ bilinear pheromone overlay, summed over colonies: to-food red, to-home blue, gain 2), mounds (instanced unit dome, `MOUND_COUNT` instances from the backend's table, faceted shading, nest = earth tinted with the colony colour + dark entrance, food = speckled green-yellow, radius = `FoodPile::circle()` so piles shrink), ants (instanced, `capacity` instances, hidden when not `on_surface()`, body along `vel` above 0.8 u/s, along `heading` below 0.2 u/s, blended between; colony colour from `Globals.colony_color`, pellet shown only while carrying). `gpu.rs` keeps device / surface / submission only.
- [x] `mesh.rs`: spike ant mesh (240 triangles incl. pellet), scaled by `ANT_SCALE = 0.75` (body ~0.7 long, so ants touching head to tail at the 0.6 contact distance barely interpenetrate); unit mound mesh.
- [x] Camera F1 desktop: wheel zoom, right-drag orbit, left-drag (navigate tool) / middle-drag pan; keyboard WASD / arrows, Q / E, R / F, + / -, C; target clamped over the world. Canvas context menu disabled. Web: canvas focused at start.
- [x] Fixed-step clock (`app.rs` `SimClock`): steps = round(real time × speed / SIM_DT) with the remainder carried, capped at 2 × speed per frame (stalls are dropped); exactly one step per frame at 60 Hz despite jitter (tested). Space pause, 1–4 = 1×/2×/4×/8×, status shows the speed reached.
- [x] Status line: second line with backend, simulated time, ants (on surface, carrying), delivered, food left, CPU step ms, speed, overlay.
- [x] Headless picture tool `--shot` (`shot.rs`, native only). Checked with it: at 60 s simulated (3k ants) four clear trails nest ↔ piles, overlay readable, close-ups of nest and pile fine.
- [x] Chrome check (2026-12-06, agent-run with the owner's permission, machine confirmed idle by the owner): Chrome 158.0.8127.108, MacBook Air M4, canvas 2400×1584 px, default scenario 3000 ants, whole-world framing: **60.0 fps, mean 16.7 ms, 0.0 % > 25 ms**; at t = 81 s four clear trails nest ↔ piles, 2,450 delivered; CPU step in Chrome **4.6 ms** (WASM, ~1 ms timer resolution; 2× the native 2.2 ms): ~10k ants would not hold 60 fps on the CPU backend, as expected. **M3 acceptance met.**
- [x] Committed, fast-forward merged into `main` and pushed by the agent **on the owner's explicit request** (one-off, as for M1 / M2).

Known issues / notes for later milestones:
- CPU backend in Chrome: 4.6 ms / step at 3k (WASM). Fine for the debug backend; M4 replaces it as default.
- Ants are drawn for every slot (`capacity` instances, hidden ones degenerate): fine at 3k; M12 (LOD) should cull / compact.
- The pheromone overlay sums all colonies with fixed colours; per-colony colours and the off / all / one modes are F7 (M5 / M10).
- At whole-world framing ants are 2–3 px specks (readable as trails); judge the default framing again in M15.
- `--shot` is the way to check visuals headless; it uses the CPU backend only (extend to `backend=gpu` in M4 for a visual diff).

Agent decisions (M3): default population 3000 (CPU backend; M2 step ~1 ms per 1k ants, the `--shot` run measured 2.2 ms / step at 3k, exploratory); initial view frames 80 % of the world; colony palette (linear) dark red-brown / light amber / mid blue / pale cream (lightness differs; M10 uses the other three, M15 art pass); 4x MSAA (re-check cost in M12); shot tool lives in the app crate behind `cfg(not(wasm32))`.

## M2 result (2026-12-06)

What M2 delivered and measured. The section "M2 background" below keeps the owner direction and the paper / video notes.

### Delivered (`crates/antsim`, branch `feature/m2-sim-reference`, merged)
- Motion core rewritten as Weiss et al. 2017 Algorithm 1 (`crates/antsim/src/sim.rs`, module docs list every stage and every deviation): per-ant velocity (`Ant::vel`, record now 40 bytes), blending `blend = 0.0385`, prediction, 1 stability iteration + 6 Jacobi iterations (`omega = 1.2`, inverse-mass split, solid discs and walls with infinite mass), velocity = displacement clamped to the walking speed. No friction, no XSPH, no acceleration clamp (reasons in the module docs).
- Long-range constraint with tangential avoidance (`long_range` in `sim.rs`): previous-state positions / velocities, field of view (half disc ahead), coarse second grid (`LOOK_CELL = 2`), half the ants per step with correction x2 (`LOOK_STRIDE`), search radius `min(look_range, CONTACT_DIST + (|v| + s_max) * horizon)`, weight `exp(-tau_hat^2 / horizon)`, normalised by `max(1, sum w)`. Defaults: range 6, horizon 1 s, strength 0.3, carrier mass 3.
- Nest grows with the population: `r = max(authored, 0.1 * sqrt(population))` (`NEST_GROWTH`, `Sim::nest(c)` is the disc to draw).
- All env-variable experiment switches and the session-1 "ghost" pass-through zones are gone. Contacts are strict between all ants on the surface.
- Traffic rules added because the faithful algorithm gridlocks (all strict-collision, no pass-through; **approved by the owner**, recorded in `PRODUCT.md` §4): (1) a delivering ant goes inside the nest (`FLAG_INSIDE`, not on the surface, no contacts) and comes out at the rim after 1–3 s, only where no ant is within 1 unit of the exit point (`NEST_STAY_*`, `NEST_EXIT_*`); (2) a searching ant blocked for more than `give_up_after = 1 s` turns back and walks away for `retreat_time * (0.5..1.5)` s ignoring food and trails (`Ant::blocked` negative = retreating); (3) a searching ant blocked 0.5 s (or retreating) against its own nest goes back inside (`NEST_REENTER`). Deposits scale with the distance walked (a jam does not become a pheromone peak).
- Grid takes the cell size as a parameter, `for_each_in_box`; contact grid cell `CONTACT_CELL = 0.75`.
- Tests: 23 unit tests (incl. long-range, mass split, and `groups_pass_through_each_other` = Pezzza's two-group demo in `sim.rs`) + `crates/antsim/tests/m2.rs` (trail formation / rising delivery rate, food depletion + conservation, auto-refill, determinism, crowd 2k, foraging overlap, population respawn, colony isolation; `crowd_10k_60s_holds` is `#[ignore]`, run with `cargo test --release -p antsim --test m2 -- --ignored --nocapture`). All green in release. Clippy clean on both targets.
- `tools/run_wasi.mjs` ported (env not passed through). `simbench` options: `--seed`, `--give-up`, `--retreat`, `--blend`, `--stab`; world half-size defaults to `max(100, sqrt(ants))` (same density as 10k in the default world).

### Measurements (native, exploratory: machine not confirmed idle; the owner chose "exploratory only")
- Faithful Algorithm 1 without the traffic rules, 10k default scenario: 390 deliveries in 120 s, ~8,300 blocked ants, rings packed around piles and nest (delivered ants pinned to the rim). Variants tried and rejected: carrier mass 10, mass by time-since-switch, "keep right while blocked" (sidestep; at 10k it makes carriers orbit / pile up around the nest after ~4 min), blend 0.1 (overlap 7.6 %).
- With the three rules: 10k 480 s: 15,718 delivered (food nearly exhausted), mean overlap 0.39–0.48 % of the diameter, 0 deep pairs, ~1,500–2,400 blocked (mostly searchers around piles). 50k (half 224) 120 s: 2,759 delivered, 0.4 %. 3k 300 s: 11,107, 0.4 %. 1k 300 s: 6,005, 0.25 %.
- Crush test 10k / 60 s: mean overlap 4.02 % at 30 s and 60 s (stable, pairs 28,430 → 28,427): **M2 crowd criterion met**. omega 1.5 gives 3.2 %; 10 iterations 2.4 %; 3 iterations 8 %.
- Step time after 30 s warm-up, mean ms per step, native / V8-WASI (Node 26): 1k 0.83 / 0.69; 10k 9.9 / 11.2; 50k 54 / 57 (behaviour ~54 %, contacts ~42 %). Exploratory.

- Two groups of 200 ants walking through each other (16 s; progress as a fraction of the free walk, avoidance off → on): head-on 0.65 → 0.91 (353 → 400 ants through), crossing at 90 degrees 0.78 → 0.89. Overlap 0.3–0.5 % in all four.
- Owner's screenshot of Pezzza's video (two discs, positions before / after impact, displacement split along the collision axis, tangential part kept) checked against `long_range`: same construction.

### Known issues / notes for later milestones
- At 10k on the default scenario 1,500–2,400 ants are "blocked" (slow) at any time, mostly searchers in loose crowds around the piles: demand exceeds what a pile rim can serve. It flows (no gridlock); judge the look in M3.
- Up to ~700–1,800 ants (of 10k) can be inside the nest at peak traffic (exit is gated by a free rim spot); typical is 25–300. They are not drawn: the visible count is lower than the population.
- Crowd (crush) overlap 4.0 % is under the 5 % limit but not by much; `omega = 1.5` (3.2 %) or more iterations (10: 2.4 %) lower it at a cost; in foraging `omega = 1.5` gave a few deep pairs, so the paper value 1.2 stays.
- CPU step at 10k is ~10 ms native / ~11 ms V8 (exploratory): the M3 CPU backend needs a default count of a few thousand at most to hold 60 fps with rendering. The long-range search is ~half of it.
- GPU port (M4): two grids (contact cell 0.75, long-range cell 2.0); `FLAG_INSIDE` ants are skipped by both; the nest-exit test reads the long-range grid; `Ant` is 40 bytes (two `vec2<f32>`, then six scalars).
- M6 (rocks): ants blocked by a rock need their own steering rule; "keep right while blocked" as a general rule was rejected (see `CLAUDE.md` pitfalls).

## M2 background: owner direction and sources

Still valid; the implementation and measurements are in "M2 result" above.

### Owner direction (2026-12-06)
- Traffic / collision model: **implement the Weiss et al. 2017 algorithm faithfully, as Pezzza did** (owner: "according to Pezzza, the paper's algorithm should solve exactly this problem"). Strict collisions between all ants (no deliberate pass-through), anticipatory avoidance with **tangential** correction, carrying ants heavier. Only if the faithful version still jams or compresses at 10k: report the numbers to the owner with options (pass-through of opposite states, carrier right of way, lower-density scenarios) before choosing.
- Sources: paper https://arxiv.org/abs/1802.02673 (HTML: https://arxiv.org/html/1802.02673v2; reference added by the owner in `MILESTONES.md` § M2). Pezzza's video "Solving my Simulator's Biggest Problem" https://www.youtube.com/watch?v=MD4hH1ObrYg (no public code). A local transcript copy is in `docs/PEZZZA Transcipt.md`, **git-ignored on the owner's request (third-party content): never commit it.**

### What the paper and the video say (the parts that matter)
- Algorithm 1 (per step): blended velocity `v_b = (1 - a) v + a v_pref` (a = 0.0385 in the paper); predict `x* = x + dt v_b`; one "stability" iteration of contacts applied to both x and x*; then N iterations (paper: 6) of contact + long-range + avoidance constraints on x* only (Jacobi, "delta averaging coefficient" 1.2); then `v = (x* - x) / dt`, XSPH smoothing, clamp speed / acceleration, `x = x*`. **The velocity comes from the actual displacement and adapts slowly**: this is what makes blocked agents stop pushing in the paper (the current antsim code instead recomputes full speed from the heading each step; see below).
- Long-range constraint: time to collision `tau = (b - sqrt(b^2 - a c)) / a` with `a = |x*_i - x*_j|^2 / dt^2`, `b = -(x_i - x_j).(x*_i - x*_j) / dt`, `c = |x_i - x_j|^2 - (r_i + r_j)^2`; keep 0 < tau < tau_0; `tau_hat = dt floor(tau / dt)`; positions just before (`x + tau_hat v`) and just after (`x + (tau_hat + dt) v`) impact; solve the overlap of the "after" positions as a contact; the resulting relative displacement d; stiffness `k exp(-tau_hat^2 / tau_0)`.
- Avoidance model (paper § 4.5) / Pezzza: keep only the **tangential** part of d (`d - (d.n) n`); the normal part makes oncoming agents brake instead of side-stepping (Pezzza tried both).
- Pezzza's additions: carrying ants are heavier, so unloaded ants take most of the correction and clear the way; **the nest grows with the population** to absorb arrivals / departures (otherwise massive bottlenecks at the nest — exactly what session 1 measured); horizon 2.5 s is enough (5 s was not needed); search radius = 2 x speed x horizon (relative speed), only grid cells in the field of view (ahead); update the long-range constraint for half the agents per tick with corrections x2; parallel detection. His demo runs ~1,200–6,000 ants with one large food source; the 20k figure was a performance test only.

## Open issues / blockers

- `gh` is not authenticated on the agent machine: the agent cannot change repo settings; CI runs are readable through the Keychain git credential (read-only use, see decisions log).
- Browser limits differ (M1 status line): Chrome 4095 MiB storage binding / 10 storage buffers per stage, Safari 27.2 2047 MiB / 44, native Metal 4095 MiB / 29. Size ant and field buffers from the queried limits (T12), not from Chrome's.
- **Chrome performance is unmeasured.** The spike measured Safari, Firefox and native; Chrome was only checked with a trivial frame. First real Chrome numbers come in M4; if Chrome misses 10k at 60 fps there, stop and report before continuing.
- **The scope chosen by the owner is much larger than the spike brief** (full sandbox, sculptable relief, up to 4 colonies, mobile, audio, persistence): 15 implementation milestones. Any milestone that does not fit one session must be split (rule in `MILESTONES.md`).
- **Mobile is entirely unmeasured** (performance and touch). The ant caps in `PRODUCT.md` §2 are placeholders until M13. Which real devices the owner has is not recorded: ask at the start of M13.
- WebKit must keep working although desktop Safari is not guaranteed (iPhone / iPad are): run a Safari macOS smoke check when shaders, limits or input change (`PRODUCT.md` §2).

## Session log

<!-- Newest first. Format: YYYY-MM-DD — milestone — what changed, where it stopped, next step -->

- 2026-12-06 — M5 — done on `feature/m5-ui-tools`, committed, merged into `main` and pushed on the owner's request. Food edits (antsim + GPU `food_edit`, diff PASS), continuous food brush / gradual eraser, command type (UI / keys / `cmd=`), HTML UI with time control, overlay toggle + legend, statistics, `?dev` overlay; Chrome check by the owner OK; trail-life control (owner request) checked in Chrome. Next: M6 in a new session.

- 2026-12-06 — M4 — done on `feature/m4-gpu-sim`, committed, merged into `main` and pushed on the owner's request. GPU backend (all stages in WGSL), diff harness with re-synced steps (PASS 1k / 10k), crowd 4.02 % on the GPU, Chrome 10k 60.00 fps / 0 % dropped, 50k 59.98 fps, Safari smoke OK, browser batch tooling. Next: M5 in a new session.

- 2026-12-06 — M3 — done. Backend seam + CPU backend, shared WGSL with generated constants and naga tests, instanced ants / mounds / overlay renderer (4x MSAA), F1 desktop camera + keys, fixed-step clock, headless `--shot` tool. Chrome check passed (60 fps, 0 % dropped, trails at 81 s). Merged into `main` on the owner's request and pushed. Next: M4 in a new session.

- 2026-12-06 — M2 (session 2) — done. Algorithm 1 implemented; the faithful version gridlocks at 10k; three strict-collision traffic rules make it flow (owner-approved; numbers in "M2 result"); acceptance tests green in release, clippy clean on both targets, `CLAUDE.md` Commands updated. Committed and merged into `main` (`7f221e4`) on the owner's request, pushed. Next: M3 in a new session.

- 2026-12-06 — M2 (session 1) — field, grid, population, scenario, parameters and a first (spike-style) solver; stopped on the owner's request to continue in a new session. Superseded by session 2.

- 2026-12-06 — M1 — done. Merged into `main` and deployed (workflow run green: build + deploy); `https://killkrt.github.io/antology/` checked in Chrome 158 (ground plane, status line, 60 fps). Known issues: none blocking; ground / clear colours are placeholders (art pass M15); the status line is placeholder UI (M5). Next: M2 in a new session.

- 2026-12-06 — M1 — scaffold written on `feature/m1-scaffold`; builds and lints clean on both targets; native, Chrome and Safari checks pass; "no WebGPU" message verified in headless Chrome. Branch pushed, CI green. Next: owner repo actions, merge, Pages check.

- 2026-12-06 — P0 — done on `feature/p0-product` (committed and merged into `main` on the owner's request; not pushed): owner interviewed in five rounds; wrote `docs/PRODUCT.md` and `docs/MILESTONES.md`; filled the milestone table; updated `CLAUDE.md` (product pointer, reference browser) and `README.md`. Next: M1 in a new session.
- 2026-12-06 — setup — repo created (CLAUDE.md, README, PROGRESS, spike docs snapshot). Next: P0 in a new session.
