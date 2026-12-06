# CLAUDE.md

Working rules for the Antology project (browser ant-colony sandbox). All development is done by Claude (Opus / Fable). These rules are binding for every session.

## Project

Browser ant-colony observation sandbox: Rust → WebAssembly, rendering and compute through WebGPU (wgpu), static site on GitHub Pages. Simulation is 2D on the ground plane, rendering is 3D with instanced low-poly ants. No WebAssembly threads (Pages cannot send COOP/COEP); parallelism comes from compute shaders.

The architecture was decided by a feasibility spike (repo `killkrt/antology_spike`, results copied to [`docs/spike/`](docs/spike/README.md)): **Option C — all simulation (behaviour, contacts, pheromones) in WGSL compute shaders; the CPU handles input, camera and UI only.** Do not reopen this without new measurements.

The product itself (what the user sees and does, v1 scope, targets) is defined in [`docs/PRODUCT.md`](docs/PRODUCT.md); the milestone plan with acceptance criteria is in [`docs/MILESTONES.md`](docs/MILESTONES.md). Supported platforms (owner decision): **Chrome is the only guaranteed desktop browser and the reference for all measurements**; iPhone / iPad (Safari) and Android (Chrome) are guaranteed on mobile; desktop Safari and Firefox are best effort. Spike measurements were taken in Safari / Firefox / native, not Chrome.

## Audience of documentation

- All documentation (docs, specs, plans, progress files, code comments, commit messages) is written **in English**.
- Docs are written **for Claude agents (Opus / Fable)**, not for humans: be precise, explicit, and self-contained. State decisions, constraints, file paths, acceptance criteria, and open points so that a fresh session with no prior context can continue the work.

## Communicating with the user

- Always communicate with the user **in Italian**.
- **Do not summarize completed work.** Only report important points (blockers, deviations from the plan, risks, decisions that need validation).
- If there are questions, **ask them** — do not leave them open at the end of a message unless the user explicitly asks for that.

## Asking questions

- Every question must be asked **interactively** (use the `AskUserQuestion` tool).
- Always provide a **suggested answer**: put it first and mark it "(Recommended)".
- For **every option**, state its **pros and cons** in the option description.
- **Avoid overly technical questions.** Decide technical details yourself using sensible defaults; ask the user only about product, scope, priorities, and trade-offs they can meaningfully judge. When a technical choice has user-visible consequences, frame the question in terms of those consequences.

## Git workflow

- **Every feature has its own branch** (e.g. `feature/<short-name>`). Never develop directly on the default branch.
- Commit or push only when the user asks.
- The repo is **private for now and meant to become public** (GitHub Pages on a free account needs a public repo): treat it as public — never commit credentials, local paths, machine or account details. The git author email is the only allowed personal detail.

## Milestones and session continuity

- **Each milestone is executed in a single, dedicated session** to keep context small.
- Progress is tracked in [`docs/PROGRESS.md`](docs/PROGRESS.md) so work can resume in a new session.
- **At the start of every session:** read `docs/PROGRESS.md` (and the docs it references) before doing anything else, and identify the current milestone and next step.
- **During the session:** update `docs/PROGRESS.md` as tasks are completed, decisions are made, or blockers appear — do not wait until the end.
- **At the end of a milestone:** mark it done, record the branch name, key decisions, known issues, and the concrete next step for the following session.
- Do not start the next milestone in the same session; stop and let the user open a new session.

## Measurements and on-screen runs

- Ask the user before launching any on-screen app run, browser tab or screenshot; batch on-screen runs and ask once.
- Before any timing / benchmark run, ask whether the machine is idle (the user often runs other agents); numbers taken without that confirmation are exploratory only.
- Keep benchmark runs short unless the user agrees otherwise (the user does not want the machine blocked for long).
- Browser tabs opened for measurements keep simulating: close Chrome and Safari tabs by script, ask the user to close Firefox ones.

## Commands

Workspace: `crates/antology` (app: wgpu + winit, native and wasm32; platform split in `crates/antology/src/platform/`), `crates/antsim` (dependency-free CPU reference model).

