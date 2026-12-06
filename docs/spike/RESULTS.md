# Spike results

Filled incrementally per milestone; final recommendation in M5 (see `docs/SPIKE_HANDOFF.md` §6, §8). Measured numbers only — anything not measured is marked as such.

## Environment

- Dev / reference machine: MacBook Air M4 (handoff §1). Native adapter reported by wgpu: `Apple M4`, Metal, IntegratedGpu.
- Toolchain: Rust 1.100, wgpu 31.0.1, winit 0.30.13, Trunk 0.22.2 (wasm-bindgen 0.2.130, wasm-opt `-Oz`).
- Deployed URL: https://killkrt.github.io/antology/

## Recommendation (M5, 2026-12-06): **Option C — all GPU. Go, with one untested risk (thermal: the 10-minute run was dropped from scope)**

- **Option A (CPU logic) is ruled out.** The handoff rule needs the whole CPU step under ~4 ms at 10k dense. Measured (M2, Q3): 10k dense CPU step 26–31 ms in Safari / Firefox, 11.3 ms headless in V8; even 10k sparse is 4.9 ms in browsers. The M2 numbers were taken under machine load and were not re-measured (owner reduced M5 scope, D34), but they miss the budget by 3–7x in dense, so load cannot change the verdict.
- **Option B (hybrid) is ruled out.** Reading ant positions back from the GPU takes 12 ms (Safari) to 18 ms (Firefox) per frame (Q4): the CPU behaviour would always work on positions one or more frames old.
- **Option C (all GPU) meets the core cell.** 10k dense holds 60 fps for 60 s on the GPU backend in Safari and Firefox (M3, Q4) and in Safari with GPU pheromones (M4, Q5). The M5 Safari runs (below) hold 60 fps at 10k, 20k and 50k ants in the foraging (sparse) scenario with the GPU sim pass at 0.4–1.4 ms. Behaviour, contacts and pheromones all run in WGSL with no per-frame readback (Q5); writing behaviour in WGSL is acceptable with a Rust reference model plus a headless CPU-vs-GPU diff (Q6).
- **Go rule status (handoff §6, owner-amended criterion D12, Chrome removed D32):** met for 60-s runs in Safari and Firefox; **not verified for the full 10 minutes** (thermal throttling on the fanless MacBook Air untested). Owner decision 2026-12-06: M5 reduced to three 60-s Safari runs (D34).
- **Risks the real project must handle:**
  1. Dense crowds of 50k+ keep compressing with the averaged Jacobi solver and fail 60 fps after 60 s (Q4, `LESSONS.md` L14). Needs a different contact scheme or behaviour that stops pushing; not a GPU limit (10k dense is fine).
  2. At 50k ants the render pass dominates: Safari GPU render 10.8 ms vs sim 1.4 ms (M5). Headroom beyond ~50k on this machine depends on cheaper ant rendering (LOD, smaller canvas), not on the simulation.
  3. Thermal behaviour over long sessions untested (10-minute run not done).
  4. Firefox not re-measured after GPU pheromones (M4) — last Firefox data is M3 (contacts only). Chrome never measured beyond M0 (D32). Phones / touch controls never tested on a real device.
- Throw away / carry over: `CARRY_OVER.md` (handoff §8 item 3).

## Q1 — Deploy (M0): **answered, yes**

- A Rust + wgpu WASM app (WebGPU backend only, no WebGL fallback compiled in) runs from GitHub Pages with no special headers (no COOP/COEP) in **Safari, Chrome and Firefox on macOS** — confirmed by the owner on 2026-12-05 (rotating triangle rendered, status line showing adapter and fps in all three).
- Observed in Firefox (screenshot from the owner): adapter name not exposed (`<unnamed adapter>`), backend `BrowserWebGpu`, device type `Other`, `timestamp-query: true`, 60.0 fps / 16.67 ms mean (vsync-locked).
- `timestamp-query` availability in Safari and Chrome: **not recorded yet** (status line shows it; read it in M1).
- Artefact sizes (release, commit `e69bffc`): wasm 437,070 B raw locally; 173,505 B transferred with gzip from Pages; JS glue 15,485 B gzip. Pages serves wasm as `application/wasm` (streaming compile possible), `cache-control: max-age=600`.
- Cold load time in a browser: **not measured yet** (only a single curl sample: wasm download 0.26 s). Measure in M5 with DevTools, cache disabled.

## Q2 — Rendering (M1): **answered for the 10k target — yes; Safari holds 60 fps with 50k simulated ants (M5) and up to ~104k in short GPU sweeps (M3); Firefox ~80k (M3); per-browser 30 fps sweeps not run (D34)**

Setup (commit on `feature/m1-ants`, not yet committed at time of writing): 204-triangle procedural ant, one instanced `draw_indexed`, legs animated in the vertex shader, fake motion in a compute pass, ground plane, depth buffer, no MSAA. World half-size = sqrt(N) (1 ant / 4 sq units); camera frames the whole world (all ants on screen; sub-pixel ants at >= 100k). Frame interval = time between redraw callbacks. "Holds F fps" = mean interval <= 1.05 x period and <= 1 % intervals > 1.5 x period (`DECISIONS.md` D12). Sweep: 2 s warm-up + 5 s per probe.

### Native reference (macOS, Apple M4, wgpu 31.0.1 Metal, vsync, 2026-12-05)

Window 1280x800 logical; surface size assumed 2560x1600 px (2x backing scale) — **assumption, not logged** (logging added afterwards). Machine otherwise idle (owner asked not to use it during the batch); single run each, thermal state not controlled.

| Run | Result |
|---|---|
| Sweep 60 fps | **134,500 ants** hold 60 fps; 146,700 fail (2.0 % dropped). Probes: 10k/20k/40k/80k/113.1k/134.5k pass (mean 16.7 ms, 0 % dropped); 160k fail (mean 18.5, 11 % dropped) |
| Sweep 30 fps | **269,100 ants** hold 30 fps (mean 30.3 ms); 293,400 fail (1.3 % > 50 ms); 320k fail (mean 35.7) |
| 10k, 60 s | interval mean 16.64, p50 16.66, p95 17.26, p99 21.42, max 30.62 ms, 0.0 % dropped; GPU motion 0.019 ms, render 7.29 ms mean (p95 7.99) |
| 50k, 60 s | mean 16.66, p50 16.66, p95 17.57, p99 21.13, max 48.47 ms, 0.0 % dropped; GPU motion 0.040, render 13.65 ms mean (p95 14.20) |
| 100k, 60 s | mean 16.66, p50 16.66, p95 17.69, p99 20.29, max 65.98 ms, 0.1 % dropped; GPU motion 0.062, render 14.11 ms mean (p95 14.06) |

Earlier 10-s exploratory runs (same build minus the 30 fps sweep): 1k ants vsync p95 17.68 ms (jitter, see `LESSONS.md` L6); 10k with `vsync=0` p50 2.11 ms (~470 fps median), 100k with `vsync=0` p50 11.71 ms.

