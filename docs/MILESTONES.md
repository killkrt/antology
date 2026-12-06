# Milestone plan (v1)

Written for Claude agents (Opus / Fable). Scope and acceptance criteria of every milestone. Status, branches and the session log are in [`PROGRESS.md`](PROGRESS.md); the product is defined in [`PRODUCT.md`](PRODUCT.md) (feature ids F1–F14, technical consequences T1–T13).

Rules that apply to every milestone:
- One milestone = one dedicated session = one branch `feature/<name>` (`CLAUDE.md`). Read `PROGRESS.md`, `PRODUCT.md` and this milestone's section first; read spike documents only where the section points to them.
- Simulation rules: Rust reference model first, WGSL second, headless CPU-vs-GPU diff after every kernel change.
- Every milestone ends with: `cargo clippy --all-targets` and `cargo clippy --target wasm32-unknown-unknown` warning-free, unit tests green, `PROGRESS.md` updated, and the `CLAUDE.md` "Commands" section updated if commands changed.
- "Chrome check" = an on-screen run in Chrome desktop on the reference machine. Ask the owner before any on-screen run and before any timing run (`CLAUDE.md`).
- "Release" = the owner merges the branch into `main` (deploys to Pages). The agent does not merge or push unless asked.
- If a milestone turns out too large for one session, split it: finish a coherent part, record the remainder as a new row (e.g. `M8b`) in `PROGRESS.md`, and stop.
- Order was set by the owner's priorities: base online first, then sandbox tools, relief, more colonies, saving, mobile, audio.

## Overview

| # | Milestone | Branch | Delivers (user-visible) |
|---|---|---|---|
| M1 | Scaffold and deploy | `feature/m1-scaffold` | Empty WebGPU scene live on Pages |
| M2 | Simulation reference model (CPU) | `feature/m2-sim-reference` | Nothing visible (library, tests, headless benchmark) |
| M3 | Rendering and first colony | `feature/m3-render` | One colony foraging on flat ground (CPU-driven) |
| M4 | GPU simulation | `feature/m4-gpu-sim` | Same scene at 10k ants, 60 fps |
| M5 | UI shell and basic tools | `feature/m5-ui-tools` | Tool bar, time control, food tool, overlay, statistics |
| M6 | Rocks | `feature/m6-rocks` | Placeable rocks that ants avoid |
| M7 | Follow, population, parameters | `feature/m7-follow-params` | Follow an ant, population slider, behaviour sliders |
| M8 | Terrain relief: rendering and sculpting | `feature/m8-terrain` | Sculptable 3D terrain (no effect on ants yet) |
| M9 | Terrain relief: simulation | `feature/m9-terrain-sim` | Slopes slow ants, steep slopes block them |
| M10 | Multiple colonies | `feature/m10-colonies` | Up to 4 competing colonies |
| M11 | Persistence and scenarios | `feature/m11-persistence` | Auto-save, files, presets, new scenario |
| M12 | Performance and level of detail | `feature/m12-performance` | Up to ~50k ants, sustained 60 fps at 10k |
| M13 | Mobile | `feature/m13-mobile` | Touch controls, phone / tablet layouts |
| M14 | Audio | `feature/m14-audio` | Ambient sound and UI sounds |
| M15 | Polish and v1 release | `feature/m15-polish` | Art pass, help, final checks, v1.0 |

## M1 — Scaffold and deploy

Scope:
- Cargo workspace (Rust stable, edition 2024, resolver 3): app crate (wgpu + winit, native and `wasm32-unknown-unknown`), simulation crate placeholder (dependency-free), one platform module holding every native / web difference.
- Trunk setup and `index.html` with the early `navigator.gpu` check and the "no WebGPU" message (PRODUCT §2).
- Pages workflow: build on every push / PR, deploy from `main` only, public URL from the repository name.
- A cleared frame with a ground plane and a status line (adapter, limits, fps) — enough to prove the pipeline.
- Port from the spike (`killkrt/antology_spike` @ `e6db9b2`, see `spike/CARRY_OVER.md` "Reuse as is" and "Exact versions"): workflow, `Trunk.toml`, `index.html`, workspace profile settings. Re-check crate versions against current releases.

