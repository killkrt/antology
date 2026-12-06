# Carry-over to the real project

What the real ant-colony project should reuse from this spike and what it should discard. Written for a reader who has never seen this repo. Required by `docs/SPIKE_HANDOFF.md` §11. Updated at the end of every milestone; final review against `docs/RESULTS.md` at M5.

Status: **final, reviewed against `docs/RESULTS.md` at end of M5 (2026-12-06)** — recommendation: Option C (all GPU). M5 browser runs were Safari only (`DECISIONS.md` D34), so Firefox validation of the M4 pheromone kernels is still pending (M0 entries backfilled). Labels: *validated* = ran in all three browsers; *native only* = verified natively, browsers pending.

## Exact versions that mattered

| Item | Version | Note |
|---|---|---|
| Rust toolchain | 1.100.0 stable (`aarch64-apple-darwin` host), edition 2024, resolver 3 | |
| wgpu | 31.0.1 | `default-features = false, features = ["std","metal","wgsl","webgpu"]` |
| winit | 0.30.13 | 0.31 was beta at the time |
| Trunk | 0.22.2 | bundles wasm-bindgen + wasm-opt (`-Oz` via `data-wasm-opt="z"`) |
| wasm-bindgen / wasm-bindgen-futures | 0.2.130 / 0.4.80 | |
| web-sys | 0.3.107 | |
| glam | 0.34.3 | use `glam::camera::*` (see `LESSONS.md` L4) |
| bytemuck | 1.25.2 (`derive`) | |
| log / env_logger / console_log / console_error_panic_hook / pollster | 0.4.35 / 0.11.12 / 1.1.0 / 0.1.7 / 0.4.0 | |
| Node.js | 26.14.0 | only for the headless WASI benchmark (`tools/run_wasi.mjs`); WASI is still marked experimental |
| Rust target `wasm32-wasip1` | via `rustup target add wasm32-wasip1` | headless `simbench` |
| GitHub Actions | `actions/checkout@v4`, `dtolnay/rust-toolchain@stable`, `Swatinem/rust-cache@v2`, `actions/upload-pages-artifact@v3`, `actions/deploy-pages@v4` | |

## Reuse as is

- `.github/workflows/pages.yml` — *validated (M0)*. Build on every push/PR, deploy only from `main`; `trunk build --release --public-url "/<repo>/"`. Requires Pages source "GitHub Actions" and `main` allowed in the `github-pages` environment (`LESSONS.md` L2).
- `Trunk.toml`, `index.html` (Trunk `<link data-trunk rel="rust" ... data-wasm-opt="z">`, early `navigator.gpu` check) — *validated (M0)*.
- Workspace `Cargo.toml` profile settings (deps at opt-level 2 in dev for usable native iteration) — *reasoned*.
- `tools/run_wasi.mjs` — *native only (M2)*: runs a `wasm32-wasip1` binary under Node's built-in WASI (Node 26.14.0); a headless way to time single-threaded WASM in V8 without browser timer coarsening.
- `crates/spike/src/scan.wgsl` — *validated natively, in Safari 27.2 and Firefox 161 (M3)*: generic multi-level in-place exclusive prefix sum over `u32` (1024-element blocks, 256 threads); with the Rust level setup in `gpu_sim.rs` it handles > 1M elements.
- `crates/spike/src/pheromones.wgsl` field kernels (`field_apply` with fixed-point atomic deposits, `field_diffuse`) and the deposit path of `behaviour` — *validated natively and in Safari 27.2 (M4)*: match `antsim::cpu` to 3e-7 per cell after 10 steps. The three-point sensing is reusable; the steering rules and parameters are placeholders.
- `crates/spike/src/gpu_sim.wgsl` contact kernel (`insert` / `scatter` / `contacts` with the counting-sort grid) — *validated (M3)*: matches the CPU reference statistically; reuse as the starting point for the GPU solver. The behaviour kernel is a placeholder.
- `tools/result_listener.py` + `tools/browser_batch.sh` + the `report=PORT` app param — *validated (M3)*: unattended browser benchmark batches without screenshots.
- Shaders: `crates/spike/src/ants.wgsl` (instanced ant + tripod gait, reads `array<Ant>` storage buffer by `instance_index`) and `crates/spike/src/common.wgsl` (shared `Ant` / `Globals` layout) — *validated in Safari and Firefox (M1)*, Chrome not yet run. `ground.wgsl` works but is a placeholder.

## Reuse the idea, rewrite the code

- `platform.rs` native/web split — right seam, but ad-hoc functions; the real project wants a proper trait/module.
- Procedural ant mesh (`ant_mesh.rs`) — per-vertex hip pivot + leg index is a cheap way to animate legs in the vertex shader; art and proportions need a real pass.
- GPU timer with a non-blocking readback pool (`gpu_timer.rs`) — pattern is sound; durations need care under DVFS (`LESSONS.md` L7).
- HUD statistics (`stats.rs`): rolling percentiles + dropped-frame fraction + 60 fps sweep — keep the metrics, rebuild the UI.

- `antsim` crate (M2): keeping the simulation in a dependency-free crate is worth repeating (unit-testable, headless benchmark, builds for native / wasm32 / wasip1). The behaviour model and parameters are hand-tuned placeholders (`DECISIONS.md` D16).
- `SimBackend` trait (`crates/spike/src/sim.rs`, M2): renderer-owned shared buffers + `step(queue, compute_pass)` is a good seam for CPU and GPU backends side by side; the real project will likely keep one backend.
- Pheromone overlay in the ground fragment shader reading a storage buffer (`ground.wgsl`, M2): simple and fast enough; the art needs a real pass.