- Native run (Metal, fast iteration): `cargo run --release -p antology` (flags: `--ontop` keeps the window above others for scripted runs, `--vsync=0` uncapped present, `--backend=gpu|cpu` (default `gpu`), `--ants=N` population of the default scenario (default 10000 on `gpu`, 3000 on `cpu`), `--measure=S` fixed-length measurement after a 3 s warm-up printing one `MEASURE` line, `--quit` exit after it, `--cmd="LIST"` commands (`crates/antology/src/command.rs`: `;`-separated, `@S` = at simulated second S, e.g. `speed 4;@30 food add 50 -40 2;@90 food remove 50 -40 3`); the same parameters work on the web as `?ants=N&backend=cpu&measure=60&cmd=...` (URL-encoded), plus `?dev` = developer overlay (frame / sim / adapter / limits)). Web UI (M5): HTML overlay in `index.html` wired from Rust (`platform/web.rs`, buttons carry `data-cmd` = a command). Keys (both targets): WASD / arrows pan, Q / E rotate, R / F tilt, + / - zoom, C reset view, P pheromone overlay, Space pause, 1–4 speed 1×/2×/4×/8×, V navigate tool, B add-food tool, X remove-food tool, [ / ] shorter / longer trail life; mouse: wheel zoom, right-drag orbit, middle-drag or Shift+left-drag pan, left = active tool (navigate: pan; food tools: hold to add / remove).
- Headless picture of the rendered scene (real renderer, offscreen, no window; write to a scratch directory, never into the repo): `cargo run --release -p antology -- --shot=<file.ppm> [--backend=gpu --at=60 --ants=3000 --px=1600x1000 --overlay --view=x,z,distance[,yaw,pitch]] [--cmd="@5 food add 0 55 3;@60 food remove 0 55 10"]` (`--cmd`: only `food` and `trail-life` commands act), convert with `sips`. Use it to check visuals before asking for an on-screen run.
- Lint both targets: `cargo clippy --all-targets` and `cargo clippy --target wasm32-unknown-unknown` (keep both warning-free)
- Format: `cargo fmt` (`rustfmt.toml`: max width 120)
- Unit tests (whole workspace, also run in CI): `cargo test --release` (includes naga validation of every composed WGSL module and the WGSL-vs-Rust struct size checks in `crates/antology/src/shader.rs`); simulation crate only: `cargo test --release -p antsim` (simulation tests are ignored in debug builds: always pass `--release`). Heavy M2 crowd test (10k ants, 60 s, about a minute): `cargo test --release -p antsim --test m2 -- --ignored --nocapture`
- Headless simulation benchmark (step time per stage, overlap, deliveries; options in the file header): `cargo run --release -p antsim --bin simbench -- --ants=1000,10000,50000 --scenario=default --seconds=5 --warmup=30` (`--scenario=crush` = crowd stress, `--every=S` traces, `--where=1` shows where blocked ants are). Same under V8: `cargo build --release -p antsim --bin simbench --target wasm32-wasip1 && node tools/run_wasi.mjs target/wasm32-wasip1/release/simbench.wasm --ants=...`
- Headless picture of the simulation (PPM; convert with `sips -s format png in.ppm --out out.png`, write to a scratch directory, never into the repo): `cargo run --release -p antsim --example snapshot -- --ants=10000 --at=60 --out=<prefix> [--view=cx,cy,half --px=900 --deep]`
- Web dev server: `trunk serve --release --port 8080` (localhost is a secure context, WebGPU works)
- Web release build: `trunk build --release --public-url /antology/`
- CI / deploy: `.github/workflows/pages.yml` runs unit tests + Trunk release build on every push and PR; only `main` (push or manual dispatch) uploads and deploys to Pages. The public URL comes from `${{ github.event.repository.name }}`.
- Headless CPU-vs-GPU diff (run after every GPU kernel or `antsim` rule change; must end with `GPUBENCH-RESULT PASS`): `cargo run --release -p antology -- --gpubench [--ants=1000,10000] [--steps=600] [--checkpoints=60,300,600]` (~2 min with the defaults). Free-running steps 1 / 2 / 10 plus re-synced single steps (CPU state loaded into the GPU, one step each) plus the food-edit check `GPUBENCH-EDIT` (same edits on both, piles equal exactly). Crowd statistic on the GPU only: `--ants=10000 --scenario=crush --steps=3600 --checkpoints=1800,3600 --cpu=0`. `--detail` prints the worst ants.
- Unattended browser measurements (T11; ask first, machine idle): `trunk serve --release --port 8080`, `python3 tools/result_listener.py 8081 <scratch>/out.txt`, then `tools/browser_batch.sh Chrome <scratch>/out.txt "ants=10000&measure=60" ...` (each query opens a tab with `report=8081`, waits for its `MEASURE` line, closes only the tabs it opened). Safari works too; Firefox tabs must be closed by hand.

## Conventions

