# Ant Colony Sandbox — Feasibility Spike Handoff

Status: pre-project. Nothing is built yet. This document briefs a coding agent
(or a developer) on a short, throwaway spike whose only purpose is to produce
measurements and a go/no-go recommendation.

## 1. What we want to build (concept)

An observation sandbox in the browser: a colony of ants foraging for food using
pheromone trails, in the style of the ant simulations by the YouTube channel
"Pezzza's Work". The user watches; there is no gameplay.

Target, for the real project:

- Up to 10,000 animated ants on screen, 60 fps.
- 3D rendering (low-poly ants, orbit camera). The simulation itself is 2D on
  the ground plane.
- Ants physically collide with each other (no overlapping), using a
  Position-Based Dynamics crowd solver (see References).
- Rust compiled to WebAssembly, rendering and compute through WebGPU.
- Deployed as a static site on GitHub Pages.
- Reference machine: MacBook Air M4, 24 GB. It is fanless, so sustained
  performance matters, not just the first 30 seconds.

## 2. Decisions already taken (do not reopen in the spike)

| Decision | Reason |
|---|---|
| No WebAssembly threads | GitHub Pages cannot send the COOP/COEP headers that SharedArrayBuffer needs. The `coi-serviceworker` workaround exists but is a hack; it stays a last-resort fallback, not part of this spike. |
| Parallelism comes from the GPU (WebGPU compute shaders), not from CPU threads | Consequence of the row above. |
| Ants are instanced meshes, not SDF/raymarched | Raymarching cost grows with pixels x objects; instancing 10k small meshes is cheap. SDF may come back later for terrain only. |
| Leg animation is procedural in the vertex shader | No skeletons, no per-ant CPU animation work. |
| Simulation is 2D (x, z), rendering is 3D | Matches the pheromone-grid model and keeps the solver simple. |

## 3. Questions the spike must answer

Ordered by how much they can kill the idea.

1. **Deploy.** Does a Rust + wgpu WebAssembly app run from GitHub Pages, with
   no special headers, in Safari, Chrome and Firefox on macOS?
2. **Rendering.** Can we draw 10k instanced, animated low-poly ants in 3D at
   60 fps? How far does it go (50k, 100k)?
3. **Contacts on CPU.** How much time does a single-threaded WASM PBD contact
   solver with a uniform grid take per step at 1k / 10k / 50k ants?
4. **Contacts on GPU.** Same solver as WebGPU compute shaders: how much does
   it cost, and does it behave the same (stability, jitter in dense crowds)?
5. **Pheromones on GPU.** Can deposit, evaporation, diffusion and sensing all
   live on the GPU without reading data back to the CPU every frame?
6. **Developer experience.** How painful is it to write and debug ant
   behaviour in WGSL compared with plain Rust? (Qualitative, but report it.)

The key architectural choice that the answers feed:

- **Option A — CPU logic.** Simulation in Rust on one core, GPU only renders.
  Simplest to write and debug.
- **Option B — hybrid.** Behaviour in Rust, contacts in compute shaders.
  Needs data to cross the CPU/GPU boundary every frame; likely the worst of
  both, but measure before dismissing it.
- **Option C — all GPU.** Behaviour, contacts and pheromones in WGSL; the CPU
  only handles input and camera. Fastest, hardest to debug.

## 4. Scope of the spike

### In scope

- One Cargo workspace that builds both native (for fast iteration, wgpu on
  Metal) and `wasm32-unknown-unknown` (the real target).
- A procedurally generated low-poly ant mesh (three body segments, six legs,
  roughly 100–300 triangles). No asset pipeline.
- One instanced draw call for all ants; legs swing in the vertex shader from a
  per-instance phase driven by distance travelled.
- Flat ground plane that can display the pheromone field as an overlay.
- Simple orbit/zoom camera.
- Two interchangeable simulation backends behind one small trait: `CpuSim`
  and `GpuSim`. Switchable at runtime or by URL parameter.
- Minimal ant behaviour: wander with random steering, sense pheromone at
  three points ahead (left / centre / right), two pheromone channels
  (to-home, to-food), two states (searching, carrying), one nest and a few
  food sources as circles.
- Short-range contact constraint only (non-penetration between ant discs).
- An on-screen HUD with ant count, backend, frame-time percentiles and
  per-stage timings; controls to change ant count and scenario.
- GitHub Actions workflow that builds and publishes to GitHub Pages.

### Out of scope

Polish, art, sound, UI beyond the HUD, save/load, terrain height, digging,
obstacles, SDF rendering, multithreading, mobile, the long-range predictive
avoidance constraint of the paper (stretch goal only), any architecture meant
to survive the spike.