- GPU backend structure (`gpu_sim.rs`, M3): ping-pong position buffers, explicit bind group layouts with two in/out variants, override constants for variants, per-workgroup-reduced stats atomics read back through a non-blocking pool. Sound pattern; the code is spike-grade.
- `sim_common.wgsl` prefix approach (M4): shared WGSL declarations by string concatenation — works, but the real project should consider a WGSL preprocessor / `naga_oil`-style composer so errors map to real files.
- Raster deposit (`deposit_raster.wgsl`, M4): points + additive blend into a float texture work in Safari and natively, but are slower than atomics; keep only as an idea for cases where many agents splat footprints larger than one cell.
- `--gpubench` (`crates/spike/src/gpubench.rs`, M3): headless CPU-vs-GPU comparison with position validation, field comparison (M4: `GPUBENCH-FIELD`) and back-to-back GPU timing; the real project should keep such a harness as a regression check for any solver change.

## Discard

- `fake_motion.wgsl` — placeholder movement for rendering measurements only.
- In-place (sequential) pheromone deposits in the CPU model — cannot be reproduced on the GPU; use double-buffered deposits (`DECISIONS.md` D29).
- Fixed-capacity grid bins — overflow in dense crowds (`LESSONS.md` L19); use the counting sort.
- The averaged Jacobi contact scheme as is — identical on CPU and GPU, but lets a pushing crowd compress to ~19 % overlap (`LESSONS.md` L14); the real project needs a different constraint handling or behaviour that stops pushing.
- Option B (hybrid CPU behaviour + GPU contacts) — browser readback latency 12–18 ms (`LESSONS.md` L24).
- The `#status` `<pre>` HUD and keyboard-only controls — spike UI, not product UI.
- `main.rs` app structure — single-file event handling grown for the spike.

## Benchmark scenarios (performance regression check)

Parameters work as URL query (`https://<pages-url>/?ants=10000&sweep`) or native CLI (`cargo run --release -- --ants=10000 --sweep`):

- `ants=N` — initial ant count (default 10,000). Keys `1`–`8` = presets 1k/5k/10k/25k/50k/100k/200k/500k, `+`/`-` = ×1.25.
- `measure=S` (or key `M`, 60 s) — fixed-length run; prints `MEASURE …` to the console/log with frame-interval mean/p50/p95/p99/max, dropped-frame %, and GPU pass means/p95 where timestamp queries exist.
- `sweep[=F]` (or key `B` = 60 fps, `V` = 30 fps) — automatic search for the largest ant count holding F fps (default 60): pass = mean interval ≤ 1.05 × period and ≤ 1 % intervals > 1.5 × period; 2 s warm-up + 5 s per probe, doubling then geometric bisection to 10 %; prints `SWEEP …`.
- `deposit=atomic|raster` (M4, key D) — GPU pheromone deposit variant; `MEASURE` lines include `[float32-blendable true|false]`.
- `backend=gpu|none`, `grid=sort|bins`, `gpustages`, `readback` (M3) — keys C (cycles cpu → gpu → fake → none), G, T; `MEASURE` adds GPU stage means, grid overflow / max cell and readback latency.
- Headless GPU vs CPU (M3, native): `cargo run --release -p spike -- --gpubench --ants=1000,10000,50000,100000 --scenario=dense,sparse --grid=sort --steps=720 --checkpoints=120,300,600,720 [--split] [--cpu=0] [--readback] [--iters=N] [--deposit=atomic,raster]`. Prints `GPUBENCH-VALIDATE`, `GPUBENCH-FIELD` (M4), `GPUBENCH`, `GPUBENCH-READBACK` lines. Use `--cpu=0` for GPU timing (CPU runs between windows let the GPU clock down).
- Browser batches (M3): `trunk serve --release --port 8080`, `python3 tools/result_listener.py 8081 out.txt`, then `tools/browser_batch.sh Safari out.txt "backend=gpu&scenario=dense&ants=10000&measure=60" …`.
- `backend=cpu|fake`, `scenario=sparse|dense`, `iters=N` (M2) — keys C / S / `[` `]`; `MEASURE` lines then include per-stage CPU step means (behaviour, grid, contacts, pheromones, upload, total) and contact overlap stats.
- `ontop` — native only: keep the window above other windows (an occluded window is paced differently, `LESSONS.md` L12).
- Headless CPU step (M2): `cargo run --release -p antsim --bin simbench -- --ants=1000,10000,50000 [--scenario=sparse,dense --steps=600 --warmup=120 --iters=3 --omega=1.5]`; V8/WASM: `cargo build --release -p antsim --bin simbench --target wasm32-wasip1 && node tools/run_wasi.mjs target/wasm32-wasip1/release/simbench.wasm --ants=…`. Prints `SIMBENCH …` lines.
- Make sure the machine is idle before any timing run (`LESSONS.md` L13).
- `quit` — native only: exit after the autostarted measurement / sweep (for scripted batches).
- `dist=D` — initial camera distance (default frames the whole world; framing changes the cost, record it).
- `vsync=0` — native only, uncapped present for headroom.
- Record with every result: browser + version, canvas size in px (HUD line 2), camera framing, ant count. Let `MEASURE` / `SWEEP` finish — mid-run HUD values are rolling 10-s windows only.
- Browsers coarsen `performance.now()` to ~1 ms: compare means and dropped-frame %, not p95 (`LESSONS.md` L9).