- Toolchain: Rust stable, edition 2024, resolver 3. wgpu with `default-features = false` and only `std, metal, wgsl, webgpu` (no silent WebGL fallback).
- All platform differences (clock, async spawn, canvas/window, parameters, status output) live in one platform module; everything else is shared.
- Keep a Rust CPU reference model of every simulation rule in a dependency-free crate (no wgpu / winit): unit tests, headless benchmarks, and the reference for the GPU diff. Write behaviour in Rust first, port to WGSL second.
- Design the simulation for parallel updates (read previous state, write new state; double-buffered pheromone deposits). Sequential in-place updates cannot be reproduced on the GPU.
- Nothing on the CPU may need this frame's GPU results: GPU → CPU readback in browsers takes 12–18 ms. Never block on readback in the frame loop; use `map_async` with a buffer pool.
- WGSL shared structs live in shared WGSL files prepended at build time (or a composer such as `naga_oil`); keep the Rust `#[repr(C)]` mirrors in sync and assert their sizes.
- One fixed simulation step per frame (dt = 1/60 s) keeps PBD behaviour reproducible across frame rates; time acceleration = several steps per frame.

## Known pitfalls (from the spike, details in `docs/spike/LESSONS.md`)

- GitHub Pages project sites live under `/<repo-name>/`: build with `--public-url` or assets 404. New repo: set Pages source to "GitHub Actions" and allow `main` in the `github-pages` environment.
- Headless Firefox (macOS) has no WebGPU; browser checks are manual or via the report beacon.
- glam ≥ 0.34: camera matrices are in `glam::camera::{rh,lh}::{view,proj}`; use `proj::directx::perspective` for WebGPU (depth [0, 1]).
- wgpu 31: vertex buffer layouts and bind group layouts are passed as `Option`s; `TextureDescriptor` needs `texture_binding_view_dimension`.
- Judge "holds 60 fps" by mean frame interval and dropped-frame fraction (> 25 ms), not p95 (scheduling jitter). Browsers coarsen `performance.now()` to ~1 ms: use GPU timestamp queries for sub-ms costs.
- GPU timestamp durations are inflated when the GPU is lightly loaded (Apple DVFS); time GPU work headless with back-to-back submissions; never use an empty pass as a timing baseline.
- Browser adapter strings are not identifying: log browser name/version with every benchmark result.
- A native window launched from a script can open behind other windows and is then paced differently: use an always-on-top flag for scripted runs.
- GPU uniform grid: use an exact counting sort (atomic count + prefix sum + scatter); fixed-capacity bins overflow in dense crowds.
- WGSL: `target` is a reserved word; wgpu's default error handler hides shader errors — use an error scope + `get_compilation_info` natively. `override` constants work in Safari, Firefox and natively.
- Keep each pipeline layout at ≤ 8 storage buffers per stage (WebGPU default limit). Placeholder buffers bound to `array<T>` must hold at least one `T`.
- GPU float accumulation from many threads: fixed-point `atomicAdd` on `u32` beats additive-blend rasterisation.
- Averaged Jacobi PBD lets a crowd that keeps pushing compress to ~20 % overlap. Solved in M2 (`crates/antsim/src/sim.rs` module docs): velocity = the displacement the solver allowed, blended 4 % per step towards the wanted velocity (Weiss et al. 2017), so a blocked ant barely pushes (crowd of 10k: 4 % overlap, stable). Do not reintroduce "position += heading * speed".
- Strict collisions + point-like targets gridlock at 10k (nest rim and food piles become packed rings; anticipatory avoidance does nothing for ants that stand still). The M2 traffic rules fix it (ants go inside the nest and come out where the rim is free, blocked searchers give up, searchers held against the nest go back in): keep them when porting to WGSL. "Keep right while blocked" was tried and makes carriers orbit the nest.
- An ant that appears somewhere (spawn, nest exit) must get its "current position" for the solver at the new place, or the velocity-from-displacement step turns the jump into a velocity.
- With the simulation on the GPU, rendering dominates at high counts (Safari 50k: render ~11 ms vs sim ~1.4 ms): plan ant LOD / cheaper rendering before scaling further.
- In zsh, unquoted `$var` with several flags is passed as one argument; use `${=var}` in benchmark loops.
- Automatic pipeline layouts (`layout: None`) are exclusive to their pipeline: two pipelines with identical bindings still need one bind group each (M4 scan kernels).
- Keep a handle to every buffer a bind group uses for the bind group's lifetime (`GpuBackend::_keep`): the WebGPU backend may destroy a buffer when its Rust handle drops.
- Free-running CPU and GPU trajectories diverge within ~10 steps even when the port is exact: the averaged Jacobi correction divides by the contact count, which flips on rounding differences. Judge a port with re-synced single steps (`--gpubench`, `GPUBENCH-STEP`), and long runs by statistics.
- Several steps per frame share one submission: anything that changes per step (step counter, random seed) must live in a GPU buffer, not in a uniform written with `queue.write_buffer`.
- User edits of GPU-owned quantities (remaining food) must be additive edits applied on the GPU (`food_edit`), not overwrites from the CPU: the CPU sees GPU state only a few frames late. The CPU estimate = newest readback (tagged with the submission serial) + replay of the edits submitted after it (`GpuBackend::piles`).