The code is disposable. The numbers and the written recommendation are the
deliverable. Keep the CPU/GPU backend seam clean because it is what makes the
comparison fair; do not invest in anything else.

## 5. Technical notes and suggested approach

These are starting points, not requirements. Verify API details against the
current docs: wgpu, WebGPU and browser support move quickly (wgpu was at v30
in mid-2026; use the latest stable release).

### Uniform grid on the GPU

- Cell size about one ant diameter, so occupancy per cell is physically
  bounded.
- Simplest workable scheme: fixed-capacity bins (for example 8 slots per
  cell) in a storage buffer, with an `atomic<u32>` counter per cell that
  agents increment to claim a slot. Count and report overflows; they should
  be zero or near zero.
- Alternative if bins misbehave: counting sort (count per cell, prefix sum,
  scatter). More passes, exact.

### PBD contact solve on the GPU

- Jacobi style: each ant reads neighbours from the 3x3 cells around it,
  accumulates position corrections, averages them (or applies a relaxation
  factor), and writes to a second buffer. Ping-pong the two buffers.
- 2–4 iterations per step is the expected range; make it a parameter and
  record the effect on jitter and cost.
- The CPU backend should use the same Jacobi scheme so results are
  comparable, even though Gauss-Seidel would converge faster on CPU.

### Pheromones on the GPU

- Field stored as a texture or storage buffer, two channels.
- Evaporation and diffusion are a plain per-cell pass.
- Deposit is a scatter write, and many ants can hit the same cell in the
  same frame. Two ways to make that safe: (a) render ants as points into the
  pheromone texture with additive blending, or (b) an `atomic<u32>` storage
  buffer with fixed-point values. Try (a) first.
- Sensing is three texture reads per ant.

### Randomness

Hash-based PRNG per ant per frame (PCG-style hash of ant index and frame
counter). No shared RNG state.

### Rendering reads the simulation directly

In the GPU backend the vertex shader reads ant position/heading from the same
storage buffer the compute passes write. No CPU readback in the frame loop.
HUD statistics that need GPU data must use occasional asynchronous readback,
never a blocking one.

### Build and deploy

- Use a standard Rust-to-web toolchain (Trunk or wasm-bindgen CLI; pick one
  and note why).
- GitHub Pages project sites are served under `/<repo-name>/`; set the public
  path accordingly or assets will 404.
- First milestone is deploying a trivial WebGPU frame, before anything else.

## 6. Measurements

### Test matrix

| Dimension | Values |
|---|---|
| Ant count | 1,000 / 10,000 / 50,000 / 100,000 |
| Backend | CPU, GPU |
| Scenario | Sparse (ants spread out), Dense (all ants converge on one point — worst case for contacts) |
| Runtime | Safari, Chrome, Firefox on macOS; native build as a reference |

Not every cell needs filling; 10k x dense x all browsers x both backends is
the mandatory core.

### What to record

- Frame time p50 / p95 / p99 over at least 60 seconds.
- CPU time per simulation step (CPU backend), split into grid build, contact
  solve, behaviour, pheromones.
- GPU pass timings via timestamp queries where the browser exposes them. Where
  it does not, use the fallback metric below.
- Fallback metric that always works: the largest ant count that still holds
  60 fps for each backend and browser.
- A 10-minute sustained run at 10k ants in the dense scenario, to catch
  thermal throttling on the fanless machine. Record frame time at the start
  and at the end.
- WASM binary size and cold load time from GitHub Pages.
- Grid bin overflow count and any visible instability.

### Proposed decision rules

These thresholds are proposals from the briefing; the project owner may
change them.

- **Go** if, at 10k ants in the dense scenario, p95 frame time stays at or
  under 16.7 ms in Safari and Chrome for the full 10-minute run, with at
  least one backend.
- **Choose Option A (CPU logic)** if the CPU backend meets the Go rule with
  the whole simulation step under about 4 ms. Simpler code wins when it is
  fast enough.
- **Choose Option C (all GPU)** if only the GPU backend meets the Go rule, or
  if the owner wants headroom well beyond 10k.
- **No-go / rethink** if neither backend meets it; report the bottleneck and
  what would have to change (fewer ants, simpler contacts, the
  service-worker thread hack, native-only).

## 7. Milestones

Each milestone answers one question on its own, so the spike can stop early.