Owner actions (ask at the start): make the repo public; set Pages source to "GitHub Actions"; allow `main` in the `github-pages` environment.

Acceptance:
- The Pages URL shows the frame in Chrome desktop (owner or agent check); a browser without WebGPU shows the message.
- Native run works (`cargo run --release -p <app-crate>`).
- Feature branches build in CI without deploying.
- `CLAUDE.md` "Commands" lists the real commands.

## M2 — Simulation reference model (CPU)

Scope (dependency-free crate, no wgpu / winit):
- World (bounded square), ants, one nest, food piles (finite, depleting, optional auto-refill), two pheromone channels per colony with evaporation and diffusion, three-point sensing, searching / carrying states (PRODUCT §3–§4).
- Parallel-update design: read previous state, write new state; double-buffered deposits.
- Uniform grid by exact counting sort; non-overlap contact solver. **Solve the crowd-compression risk here**: blocked ants stop pushing (and / or a stronger solver) — see `spike/LESSONS.md` L14 and `spike/RESULTS.md` Q3 findings.
  - Reference reading for the solver: Weiss, Litteneker, Jiang, Terzopoulos, *Position-Based Multi-Agent Dynamics for Real-Time Crowd Simulation*, MIG 2017 — https://arxiv.org/abs/1802.02673. Same PBD family as the spike; relevant ideas: short- and long-range collision constraints, friction contact borrowed from granular materials (counters crowd compression), and an anticipatory constraint for future collisions. Claims interactive rates for hundreds of thousands of agents.
- Data layout ready for later milestones (T6, T7): colony id per ant, `colony × 2` pheromone channels, a population mechanism that allows per-colony changes, world size independent of ant count.
- Behaviour parameters as one struct (the F11 list) with tuned defaults.
- Headless benchmark binary (step time per stage, overlap statistics) for native and V8 / WASI.

Acceptance:
- Unit tests cover: trail formation (food delivered to the nest rises over time on a fixed seed), food depletion, pheromone conservation / decay, grid correctness, determinism for a fixed seed.
- Crowd test: 10,000 ants around the nest for 60 simulated seconds — mean overlap ≤ 5 % of the ant diameter and no growth of overlapping pairs over time (record the numbers).
- Headless step time recorded for 1k / 10k / 50k (exploratory unless the owner confirms an idle machine).

## M3 — Rendering and first colony

Scope:
- Instanced low-poly ant with procedural legs (port `ants.wgsl`, `common.wgsl`, mesh idea from the spike), colony colour, carried pellet.
- Flat ground, nest and food pile visuals, optional pheromone overlay (keyboard toggle for now).
- Orbit / pan / zoom camera with mouse and keyboard (F1 desktop part).
- From M2 (`antsim`): draw only ants with `Ant::on_surface()` (ants inside the nest are hidden); draw the nest with `Sim::nest(colony)` (radius grows with the population); `Ant::heading` is the wanted direction, `Ant::vel` the actual motion (orient the body along `vel` when it moves, `heading` when it stands).
- A simulation backend seam; the M2 model drives the scene on the CPU (debug backend, kept afterwards as `backend=cpu`). Default ant count low enough for the CPU backend to hold 60 fps.
- Shared WGSL structs with `#[repr(C)]` mirrors and size asserts.

Acceptance:
- Chrome check: a colony visibly forms trails between nest and food on the default scenario; ants do not overlap; 60 fps at the default count.
- First public release that shows ants (owner merges).

## M4 — GPU simulation