Caveat: GPU render-pass durations are not proportional to ant count (50k ≈ 100k) and look inflated at low load — likely GPU clock scaling (`LESSONS.md` L7, assumption). Use the sweep numbers as the capacity metric.

### Browsers (owner screenshots, 2026-12-05, local `trunk serve --release`, macOS, Apple M4)

Partial data only: values are from the HUD's rolling 10-s window, not from completed `SWEEP` / `MEASURE` runs. Browser versions not recorded. Browser identity per screenshot confirmed by the owner.

| Browser | Adapter string | Canvas | Ants | Frame interval (rolling 10 s) | GPU (timestamp queries) |
|---|---|---|---|---|---|
| Safari | `apple`, BrowserWebGpu, `timestamp-query: true` | 2648x1742 px | 10,000 (6 s into a 60-s measure) | mean 16.61, p50 17, p95 17, p99 18, max 21 ms, 0.0 % dropped, 60.2 fps | motion mean 0.193 / p95 0.717 ms; render mean 5.002 / p95 9.601 ms; CPU encode 0.28 ms |
| Firefox | `<unnamed adapter>`, BrowserWebGpu, `timestamp-query: true` | 2940x1622 px | 20,000 (sweep 60 fps, probe in progress; 10k probe passed: mean 16.7, p95 18.0, 0 % dropped) | mean 16.66, p50 17, p95 18, p99 18, max 19 ms, 0.0 % dropped, 60.0 fps | motion mean 0.613 / p95 1.088 ms; render mean 9.262 / p95 11.868 ms; CPU encode 0.22 ms |
| Chrome | **not measured** | | | | |

- 10,000 ants at 60 fps: **yes** in Safari and Firefox (0 % dropped), and natively. 20,000 at 60 fps in Firefox (rolling window).
- Largest count holding 60 / 30 fps per browser: **not measured** — deferred to M5 test matrix (owner decision 2026-12-05).
- `timestamp-query`: Safari **true**, Firefox **true** (also M0), Chrome **not recorded** (M5).
- Both browsers report frame-interval percentiles in whole milliseconds: `performance.now()` is coarsened to ~1 ms there (no cross-origin isolation on Pages / local server). Means remain usable; p95 / p99 are quantised (`LESSONS.md` L9).
- Surprise: the fake-motion compute pass reports 0.19–0.61 ms mean in browsers vs 0.019 ms natively at similar counts (10–30x). Cause unknown; candidates: timestamp quantisation, browser-inserted bounds checks, pass overhead. Experiment for M3: compare an empty compute pass vs the motion pass per browser.

### Artefact size (M1, local `trunk build --release`, wasm-opt -Oz)

- wasm 526,860 B raw / 206,340 B gzip -9 (M0: 437,070 B raw / 171,386 B gzip -9); JS glue 97,217 B raw / 16,005 B gzip -9.

## Q3 — Contacts on CPU (M2): **answered provisionally — numbers contaminated by machine load; not re-measured (M5 scope reduced, D34); the verdict (CPU misses the 4 ms budget by 3–7x in dense) does not depend on the load**

**Validity warning:** all numbers below were taken on 2026-12-05 while other agents were running on the same machine (owner said to run anyway). Load average was 5.21 before the batch and 2.42 after. Treat them as indicative upper bounds, not clean results. The overlap and pair statistics do not depend on timing and are valid.

Setup: branch `feature/m2-cpu-sim`, `antsim::CpuSim` (`DECISIONS.md` D15–D19): one step = behaviour + grid (exact counting sort, cell 0.6) + Jacobi PBD contacts (3 iterations, omega 1.5, averaged) + pheromone evaporation/diffusion; fixed dt 1/60 s. Ant disc diameter 0.6, world half-size sqrt(N). Sparse = foraging, 1 ant per 4 sq units; dense = packed disc, every ant pushes to the centre forever (D16).

### Headless step time (`simbench`, 120 warm-up + 600 measured steps, mean ms)

V8/WASM = `wasm32-wasip1` build under Node 26.14.0 WASI (`tools/run_wasi.mjs`): single-threaded WASM in Chrome's engine, microsecond clock, no browser. A proxy for Chrome, not a Chrome measurement.

| Runtime | Ants | Scenario | behaviour | grid | contacts | pheromones | pack | **total mean** | total p95 | overlapping pairs/step | overlap mean / max |
|---|---|---|---|---|---|---|---|---|---|---|---|
| V8/WASM | 1,000 | sparse | 0.052 | 0.007 | 0.094 | 0.007 | 0.004 | **0.165** | 0.195 | 156 | 0.013 / 0.20 |
| V8/WASM | 1,000 | dense | 0.028 | 0.007 | 0.634 | 0.007 | 0.004 | **0.680** | 0.770 | 8,765 | 0.168 / 0.57 |
| V8/WASM | 10,000 | sparse | 0.684 | 0.071 | 0.885 | 0.070 | 0.040 | **1.750** | 1.840 | 353 | 0.0065 / 0.12 |
| V8/WASM | 10,000 | dense | 0.337 | 0.067 | 10.777 | 0.070 | 0.039 | **11.290** | 22.788 | 143,179 | 0.160 / 0.59 |
| V8/WASM | 50,000 | sparse | 3.643 | 0.375 | 4.440 | 0.347 | 0.200 | **9.006** | 9.220 | 1,218 | 0.0067 / 0.17 |
| V8/WASM | 50,000 | dense | 1.713 | 0.359 | 29.657 | 0.351 | 0.196 | **32.277** | 52.631 | 262,404 | 0.113 / 0.59 |
| native | 1,000 | sparse | 0.044 | 0.026 | 0.082 | 0.004 | 0.001 | **0.157** | 0.268 | 164 | 0.015 / 0.23 |
| native | 1,000 | dense | 0.013 | 0.023 | 0.487 | 0.004 | 0.001 | **0.526** | 0.622 | 8,735 | 0.168 / 0.57 |
| native | 10,000 | sparse | 0.485 | 0.259 | 0.641 | 0.037 | 0.008 | **1.429** | 1.532 | 354 | 0.0065 / 0.11 |
| native | 10,000 | dense | 0.192 | 0.227 | 9.479 | 0.036 | 0.007 | **9.942** | 20.876 | 143,189 | 0.160 / 0.59 |
| native | 50,000 | sparse | 2.638 | 1.278 | 3.350 | 0.184 | 0.038 | **7.489** | 7.718 | 1,232 | 0.0071 / 0.21 |
| native | 50,000 | dense | 1.023 | 1.086 | 25.579 | 0.188 | 0.040 | **27.915** | 46.504 | 262,362 | 0.113 / 0.59 |

### In-app native runs (spike window, `--measure=20 --ontop`, vsync, 2560x1600 px, CPU stages incl. upload, mean ms)