| # | Milestone | Answers |
|---|---|---|
| M0 | Workspace scaffold, trivial WebGPU frame live on GitHub Pages in all three browsers | Q1 |
| M1 | Instanced animated ants with fake motion, HUD with frame timings, ant-count control | Q2 |
| M2 | CPU backend: grid, contacts, minimal behaviour, CPU-side pheromones | Q3 |
| M3 | GPU backend: grid and contacts in compute shaders, rendering reads the sim buffer | Q4 |
| M4 | GPU pheromones and behaviour in WGSL | Q5, Q6 |
| M5 | Run the test matrix, write `RESULTS.md` | Recommendation |

Stop and report after M0 and after M1 if either fails; nothing later makes
sense without them.

## 8. Deliverables

1. A public GitHub Pages URL running the spike.
2. `RESULTS.md` in the repo with: the filled test matrix, the 10-minute run,
   binary size and load time, the recommended option (A, B or C) with the
   reasoning, and a list of surprises and browser-specific problems.
3. A short list of what should be thrown away and what, if anything, is worth
   carrying into the real project.

## 9. Known risks to watch

- Browser differences in WebGPU limits and optional features (timestamp
  queries, storage buffer and texture limits). Query limits at startup and
  log them.
- Atomics in WGSL storage buffers behaving or performing differently across
  Safari, Chrome and Firefox.
- Jacobi PBD jitter when ants are tightly packed.
- Hidden CPU/GPU synchronisation points (buffer mapping, readback) that make
  the GPU backend look slower than it is.
- Measuring under vsync hides headroom; that is why the "largest count at
  60 fps" metric exists.
- Thermal throttling making a 30-second benchmark misleading.

## 10. Working rules for the agent

- Report measured numbers only. If something was not measured, say so; do not
  estimate and present it as a result.
- If a cause is unknown, say it is unknown and propose an experiment.
- Do not optimise before M5 unless a milestone cannot be completed otherwise;
  note every optimisation that was needed.
- Record any deviation from this document, with the reason, in `RESULTS.md`.
- Work one milestone at a time and stop for review at the end of each.

## 11. Knowledge capture (added while M1 was in progress)

This section extends the deliverables in section 8. It was added after work
started, so apply it from now on and backfill M0 and the M1 work done so far
from what you still have in context. Mark backfilled entries as such.

Keep these files in the repo root and update them at the end of every
milestone, not only at the end of the spike. Write them for a reader who has
never seen this repo.

### LESSONS.md
What went wrong or was surprising, and what fixed it. One entry per issue:
symptom, cause (or "unknown" plus what was tried), fix or workaround, and the
browser / OS / tool versions where it was seen. Include dead ends: approaches
that were tried and abandoned, with the reason.

### DECISIONS.md
One entry per technical choice made during the spike (ADR style): context,
options considered, choice, reason, and how confident the choice is
(measured / reasoned / guessed). Include choices made at M0, such as the
build tool and the deploy setup.

### CARRY_OVER.md
What the real project should reuse and what it should discard.
- Reuse as is: file paths of validated shaders, the GitHub Pages workflow,
  build configuration. Give exact versions of the Rust toolchain, wgpu and
  every other crate and tool that mattered.
- Reuse the idea, rewrite the code: list with a one-line reason each.
- Discard: list with a one-line reason each.
- The benchmark scenarios and how to run them, so the real project can use
  them as a performance regression check.

### CLAUDE.md (draft for the new repository)
A starting CLAUDE.md for the real project, not for this spike: build, run,
test and deploy commands; project conventions; and a "known pitfalls" list
distilled from LESSONS.md. Save it as CLAUDE.next.md so it does not affect
this repo.

### Rules
- Record only what actually happened or was measured. If something is an
  assumption, label it as an assumption.
- Do not rewrite history: append and correct, and keep superseded entries
  with a note saying what replaced them.
- At M5, review all four files against RESULTS.md and remove contradictions.

## References

- T. Weiss, A. Litteneker, C. Jiang, D. Terzopoulos, "Position-Based
  Multi-Agent Dynamics for Real-Time Crowd Simulation", Motion in Games 2017.
  https://www.math.ucla.edu/~cffjiang/research/crowd/weiss2017crowd.pdf
- T. Weiss, "Implementing Position-Based Real-Time Simulation of Large
  Crowds" (open-source CPU and GPU implementations).
  https://tomerwei.github.io/pdfs/aivr2019.pdf
- WebGPU implementation status across browsers.
  https://github.com/gpuweb/gpuweb/wiki/Implementation-Status
- GitHub Pages and COOP/COEP headers (community discussion).
  https://github.com/orgs/community/discussions/13309
- `coi-serviceworker` (fallback only).
  https://github.com/gzuidhof/coi-serviceworker
- Pezzza's Work, ant simulation videos on YouTube (behavioural reference).