Scope:
- Port the M2 model to WGSL compute: counting-sort grid, contacts, behaviour, pheromones with fixed-point atomic deposits (start from the spike kernels listed in `spike/CARRY_OVER.md`).
- Rendering reads the simulation buffers directly; no per-frame readback.
- Headless diff harness (`--gpubench` equivalent): positions after steps 1 / 2 / 10 and pheromone field sums, CPU vs GPU.
- Asynchronous readback pool for statistics; GPU timestamp timing.
- Unattended benchmark path for Chrome (`?report=PORT`, listener, batch script; T11).

Acceptance:
- Diff harness passes at 1k and 10k ants.
- Chrome check (machine idle, owner-approved): 10,000 ants hold 60 fps for 60 s on the default scenario; record 50,000 as information. Record browser version, canvas size, camera framing.
- Crowd at the nest does not compress on the GPU either (same statistic as M2).
- WebKit smoke check in Safari macOS (runs, no shader errors).

## M5 — UI shell and basic tools

Scope:
- HTML / CSS overlay and the platform-neutral command type (T8). Layout built to be responsive later (M13) — no desktop-only assumptions in the structure.
- Tool bar with: navigate, food (drop / remove) (F3). Ground picking on the CPU (T2). CPU-authored scenario state uploaded to the GPU on edit (T1).
- Time control: pause, 1×, 2×, 4×, 8×, with the speed actually reached (F2).
- Pheromone overlay toggle (F7, single colony for now) and statistics panel: ant count, food collected, frame rate (F8, via asynchronous readback).
- Replace the status line with the real UI (keep a developer overlay behind a URL parameter).

Acceptance:
- Chrome check: dropping food creates new trails; removing food makes trails fade; pause / speeds work; statistics update.
- Native build still runs, driven by keyboard / CLI commands.

## M6 — Rocks

Scope:
- Rocks as obstacles (F4): reference model rule (ants cannot enter, steer around; pheromones do not live under rocks), WGSL port, diff (T5).
- CPU rasterisation of rocks into the obstacle field, upload on edit.
- Rock rendering (3 sizes, low-poly) and the place / remove tool.
- Food and nests cannot be placed inside rocks; a rock dropped on ants pushes them out.

Acceptance:
- Unit tests: no ant inside a rock after N steps; a trail blocked by a rock re-routes (food delivery recovers).
- Diff harness passes with rocks. Chrome check: 10k ants, 60 fps, with ~50 rocks.

## M7 — Follow, population, parameters

Scope:
- Follow an ant (F5): asynchronous pick, follow camera without stutter (decide T4 and record it), info card.
- Population slider (single colony for now) using the T7 mechanism: ants appear at / disappear from the nest.
- Behaviour parameter panel with live sliders and reset (F11), wired to the simulation uniforms.
- Ant-count limits per device class (desktop cap ~50k).

Acceptance:
- Chrome check: following is smooth at 1× and 8×; changing population between 100 and the cap works without restart or visual glitches; every slider visibly changes the behaviour.
- Diff harness still passes with non-default parameters.

## M8 — Terrain relief: rendering and sculpting

Scope:
- Height field owned by the CPU (T1), terrain mesh rendering with stylised height / slope shading (PRODUCT §6), pheromone overlay draped on the relief.
- Ants, rocks, food and nests are drawn on the surface; ants are tilted to the slope.
- Sculpt tool (F9): raise, lower, smooth, flatten; brush size and strength; brush cursor on the terrain.
- Camera and picking against the height field (T2); the camera never goes below the terrain.
- No simulation effect yet (ants ignore slopes).

Acceptance:
- Chrome check: sculpting is responsive (no frame drops while brushing at 10k ants); everything sits on the surface; no visible cracks or z-fighting.

## M9 — Terrain relief: simulation

Scope:
- Reference model rules: uphill slows ants; slopes above the threshold are impassable and act as walls; decide and record whether relief affects trails (PRODUCT §12).
- CPU-derived slope / blocked fields uploaded on edit (T5), merged with the rock obstacle field where sensible; WGSL port; diff.
- Nests and food on steep ground: define and implement the rule (e.g. flatten under the nest).