| Ants | Scenario | CPU step total (p95) | contacts | frame interval mean / dropped | overlapping pairs/step |
|---|---|---|---|---|---|
| 1,000 | sparse | 0.649 (0.798) | 0.238 | 16.60 ms / 0.0 % | 285 |
| 1,000 | dense | 1.895 (2.502) | 1.585 | 16.64 ms / 0.1 % | 8,488 |
| 10,000 | sparse | 4.143 (4.805) | 1.770 | 16.64 ms / 0.1 % | 679 |
| 10,000 | dense | 14.866 (32.602) | 14.241 | 20.38 ms / 22.5 % — **fails 60 fps** | 227,529 |
| 50,000 | sparse | 8.134 (8.532) | 3.575 | 16.68 ms / 0.2 % | 1,766 |
| 50,000 | dense | 25.384 (45.543) | 22.841 | 28.02 ms / 59.2 % — fails 60 and 30 fps | 231,578 |

### Browsers (agent-run, 2026-12-05, local `trunk serve --release`, `?ants=10000&scenario=…&measure=60`, CPU backend, 3 iterations; machine under load, see the warning above)

Values from the finished `last run:` line in the HUD (60-s runs). CPU stage timers are coarsened to ~1 ms in both browsers (`LESSONS.md` L9), so only the means are meaningful. Chrome not run (owner decision, `DECISIONS.md` D21).

| Browser | Canvas | Scenario | Frames | Frame interval mean / dropped | CPU step mean ms: behaviour / grid / contacts / pheromones / upload = **total** (p95) | Pairs/step, overlap mean / max | GPU render mean |
|---|---|---|---|---|---|---|---|
| Safari 27.2 (WebKit 605.1.15) | 2648x1742 | sparse | 3,601 | 16.66 ms / 0.0 % — holds 60 fps | 1.367 / 0.110 / 3.157 / 0.135 / 0.095 = **4.864** (6.0) | 5,453, 0.027 / 0.40 | 3.947 ms |
| Safari 27.2 | 2648x1742 | dense | 2,061 | 29.11 ms / 62.9 % — fails 60 and 30 fps | 0.407 / 0.063 / 25.734 / 0.074 / 0.047 = **26.325** (37.0) | 456,919, 0.177 / 0.60 | 3.801 ms |
| Firefox 161.0 | 2940x1622 | sparse | 3,595 | 16.69 ms / 0.0 % (max 104 ms) — holds 60 fps | 1.393 / 0.167 / 3.152 / 0.133 / 0.103 = **4.948** (6.0) | 5,439, 0.027 / 0.40 | n/a (bug, below) |
| Firefox 161.0 | 2940x1622 | dense | 1,784 | 33.64 ms / 62.3 % — fails 60 and 30 fps | 0.445 / 0.087 / 30.359 / 0.086 / 0.061 = **31.039** (48.0) | 423,502, 0.174 / 0.60 | n/a |

- Firefox GPU timings stayed at "waiting…": with the CPU backend the compute pass is empty, Firefox returns equal begin/end timestamps, and the timer dropped zero durations as invalid. Fixed after the runs (`LESSONS.md` L18); Firefox GPU render time for M2 is therefore not measured.
- **Sparse is not stationary either:** after 60 s the trails gather ants into clumps, so 10k sparse has ~5,400 overlapping pairs per step in the browsers, against ~350 in the 10-s headless run and ~680 in the 20-s native in-app run. Contacts then cost ~3.2 ms of the ~4.9-ms browser step.

### Findings (provisional)

- **Q3 answer (V8/WASM, single thread, 3 iterations):** step ≈ 0.17 / 1.75 / 9.0 ms at 1k / 10k / 50k sparse; ≈ 0.68 / 11.3 / 32.3 ms dense. WASM in V8 is 1.05–1.3x the native time for the whole step.
- **Against the Option A rule (whole step < ~4 ms at 10k dense):** fails by 6–8x in the browsers (26.3 ms Safari, 31.0 ms Firefox), and by ~3x headless (11.3 ms V8/WASM). Even 10k sparse is above 4 ms in the browsers after 60 s (4.9 ms). Provisional conclusion: **the single-threaded CPU backend cannot carry 10k ants with contacts in the dense worst case**; Q4 (GPU contacts) decides the option.
- **The dense cost does not settle:** under constant inward push the Jacobi solver lets the crowd compress, so neighbours and overlapping pairs keep growing. 10k dense had 54k pairs/step over a 300-step exploratory run and 143k over these 600 steps (227k in the 20-s in-app run); the step time grows with them (p95 ≈ 2x mean). Overlap stays at ~16 % of the diameter on average and up to a full diameter (`LESSONS.md` L14). A dense benchmark must state how long it ran.
- **In-app step time is 2–3x the headless time for the same build** (10k sparse: 4.1 ms in-app vs 1.4 ms headless, native). Cause unknown; assumption: at 60 fps the CPU idles between frames and runs at a lower clock, or the thread is scheduled on efficiency cores, while the headless loop keeps a performance core busy (compare `LESSONS.md` L7 for the GPU). Proposed experiment: in-app run with `vsync=0` (no idle time) vs vsync. Until then, use in-app numbers for frame-budget decisions.
- Grid build is faster in V8/WASM than natively (10k: 0.07 vs 0.26 ms). Cause unknown, not investigated.
- Browsers (table above): at 10k the CPU step takes ~4.9 ms in sparse (holds 60 fps) and 26–31 ms in dense (fails 60 and 30 fps) in both Safari and Firefox. That is close to the native in-app numbers, and 2.8x (sparse) / 2.3–2.7x (dense) the headless V8/WASM numbers. Per-stage means rely on the assumption that stage start times are spread uniformly within the 1-ms timer steps.
- Grid bin overflow: n/a on the CPU (exact counting sort).
- Artefact size (M2, `trunk build --release`): wasm 560,037 B raw / 220,850 B gzip -9 (M1: 526,860 / 206,340); JS 97,175 B / 16,005 B gzip.

## Q4 — Contacts on GPU (M3): **answered — the GPU solver behaves the same as the CPU one and costs 10–16x less than the CPU step at 10k–100k (headless native); 10k dense holds 60 fps in Safari and Firefox; Option B ruled out by readback latency**