Acceptance:
- Unit tests: an ant never crosses an impassable slope; speed on a ramp matches the rule; a ridge across a trail re-routes it.
- Diff harness passes with relief. Chrome check: 10k ants, 60 fps on a sculpted scenario; a hand-made trench maze is navigable only through its openings.

## M10 — Multiple colonies

Scope:
- Up to 4 colonies (PRODUCT §3): per-colony pheromone channels (already in the layout, T6), colours, nests, populations, statistics.
- Colony tool (F10): add (place nest), move, remove, per-colony population. Removing a colony removes its ants and trails.
- Overlay modes: off / all / one colony (F7). Colour palette readable for colour-blind users.
- Colonies ignore each other's trails; physical contacts and food competition only.

Acceptance:
- Unit test: an ant's steering is unaffected by another colony's pheromones.
- Diff harness passes with 4 colonies. Chrome check: 4 colonies, 10k ants in total, 60 fps; trails of each colony are distinguishable.

## M11 — Persistence and scenarios

Scope:
- Versioned scenario serialisation (PRODUCT §7), shared by auto-save and files (T9).
- Auto-save in IndexedDB (debounced) and auto-resume; "restore last saved"; UI preferences in `localStorage`.
- Export / import `.antology` files (F12); clear error for unknown versions or corrupt files.
- New-scenario flow with world size (small / medium / large) and the built-in presets (default, maze-like relief, multi-colony competition) (F6).

Acceptance:
- Round-trip unit test: serialise → deserialise → identical scenario; older-version fixture still loads.
- Chrome check: edit, close the tab, reopen — the scenario is back; export, reset, import — identical scenario.

## M12 — Performance and level of detail

Scope:
- Cheaper ant rendering at distance / high counts (LOD mesh or impostors, culling), so that rendering no longer dominates at 50k (`spike/RESULTS.md` recommendation, risk 2).
- Adaptive render scale (resolution) as the automatic quality control; ant count is never reduced automatically.
- Performance regression script: fixed scenarios and counts, one command (T11).
- 10-minute sustained run at 10k (thermal), with owner approval.

Acceptance (Chrome, machine idle, owner-approved):
- 10k ants: 60 fps for 10 minutes on the default and the multi-colony preset; frame time at the end not worse than at the start by more than 10 %.
- 50k ants: record frame rate and GPU pass times; target 60 fps on the default scenario — if missed, record the bottleneck and the measured maximum count that holds 60 fps.

## M13 — Mobile

Scope:
- Touch controls (F1 touch part, one-finger tools), responsive layouts for phone / tablet / desktop, phone essential tool set vs full set (PRODUCT §5).
- Device classes, ant defaults and caps per class, adapter-limit checks (T12), canvas resolution policy for high-density screens.
- WebKit pass in Safari macOS first, then real-device checks by the owner (ask which devices at the start; record models and OS / browser versions).

Acceptance:
- Owner confirms on a real iPhone or iPad and on a real Android device: the site loads, camera gestures and the essential tools work, the default population is smooth.
- Measured (via the report beacon if possible) default and cap per class replace the placeholders in PRODUCT §2.
- Desktop layout unchanged in Chrome.

## M14 — Audio

Scope:
- Web Audio ambience and UI sounds, synthesised where possible (T10); mute button with remembered state; audio starts after the first gesture; no audio in the native build.

Acceptance:
- Chrome check and owner check on one mobile device: sound starts after the first interaction, mute works and is remembered, no clicks or runaway volume, no measurable frame-rate impact.

## M15 — Polish and v1 release

Scope:
- Art pass: ant proportions, nest / food / rock models, terrain colours, lighting; optional shadows if the frame budget allows.
- First-run hints and help (F14); "no WebGPU" page wording; page title, icon, social preview; README for the public repo.
- Full pass over PRODUCT §11 "Definition of done"; fix what fails.

Acceptance:
- Every item of PRODUCT §11 is checked and recorded in `PROGRESS.md`; the owner confirms the release; tag `v1.0`.