Machine idle (owner confirmed, 2026-12-05; load average 2–3 from the agent's own tooling and the editor). Branch `feature/m3-gpu-contacts`. Setup: backend `gpu` (`crates/spike/src/gpu_sim.rs`, `gpu_sim.wgsl`, `scan.wgsl`; `DECISIONS.md` D23–D26): one step = clear → behaviour → grid → Jacobi contacts (3 iterations, omega 1.5, averaged, same math and overlap definition as `antsim::cpu`, D18) → finish, all in compute shaders; the render pass reads the ant buffer the `finish` kernel writes (no CPU readback in the frame loop; stats come back through a non-blocking pool of mappable buffers). Grid: exact counting sort (default) or 8-slot bins. GPU behaviour = CPU behaviour without pheromones (M4), so **dense is the same logic on both backends**; sparse is not comparable (no trails on the GPU yet).

### Does it behave the same? (headless `--gpubench`, native Metal, same initial layout, same step counts)

- Position agreement CPU vs GPU, 10k dense: max |Δpos| 3.8e-6 after step 1, 9.5e-6 after step 2, 9.4e-3 after step 10 (float rounding and neighbour order, then chaotic divergence). Carrying flags identical.
- Contact statistics at identical step counts (pairs = overlapping pairs in the last Jacobi iteration; overlap in world units, ant diameter 0.6):

| Ants | Step | GPU sort: pairs / overlap mean / max | CPU: pairs / overlap mean / max | GPU bins (8 slots): pairs / mean / overflowed ants / max cell |
|---|---|---|---|---|
| 1,000 dense | 720 | 9,705 / 0.1719 / 0.568 | 9,643 / 0.1722 / 0.564 | 10,048 / 0.1840 / 337 / 130 |
| 10,000 dense | 120 | 25,358 / 0.0590 / 0.465 | 25,370 / 0.0590 / 0.486 | — |
| 10,000 dense | 300 | 55,487 / 0.1495 / 0.566 | 55,408 / 0.1497 / 0.555 | 37,524 / 0.1287 / 645 / 231 |
| 10,000 dense | 720 | 387,487 / 0.1946 / 0.589 | 387,532 / 0.1946 / 0.593 | 39,074 / 0.1645 / 5,363 / 1,491 |
| 50,000 dense | 720 | 612,471 / 0.1783 / 0.589 | 612,425 / 0.1784 / 0.593 | 180,545 / 0.1309 / 5,955 / 1,554 |
| 100,000 dense | 720 | 749,341 / 0.1579 / 0.590 | 749,317 / 0.1579 / 0.588 | 318,902 / 0.1035 / 5,943 / 1,496 |

- **Answer:** with the counting-sort grid the GPU solver reproduces the CPU solver statistically at every checkpoint (pairs within 0.1–1 %, mean overlap within 0.0003). Stability / jitter in dense crowds is therefore the same as on the CPU, i.e. the averaged Jacobi scheme lets the crowd compress to ~19 % mean overlap (`LESSONS.md` L14); that is a property of the solver, not of the GPU.
- **Grid bin overflow:** zero in sparse (max cell 2–3) with both grids; with 8-slot bins the dense crowd overflows (645 ants at step 300, ~5,400–6,000 at step 720) and the result diverges from the CPU (`LESSONS.md` L19). Counting sort has no overflow by construction; the busiest cell held 120–130 ants at step 720, 199 after 60 s in-app (10k) and 912 after 60 s at 50k.
- Effect of the iteration count (10k dense, step 720, GPU = CPU within 0.1 %): 2 iterations → 716k pairs, mean overlap 0.199; 3 → 387k, 0.195; 4 → 257k, 0.190; 6 → 152k, 0.181. More iterations slow the compression but do not stop it.

### Cost — headless GPU throughput (native Metal, back-to-back steps, wall ms per step over the window ending at the step shown; CPU = same `CpuSim`, native, same steps)

| Ants | Scenario | GPU step at 120 / 300 / 720 steps (ms) | CPU step at 120 / 300 / 720 steps (ms) |
|---|---|---|---|
| 1,000 | dense | 0.30 / 0.20 / 0.22 | 0.24 / 0.45 / 0.55 |
| 1,000 | sparse* | 0.14 / 0.10 / 0.11 | 0.10 / 0.10 / 0.13 |
| 10,000 | dense | 0.27 / 0.34 / 1.16 | 2.62 / 4.02 / 19.06 |
| 10,000 | sparse* | 0.33 / 0.24 / 0.31 | 1.39 / 1.43 / 1.49 |
| 50,000 | dense | 0.95 / 0.87 / 2.84 | 14.71 / 16.93 / 43.49 |
| 50,000 | sparse* | 0.79 / 0.62 / 0.68 | 7.44 / 7.44 / 7.60 |
| 100,000 | dense | 1.75 / 1.56 / 3.95 | 29.94 / 32.48 / 63.25 |
| 100,000 | sparse* | 1.38 / 1.18 / 1.20 | 15.01 / 15.10 / 15.69 |

\* sparse: the CPU step includes pheromones and sensing, the GPU step does not (M4), so sparse rows compare unequal work. At 1,000 ants the GPU wall time is dominated by per-step encode + submit on the CPU (~0.1–0.2 ms), not by the GPU.

- Per-stage split (one timed compute pass per stage, `gpustages`; few samples per window): contacts take 70–95 % of the GPU step. 10k dense at step 720: clear 0.006, behaviour 0.005, grid (sort) 0.026, contacts 0.785, finish 0.005 ms. 100k dense at step 300: clear 0.052, behaviour 0.036, grid 0.200, contacts 1.099, finish 0.051 ms. Grid with bins instead of sort: 10k 0.005 vs 0.026 ms; 100k 0.067 vs 0.200 ms.
- GPU step time grows with crowd compression exactly like the CPU (more neighbours per cell), but from a 5–17x lower base.

### Cost — in-app native (spike window, vsync, 2560x1600 px, `--measure`, GPU timestamps; 60 s runs start from the initial layout)

| Run | Frame interval mean / dropped | GPU sim pass mean (p95) | Render mean | Pairs/step (mean over run) | Max cell |
|---|---|---|---|---|---|
| gpu 10k sparse, 60 s | 16.65 ms / 0.0 % — holds 60 fps | 0.446 (0.457) ms | 8.92 ms | 148 | 3 |
| gpu 10k dense, 60 s | 16.65 ms / 0.0 % — holds 60 fps | 5.159 (8.627) ms | 6.10 ms | 551,601 | 199 |
| gpu 50k dense, 60 s | 23.29 ms / 37.2 % — fails 60 fps (30 fps criterion not evaluable from this line: p99 50.2 ms) | 11.613 (29.887) ms | 8.04 ms | 6,067,989 | 912 |
| gpu 100k dense, 60 s | 29.08 ms / 45.7 % — fails 60 | 11.949 (36.224) ms | 11.56 ms | 4,615,607 | 866 |
| gpu 10k dense, 20 s, split stages | 16.64 ms / 0.0 % | 2.315 (7.897): clear 0.017, behaviour 0.025, grid 0.105, contacts 2.060, finish 0.092 | 6.37 ms | 303,336 | 188 |
| gpu 10k dense, 20 s, bins | 16.65 ms / 0.1 % | 0.518 (0.553) ms | 8.56 ms | 32,323 (bins overflow: mean 4,020 / max 8,759 ants per step) | 3,435 |
| cpu 10k dense, 20 s (M2, under load, for reference) | 20.38 ms / 22.5 % — fails | CPU step 14.9 ms | — | 227,529 | — |

- In-app GPU timestamps are 2–5x the headless back-to-back wall time for the same work (10k dense: 5.2 ms over 60 s vs ~1–3 ms headless at comparable compression). Assumption: at 60 fps the GPU idles between frames and clocks down (`LESSONS.md` L7, L21). The frame interval is what counts: 10k dense holds 60 fps for the full 60 s on the GPU backend, where the CPU backend failed (M2).
- Largest count holding 60 fps (sweep, 2 s warm-up + 5 s per probe, each probe restarts from the initial layout): **123,300 ants for gpu sparse and for gpu dense** (134,500 fails). Each dense probe lasts only ~420 steps, before the crowd compresses much, so the sweep is limited by rendering (M1 fake-motion limit: 134,500), not by contacts. The 60-s dense runs above are the contact worst case.
- 50k and 100k dense fail 60 fps after 60 s because the crowd keeps compressing (millions of overlapping pairs, up to ~900 ants per cell); this is the L14/L17 solver behaviour, not a fixed cost.

### Empty vs motion compute pass (L11 experiment), native

| Backend | 10k: GPU sim pass mean (p95) | 100k: GPU sim pass mean (p95) |
|---|---|---|
| none (empty pass) | 0.000 (0.000) ms | 0.000 (0.000) ms |
| fake motion | 0.026 (0.029) ms | 0.094 (0.158) ms |

Native: an empty pass reads 0 (on Metal an empty pass writes no timestamps at all, `LESSONS.md` L20, so "0" means "not encoded"); the motion pass scales with ant count. Browser numbers below.

### Option B probe — reading the ant buffer back every frame (`DECISIONS.md` D22)

- Headless native, synchronous (step + copy the whole ant buffer + map + read, wall per step, steps 301–420), vs the GPU step alone (timestamps): 1k dense 0.49 vs 0.14 ms; 10k dense 0.74 vs 0.36 ms (234 KB); 10k sparse 0.47 vs 0.11 ms; 50k dense 1.40 vs 0.92 ms (1.17 MB); 50k sparse 0.99 vs 0.48 ms. The round-trip overhead natively is ~0.35–0.5 ms per frame on top of the GPU work, during which the CPU waits.
- In-app native (async, `readback`): 16.67 ms mean submit → callback, i.e. exactly one frame: natively the callback only runs at the next frame's `device.poll`, so this number is the polling granularity, not the GPU latency.

### Browsers (agent-run, 2026-12-05, machine idle, local `trunk serve --release`, macOS, Apple M4)

Results collected without screenshots: each tab ran `?report=8081&…`, sent its finished `MEASURE` / `SWEEP` line with `navigator.sendBeacon` to a local listener and then stopped rendering (`DECISIONS.md` D27). Safari 27.2 (WebKit 605.1.15), canvas 2648x1742 px; Firefox 161.0, canvas 2940x1622 px. Chrome not run (owner decision for M3). Timers are coarsened to ~1 ms (`LESSONS.md` L9): compare means. "Sampled steps" = frames whose stats readback came back.

| Run | Browser | Frame interval mean / dropped | GPU sim pass mean (p95) | Render mean | Pairs/step, overlap mean / max | Max cell |
|---|---|---|---|---|---|---|
| gpu 10k dense, 60 s | Safari | 16.67 ms / 0.0 % — **holds 60 fps** | 4.965 (8.593) ms | 3.35 ms | 545,628, 0.1850 / 0.596 | 199 |
| gpu 10k dense, 60 s | Firefox | 16.70 ms / 0.0 % (max 153 ms) — **holds 60 fps** | 5.402 (9.278) ms | 5.29 ms | 550,866, 0.1854 / 0.596 | 198 |
| gpu 10k sparse, 60 s | Safari | 16.66 ms / 0.0 % — holds 60 fps | 0.476 (1.749) ms | 5.17 ms | 148, 0.0039 / 0.179 | 3 |
| gpu 10k sparse, 60 s | Firefox | 16.66 ms / 0.0 % — holds 60 fps | 0.452 (0.463) ms | 4.63 ms | 148, 0.0039 / 0.179 | 3 |
| gpu 50k dense, 60 s | Safari | 23.20 ms / 35.1 % — fails 60 fps | 8.005 (29.343) ms | 7.62 ms | 2,391,012, 0.1487 / 0.599 | 909 |
| gpu 50k dense, 60 s | Firefox | 24.02 ms / 34.7 % — fails 60 fps | 9.313 (17.992) ms | 10.44 ms | 5,818,612, 0.1683 / 0.599 | 914 |
| gpu 10k dense, 30 s, split stages | Safari | 16.66 ms / 0.0 % | 4.000 (8.294): clear 0.091, behaviour 0.043, grid 0.157, contacts 3.531, finish 0.104 | 3.81 ms | 419,192 | 194 |
| gpu 10k dense, 30 s, split stages | Firefox | 16.67 ms / 0.0 % | 3.255 (6.500): clear 0.128, behaviour 0.044, grid 0.137, contacts 2.922, finish 0.016 | 4.82 ms | 434,502 | 192 |

- **10k dense (the mandatory core cell) holds 60 fps for 60 s on the GPU backend in Safari and Firefox**, with the GPU sim pass at ~5 ms mean after 60 s of compression (p95 ~9 ms), against a CPU step of 26–31 ms in the same browsers in M2 (that one failed 60 and 30 fps).
- Browser GPU sim cost is close to native in-app (10k dense 60 s: Safari 4.97, Firefox 5.40, native 5.16 ms). Contact stats after 60 s agree across native / Safari / Firefox within ~1 % (same algorithm, different float details).
- Largest count holding 60 fps, gpu dense sweep (each probe restarts from the initial layout, ~420 steps): **Safari 103,700**, **Firefox 80,000** (87,200 fails with 1.4 % dropped), native 123,300. Short probes are limited by rendering, not contacts (see the native note).
- 50k dense fails 60 fps in both browsers after 60 s, like natively: the crowd compresses to ~900 ants per cell (solver behaviour, `LESSONS.md` L14).
- Safari and Firefox expose `timestamp-query` and pipeline-overridable constants work in both (the GPU backend depends on them).

#### Empty vs motion compute pass (L11 experiment)

| Backend | Safari: GPU sim pass mean (p95) | Firefox | Native |
|---|---|---|---|
| none (empty pass), 10k | 0.870 (0.870) ms | 0.000 (0.000) ms | 0.000 ms |
| fake motion, 10k | 0.065 (0.475) ms | 0.039 (0.060) ms | 0.026 ms |
| fake motion, 100k | 0.120 (0.195) ms | 0.054 (0.069) ms | 0.094 ms |

- With the machine idle, the fake-motion pass costs 0.04–0.07 ms at 10k in the browsers, not the 0.19–0.61 ms of M1. The M1 numbers came from owner-run browser sessions (machine state unknown) and partial rolling windows; the fixed per-pass overhead is small in both browsers. Cause of the M1 values: still unknown; the most likely explanation (assumption) is GPU clocking / load during those runs (L7, L21).
- Safari reports a constant 0.870 ms for an empty compute pass (p95 = mean, so probably very few or identical samples) while a pass with work reads 0.065 ms: empty-pass timestamps are not meaningful in Safari either (Firefox and native report 0). Do not use empty passes as a timing baseline.

#### Option B probe in browsers (10k dense, 30 s, whole ant buffer = 234 KB copied back every frame)

| Browser | Readback submit → map callback: mean / p50 / p95 / max | Frame interval mean / dropped |
|---|---|---|
| Safari | 11.96 / 12.00 / 17.00 / 20.00 ms | 16.66 ms / 0.0 % |
| Firefox | 18.05 / 18.00 / 19.00 / 36.00 ms | 16.67 ms / 0.0 % |

- The data comes back **12 ms (Safari) to 18 ms (Firefox) after submit**, i.e. 1 frame or more later. A hybrid (Option B) step cannot use this frame's GPU contacts for this frame's CPU behaviour; it would run on positions one or two frames old, or stall. The probe itself did not cost frames (60 fps held), so the copy bandwidth is not the problem; the latency is. **Option B is not viable in browsers at 60 fps with up-to-date positions** (measured latency; a hybrid with one-frame-stale positions was not built, owner decision D22).


## Q5 — Pheromones on GPU (M4): **answered — yes: deposit, evaporation, diffusion and three-point sensing all run in WGSL with no per-frame readback; the GPU model matches the CPU model; cost at 10k is ~0.02–0.05 ms of GPU time per step (atomic deposit)**

Machine idle (owner confirmed, 2026-12-05; load average ~1.9 from the editor and the agent's tooling). Branch `feature/m4-gpu-pheromones`. Setup (`DECISIONS.md` D29–D31): the `gpu` backend's behaviour kernel (`crates/spike/src/pheromones.wgsl`) wanders, steers at a seen target or senses the followed channel at three points (left / centre / right, 2.5 ahead, ±0.6 rad), flips state at the target (timer reset), deposits `deposit * exp(-0.03 t) * dt` on the other channel, moves; after the contact solve, `field_apply` adds the step's deposits (capped at 5) and `field_diffuse` does 4-neighbour diffusion + evaporation into the renderer's shared field buffer, which the ground shader reads. The CPU reference was changed to the same order (sense the previous step's field, deposit into a per-step buffer; D29). Two deposit scatter variants (handoff §5): **atomic** (`atomicAdd` of fixed point 2^-24 into a `u32` buffer, default) and **raster** (one point per ant, additive blending into a field-sized `Rg32Float` texture, `deposit_raster.wgsl`; needs `float32-blendable`, else `Rg16Float`).

### No readback

Nothing in the frame loop reads GPU data back: the field lives only in GPU buffers (`field`, `field_tmp`, deposits), written and read by compute (and, in raster mode, one render pass) inside the frame's command buffer. The only GPU → CPU traffic is the existing non-blocking stats pool (contact stats, carrying, delivered; M3). Native and Safari runs below hold 60 fps with pheromones on.

### Does it behave the same? (headless `--gpubench`, native Metal, same initial layout, same step counts)

- 10k sparse (trails active), atomic deposit: max |Δpos| CPU vs GPU 7.6e-6 / 8.5e-6 / 2.8e-5 after steps 1 / 2 / 10; field max |Δcell| 7.1e-8 / 1.1e-7 / 2.8e-7; field sums per channel equal to 4 decimals; carrying flags identical. Raster deposit: same positions, field max |Δcell| ≤ 6e-8. Dense unchanged vs M3 (3.8e-6 after step 1, contact stats within 0.1 %).
- After ~100 steps trajectories diverge chaotically (as for contacts in M3). Long sparse runs, 3600 steps (60 s simulated), atomic:

| Ants | Field sum to-home GPU / CPU | to-food GPU / CPU | Delivered GPU / CPU | Carrying GPU / CPU |
|---|---|---|---|---|
| 1,000 | 1,663 / 1,572 | 4,145 / 3,905 | 422 / 378 | 795 / 745 |
| 1,500 | 2,735 / 2,718 | 6,090 / 6,178 | 534 / 500 | 1,177 / 1,172 |
| 2,000 | 2,980 / 2,268 | 9,056 / 8,847 | 224 / 86 | 1,783 / 1,882 |
| 2,500 | 3,891 / 3,823 | 10,087 / 10,494 | 219 / 193 | 2,164 / 2,175 |
| 3,000 | 4,575 / 5,145 | 12,956 / 13,282 | 192 / 335 | 2,557 / 2,582 |
| 4,000 | 5,837 / 5,747 | 15,758 / 15,069 | 37 / 16 | 3,363 / 3,409 |
| 5,000 | 8,512 / 8,107 | 17,573 / 17,388 | 146 / 71 | 3,654 / 3,845 |
| 7,000 | 11,886 / 11,914 | 21,287 / 20,690 | 69 / 68 | 4,453 / 4,475 |
| 10,000 | 16,791 / 17,003 | 23,418 / 23,429 | 40 / 110 | 5,211 / 5,140 |

  Delivered food is a small, noisy count (single trajectory per row, no seed parameter): GPU higher in 6 rows, lower in 2, equal in 1 (totals 1,883 vs 1,757); field totals agree within a few % except the 2k / 3k to-home rows (≤ 30 %). **Answer: same model, statistically equivalent within the run-to-run variation visible here** (variance not estimated properly — needs several seeds; not done).
- Visual check (native, 10k sparse, 55 s): trails form between nest and the four food sources on the GPU backend (to-food red around the sources, to-home blue diffuse); screenshot kept out of the repo.

### Cost — headless GPU throughput (native Metal, `--cpu=0`, back-to-back steps, wall ms per step over the window ending at the step shown)

| Ants | Scenario | Atomic: 120 / 300 / 720 | Raster: 120 / 300 / 720 |
|---|---|---|---|
| 1,000 | sparse | 0.26 / 0.12 / 0.11 | 0.23 / 0.21 / 0.21 |
| 1,000 | dense | 0.10 / 0.13 / 0.16 | 0.22 / 0.23 / 0.23 |
| 10,000 | sparse | 0.15 / 0.15 / 0.15 | 0.24 / 0.24 / 0.24 |
| 10,000 | dense | 0.16 / 0.24 / 1.00 | 0.25 / 0.28 / 1.07 |
| 50,000 | sparse | 0.65 / 0.63 / 0.64 | 0.75 / 0.74 / 0.76 |
| 50,000 | dense | 0.75 / 0.82 / 2.69 | 0.82 / 0.90 / 2.84 |
| 100,000 | sparse | 1.36 / 1.34 / 1.33 | 1.56 / 1.54 / 1.50 |
| 100,000 | dense | 1.50 / 1.58 / 3.93 | 1.77 / 1.92 / 4.30 |

(720 = window 600–720.) Two repeat runs of the 10k / 100k rows (windows 120 / 300 / 720) reproduced the sparse values within 0.01 ms (10k: atomic 0.15, raster 0.23–0.25; 100k: atomic 1.27–1.30, raster 1.48).

- **Raster costs more than atomic**: +0.09–0.1 ms per step at 1k–10k, +0.2–0.4 ms at 100k (extra render pass + pass breaks; the deposit itself is cheap either way).
- Per-stage split (`--split`, one timed pass per stage, means over 720 steps; few samples): pheromones stage (apply + diffuse; raster: + deposit render pass) atomic 0.005 / 0.023 / 0.144 / 0.281 ms at 1k / 10k / 50k / 100k sparse, raster 0.046 / 0.137 / 0.369 / 0.786 ms. Behaviour stage with sensing 0.013 ms at 10k sparse, 0.17 ms at 100k sparse. Contacts still dominate dense steps.
- The M4 10k sparse step (0.15 ms) is lower than M3's (0.24–0.33 ms) despite more work. Assumption: M3's bench ran the CPU simulation between GPU windows (`--cpu` on), so each window started with a clocked-down GPU (`LESSONS.md` L21); this batch used `--cpu=0`. Not verified.

### Cost — in-app native (spike window, vsync, 2560x1600 px, `--measure`, GPU timestamps)

| Run | Frame interval mean / dropped | GPU sim pass mean (p95) | Render mean | Pairs/step | Max cell |
|---|---|---|---|---|---|
| gpu 10k sparse atomic, 60 s | 16.64 ms / 0.0 % — holds 60 fps | 0.709 (1.240) ms | 6.77 ms | 5,590 | 6 |
| gpu 10k sparse raster, 60 s | 16.65 ms / 0.0 % — holds 60 fps | 1.768 (4.672) ms | 6.86 ms | 5,598 | 5 |
| gpu 10k dense atomic, 60 s | 16.66 ms / 0.0 % — holds 60 fps | 3.521 (7.888) ms | 5.36 ms | 551,369 | 196 |
| gpu 10k dense raster, 60 s | 16.66 ms / 0.0 % — holds 60 fps | 2.742 (7.908) ms | 5.11 ms | 551,346 | 198 |
| gpu 10k sparse atomic, 20 s, split | 16.64 ms / 0.0 % | 0.155: clear 0.008, behaviour 0.018, grid 0.051, contacts 0.135, finish 0.007, pheromones 0.046 | 3.45 ms | 735 | 4 |
| gpu 10k sparse raster, 20 s, split | 16.62 ms / 0.1 % | 0.707: clear 0.019, behaviour 0.035, grid 0.147, contacts 0.320, finish 0.135, pheromones 0.324 | 5.92 ms | 736 | 4 |
| gpu 100k sparse atomic, 60 s | 16.72 ms / 0.4 % — holds 60 fps | 2.143 (4.001) ms | 15.93 ms | 13,654 | 7 |

- Sparse pairs/step grow over a run as ants gather on trails (735 in the first 20 s, ~5,600 averaged over 60 s); 10k sparse with trails is still far cheaper than 10k dense.
- In-app timestamps vary with GPU clocking (dense atomic 3.5 ms here vs 5.2 ms for the same contact work in M3; L7/L21): compare frame intervals, not these means, across runs.

### Browser (Safari 27.2, agent-run, 2026-12-05, local `trunk serve --release`, canvas 2648x1742 px; Firefox not run — owner: browser performance belongs to M5; Chrome removed from the matrix, D32)

| Run | Frame interval mean / dropped | GPU sim pass mean (p95) | Render mean | Pairs/step (sampled steps) |
|---|---|---|---|---|
| gpu 10k sparse atomic, 60 s | 16.66 ms / 0.0 % — holds 60 fps | 0.627 (1.716) ms | 5.86 ms | 2,164 (2,092 of 3,601) |
| gpu 10k sparse raster, 60 s | 16.67 ms / 0.0 % — holds 60 fps | 1.329 (2.310) ms | 5.33 ms | 5,548 (3,599) |
| gpu 10k dense atomic, 60 s | 16.66 ms / 0.0 % — holds 60 fps | 5.823 (7.976) ms | 3.71 ms | 544,782 (3,427) |
| gpu 10k dense raster, 60 s | 16.66 ms / 0.0 % — holds 60 fps | 5.914 (8.352) ms | 3.37 ms | 543,867 (3,386) |
| gpu 10k sparse atomic, 30 s, split | 16.68 ms / 0.1 % | 0.969: clear 0.266, behaviour 0.083, grid 0.144, contacts 0.314, finish 0.037, pheromones 0.091 | 5.86 ms | 1,598 |
| gpu 10k sparse raster, 30 s, split | 16.67 ms / 0.0 % | 1.213: clear 0.282, behaviour 0.113, grid 0.196, contacts 0.313, finish 0.068, pheromones 0.753 | 5.63 ms | 1,600 |

- Safari exposes `float32-blendable` (raster target `Rg32Float`); WebKit runs both deposit variants; 10k sparse and dense hold 60 fps with pheromones on the GPU. Raster pheromone stage 0.75 ms vs atomic 0.09 ms.
- Open (for M5, resolved in M5 — sampling artefact, see the M5 section): the Safari 60-s sparse atomic run averaged 2,164 pairs/step vs 5,548 for raster and ~5,590 natively, but only 2,092 of 3,601 steps had a stats readback. The 30-s split runs agree (1,598 vs 1,600), so the atomic path works in Safari; assumption: missing late samples biased the mean low. Re-run in M5 and compare sampled-step counts.
- Artefact size (M4, local `trunk build --release`, wasm-opt -Oz): wasm 624,317 B raw / 242,736 B gzip -9 (M3: 607,195 / 237,437); JS 99,925 B / 16,383 B gzip.
- Deposit default: **atomic** (cheaper everywhere measured, exact to 6e-8, no `float32-blendable` dependency, one compute pass; D30). Raster stays selectable (`deposit=raster`, key D).

## Q6 — Developer experience, WGSL vs Rust (M4): **answered (qualitative) — porting the behaviour was mechanical and correct first time thanks to the CPU reference and the headless diff harness; the pain is in plumbing (layouts, limits, struct mirroring) and in the absence of debugging tools, not in writing the logic**

Notes kept during M4 (one agent session; what actually happened):

- **Logic port:** the behaviour + field kernels (~200 lines of WGSL) are a line-by-line translation of `antsim::cpu` (~90 lines of Rust for the same parts). No logic bug was found by the validation harness: GPU = CPU to 1e-5 after 10 steps on the first run.
- **What broke:** (1) a runtime validation error — a placeholder buffer of 4 bytes bound to an `array<vec2<u32>>` (needs 8); wgpu's message named the binding exactly. (2) Raster-mode timestamps partly stale headless on Metal (`LESSONS.md` L25). Both were plumbing, not behaviour.
- **Parallel semantics forced a model change:** the CPU deposited in place while looping, so later ants sensed earlier ants' deposits in the same step; a parallel GPU step cannot reproduce that. The reference was changed to double-buffered deposits (D29). Expect this for any sequential-update logic: design the model for parallel updates from the start, then write it in Rust first.
- **Plumbing cost:** 4 bind group layouts, 2 pipeline-layout variants, per-kernel binding lists, and a hand-kept mirror of a 192-byte uniform struct in Rust and WGSL (no compile-time check; a field order mistake would silently read wrong values). The 8-storage-buffers-per-stage default limit dictated how buffers were split across bind groups.
- **No module system:** shared WGSL code is shared by string concatenation (`common.wgsl` + `sim_common.wgsl` + body); errors point at line numbers of the concatenated source.
- **No debugger / printf:** the only debugging tool was the headless CPU-vs-GPU diff (`--gpubench`: positions after steps 1/2/10, field sums and max cell diff). With it, a mismatch points to the stage; without it, debugging WGSL behaviour would mean reading back buffers by hand. **This harness is the main reason Option C was not painful.**
- **Language friction:** explicit `u32`/`i32`/`f32` casts everywhere; `select(false_value, true_value, cond)` argument order is easy to get backwards; `target` is reserved (M3, L22); atomics only on `u32`/`i32` (fixed point needed for float accumulation).
- **Iteration loop:** shaders are compiled at app start (~seconds), errors surface at runtime; natively `get_compilation_info` gives readable messages, in browsers wgpu reports only "parsing error" unless an error scope is used.
- **Verdict for the owner:** writing behaviour in WGSL is acceptable if (a) the behaviour is first written and tested in Rust, (b) a headless CPU-vs-GPU diff runs on every change, (c) the model is designed for parallel updates. Without (a) and (b) it would be much more painful.

## M5 — Final runs (reduced scope, owner decision 2026-12-06, D34)

Owner: "I don't want to block my PC for so long" — the full test matrix (handoff §6), the 10-minute sustained run, the 60/30 fps sweeps per browser, Firefox runs and the Q3 CPU re-measure were dropped. Kept: three 60-s runs in Safari, GPU backend; scenario chosen by the owner: sparse (foraging, the realistic case).

### Safari (agent-run, 2026-12-06, machine idle per owner — load average 2.1 at start, 1.8 at end; local `trunk serve --release`, `?report=8081&ants=N&backend=gpu&scenario=sparse&measure=60`, speed 1)

Safari 27.2 (WebKit 605.1.15), canvas 2648x1742 px, `float32-blendable` true. Defaults: 3 iterations, omega 1.5, grid sort, deposit atomic. Each run starts from the initial layout.

| Run | Frame interval mean / p99 / max / dropped (>25 ms) | GPU sim pass mean (p95) | GPU render mean (p95) | Pairs/step, overlap mean / max | Max cell / overflow | Sampled steps |
|---|---|---|---|---|---|---|
| gpu 10k sparse, 60 s | 16.67 / 18 / 29 ms / 0.1 % — **holds 60 fps** | 0.368 (0.584) ms | 3.93 (8.21) ms | 5,420, 0.0263 / 0.399 | 5 / 0 | 3,599 of 3,600 |
| gpu 20k sparse, 60 s | 16.67 / 18 / 21 ms / 0.0 % — **holds 60 fps** | 1.046 (2.713) ms | 8.92 (12.27) ms | 7,467, 0.0231 / 0.403 | 6 / 0 | 3,367 |
| gpu 50k sparse, 60 s | 16.67 / 18 / 34 ms / 0.0 % — **holds 60 fps** | 1.419 (2.353) ms | 10.82 (11.98) ms | 9,861, 0.0222 / 0.418 | 6 / 0 | 3,437 |

- All three hold 60 fps for 60 s. Simulation cost stays small (≤ 1.4 ms mean at 50k); the GPU render pass grows with ant count and is the main cost at 50k (~12 ms of GPU work per 16.7 ms frame). Safari's 60-fps sweep in M3 (gpu dense, short probes) found 103,700 ants, consistent with this.
- **Q5 open point resolved:** the 10k sparse atomic run now has 3,599 of 3,600 steps sampled and 5,420 pairs/step, matching the M4 raster run (5,548) and native (~5,590). The M4 value (2,164 with 2,092 sampled steps) was a sampling artefact, not an atomic-path problem.
- Not measured in M5: Firefox, CPU backend, dense, 1k / 100k, 10-minute run, sweeps.

### Artefact size and load time

- Local `trunk build --release` (M5 `main`, wasm-opt -Oz): wasm 653,649 B raw / 255,584 B gzip -9; JS 102,162 B / 16,655 B gzip.
- Download from GitHub Pages (curl from the dev machine, 3 samples each, cache-busting query, 2026-12-06; network transfer only, not time to first frame): index 4,961 B in 0.06–0.18 s; JS 17,323 B (compressed) in 0.06–0.52 s; wasm 258,439 B (compressed) in 0.13–0.52 s. The whole app is ~280 KB on the wire and downloads in well under a second on this connection. Time to first frame in a browser was not measured.

## Deviations from the handoff

- 2026-12-06 (M5, owner decision): test matrix reduced to three 60-s Safari runs (gpu sparse 10k / 20k / 50k); no 10-minute thermal run, no Firefox, no CPU re-measure, no sweeps (`DECISIONS.md` D34). The Go rule is therefore verified for 60-s runs only.

- 2026-12-05 (M3, owner decision): Option B was evaluated through its readback round trip only, not with a full hybrid backend (`DECISIONS.md` D22).
- 2026-12-05 (M3): the GPU grid uses an exact counting sort by default instead of the handoff's suggested 8-slot bins, because bins overflow massively in the dense scenario (`DECISIONS.md` D24); bins remain selectable.
- 2026-12-05 (M3): the GPU backend has no pheromones yet (M4), so only dense is a like-for-like CPU vs GPU comparison. (Resolved in M4: both scenarios are like-for-like.)
- 2026-12-05 (M4): the CPU reference model changed — ants sense the previous step's field and deposits are applied after the step (double-buffered), instead of in-place deposits during the behaviour loop (`DECISIONS.md` D29). Needed so CPU and GPU (parallel) run the same model. M2 CPU timings were taken with the old variant (behaviour stage slightly different work).
- 2026-12-05 (M4): both deposit variants of handoff §5 were built; the default is the atomic one (b), not raster (a), because raster costs more everywhere measured (`DECISIONS.md` D30).
- 2026-12-05 (M4, owner decision): Chrome removed from the test matrix; the Go rule's "Safari and Chrome" becomes Safari and Firefox (`DECISIONS.md` D32). M4 browser runs limited to Safari (owner: browser performance belongs to M5).

- 2026-12-05 (M1, owner decision): the Go-rule wording "p95 frame time <= 16.7 ms" is replaced by "mean interval <= 1.05 x period and <= 1 % intervals > 1.5 x period", reported at both 60 fps and 30 fps (30 fps acceptable at full load). Reason: frame-interval p95 is ~17.7 ms natively even with 1,000 ants because of callback scheduling jitter, so a p95 rule cannot distinguish load. See `DECISIONS.md` D12, `LESSONS.md` L6.
- 2026-12-05 (M2): Q3 measured under machine load at the owner's request (other agents running); flagged as provisional, to be re-measured in M5 on an idle machine.
- 2026-12-05 (M2): Q3 "single-threaded WASM" is measured headless in V8 (Node WASI) plus in-app natively; browser runs are pending (see Q3).
- 2026-12-05: knowledge-capture files (handoff §11) live in the repo root: `LESSONS.md`, `DECISIONS.md`, `CARRY_OVER.md`, `CLAUDE.next.md`.

## Surprises / browser-specific problems

- Headless Firefox 161 on macOS returns `null` from `canvas.getContext('webgpu')` even with `gfx.webgpu.ignore-blocklist`, while headed Firefox works. Automated headless browser testing of WebGPU is not usable on this machine; verification is manual.
- GitHub setup pitfall: the first pushed branch becomes the default branch, and the auto-created `github-pages` environment restricts deploys to it. Fix: set default branch to `main` and allow `main` in the environment's deployment-branch rule.
