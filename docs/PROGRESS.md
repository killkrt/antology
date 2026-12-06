# Progress

Single source of truth for cross-session continuity. Read this first at the start of every session; keep it updated during the session. Written for Claude agents (Opus / Fable).

Documents to read at the start of a session:
- [`PRODUCT.md`](PRODUCT.md) — what v1 is (features F1–F14, targets, technical consequences T1–T13, definition of done).
- [`MILESTONES.md`](MILESTONES.md) — scope and acceptance criteria of every milestone; read the section of the current milestone.
- [`spike/README.md`](spike/README.md) — architecture background (Option C, all GPU) and where to find spike measurements, lessons and reusable code. Read spike files only where the milestone section points to them.

## Current state

- **Current milestone:** M2 — simulation reference model (CPU): **done** (not committed: the owner has not asked). Next milestone: M3.
- **Active branch:** `feature/m2-sim-reference` (from `main` @ `71fcfaf`).
- **Next step:** owner: ask the agent to commit M2 (branch `feature/m2-sim-reference`, nothing committed yet), then merge. Then M3 in a NEW session: read `MILESTONES.md` § M3 and "M2 result" below.

## Milestones

Scope and acceptance criteria: [`MILESTONES.md`](MILESTONES.md).

| # | Milestone | Status | Branch | Notes |
|---|-----------|--------|--------|-------|
| P0 | Product definition | done | `feature/p0-product` | `PRODUCT.md`, `MILESTONES.md` written from the owner interview |
| M1 | Scaffold and deploy | done | `feature/m1-scaffold` | Live on Pages; native, Chrome, Safari checked |
| M2 | Simulation reference model (CPU) | done | `feature/m2-sim-reference` | Uncommitted. Weiss et al. Algorithm 1 + 3 traffic rules; crowd 10k 4 % overlap, foraging 0.4 % |
| M3 | Rendering and first colony | todo | `feature/m3-render` | First release that shows ants |
| M4 | GPU simulation | todo | `feature/m4-gpu-sim` | First Chrome performance measurement |
| M5 | UI shell and basic tools | todo | `feature/m5-ui-tools` | |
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

- 2026-12-06 — M2 owner decision: **keep the three traffic rules** (ants go inside the nest 1–3 s and come out where the rim is free; a searching ant blocked > 1 s turns back for a few seconds; a searching ant held against its nest goes back in) over pass-through near nest / piles and over "video method only + lower density". Collisions stay strict between all ants on the surface. The owner's screenshot from Pezzza's video shows the tangential avoidance, which is implemented as drawn.
- 2026-12-06 — M2 agent decisions: paper values kept (blend 0.0385, 1 + 6 iterations, omega 1.2); horizon 1 s / range 6 / strength 0.3 (Pezzza: 2.5 s; 1 s is enough here and costs a quarter); carrier mass 3; no friction / XSPH / acceleration clamp; nest radius `max(authored, 0.1 sqrt(population))`; deposits per distance walked; heavy 10k crowd test kept out of the default test run (`#[ignore]`), a 2k version runs in CI.
- 2026-12-06 — M2 owner answer: step-time numbers of M2 are exploratory (machine not confirmed idle); no formal timing run.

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

## M2 result (2026-12-06)

What M2 delivered and measured. The "M2 handover" section below is session-1 background (paper / video notes).

### Delivered (uncommitted, branch `feature/m2-sim-reference`)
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

## M2 handover (session 1 → session 2, background)

Read this before touching `crates/antsim`. Written at the end of M2 session 1 (2026-12-06).

### Owner direction (2026-12-06)
- Traffic / collision model: **implement the Weiss et al. 2017 algorithm faithfully, as Pezzza did** (owner: "according to Pezzza, the paper's algorithm should solve exactly this problem"). Strict collisions between all ants (no deliberate pass-through), anticipatory avoidance with **tangential** correction, carrying ants heavier. Only if the faithful version still jams or compresses at 10k: report the numbers to the owner with options (pass-through of opposite states, carrier right of way, lower-density scenarios) before choosing.
- Sources: paper https://arxiv.org/abs/1802.02673 (HTML: https://arxiv.org/html/1802.02673v2; reference added by the owner in `MILESTONES.md` § M2). Pezzza's video "Solving my Simulator's Biggest Problem" https://www.youtube.com/watch?v=MD4hH1ObrYg (no public code). A local transcript copy is in `docs/PEZZZA Transcipt.md`, **git-ignored on the owner's request (third-party content): never commit it.**

### What the paper and the video say (the parts that matter)
- Algorithm 1 (per step): blended velocity `v_b = (1 - a) v + a v_pref` (a = 0.0385 in the paper); predict `x* = x + dt v_b`; one "stability" iteration of contacts applied to both x and x*; then N iterations (paper: 6) of contact + long-range + avoidance constraints on x* only (Jacobi, "delta averaging coefficient" 1.2); then `v = (x* - x) / dt`, XSPH smoothing, clamp speed / acceleration, `x = x*`. **The velocity comes from the actual displacement and adapts slowly**: this is what makes blocked agents stop pushing in the paper (the current antsim code instead recomputes full speed from the heading each step; see below).
- Long-range constraint: time to collision `tau = (b - sqrt(b^2 - a c)) / a` with `a = |x*_i - x*_j|^2 / dt^2`, `b = -(x_i - x_j).(x*_i - x*_j) / dt`, `c = |x_i - x_j|^2 - (r_i + r_j)^2`; keep 0 < tau < tau_0; `tau_hat = dt floor(tau / dt)`; positions just before (`x + tau_hat v`) and just after (`x + (tau_hat + dt) v`) impact; solve the overlap of the "after" positions as a contact; the resulting relative displacement d; stiffness `k exp(-tau_hat^2 / tau_0)`.
- Avoidance model (paper § 4.5) / Pezzza: keep only the **tangential** part of d (`d - (d.n) n`); the normal part makes oncoming agents brake instead of side-stepping (Pezzza tried both).
- Pezzza's additions: carrying ants are heavier, so unloaded ants take most of the correction and clear the way; **the nest grows with the population** to absorb arrivals / departures (otherwise massive bottlenecks at the nest — exactly what session 1 measured); horizon 2.5 s is enough (5 s was not needed); search radius = 2 x speed x horizon (relative speed), only grid cells in the field of view (ahead); update the long-range constraint for half the agents per tick with corrections x2; parallel detection. His demo runs ~1,200–6,000 ants with one large food source; the 20k figure was a performance test only.

### Current code (`crates/antsim`, uncommitted)
- `lib.rs` constants; `ant.rs` (`Ant`, 32 bytes: pos, heading, phase, timer, blocked, flags = alive / carrying / colony, slot_word); `rng.rs`; `params.rs` (`Params`: F11 fields + internal tuning, incl. `homing`, `look_*`, `carrier_mass`, `avoid_margin`, `blocked_turn_delay`); `scenario.rs` (authored `Scenario`, `ColonySpec`, `FoodSpec`, `food_radius`, default scenario: half 100, nest r 4 at origin, 4 piles x 4000 at 35–75 units); `field.rs` (planar `CHANNELS = 8`, fixed-point `u32` deposits, deposit → blur → evaporate, channel mask); `grid.rs` (counting sort, cell 0.6, `for_each_near`, `for_each_within`); `population.rs` (T7 control words: colony / alive / generation; lowest free slots; dirty range for upload); `stats.rs` (`measure_contacts[_filtered]`, `ContactStats`: pairs > 1e-4, deep > 5 % diameter); `sim.rs` (stages: spawn → behaviour → grid → Jacobi contacts → finish → field → food; `Sim::contact_stats()` skips pairs the rules let pass); `bin/simbench.rs` (SIMTRACE / SIMBENCH / WHERE diagnostics, many `--` overrides: `--nest --range --horizon --look --cmass --iters --omega --margin --deposit --turn-delay --homing --wander --evaporation --trail-decay --half --where=1`); `examples/snapshot.rs` (headless PPM pictures, `--view=cx,cy,half --deep`; convert with `sips -s format png`).
- **Temporary experiment switches read from environment variables in `sim.rs`** (must be removed / turned into fixed rules before committing; wasm32 has no env): `ROW` (carriers ignore searchers in velocity projection, default 0), `ONC` (do not yield to oncoming moving ants, default 1), `STEER` (heading turn away from blockers, default 1), `EXIT` (delivery heading: back / random / through), `ENTR` (deliver at the nest entrance 0.4 r instead of the rim), `MOUND` (no contacts on the own nest disc, default 0), `APPROACH` (opposite-state pass-through zone radius in nest radii, default 2.0 = `NEST_APPROACH`), `FOODM` (pass-through zone margin around piles, default 3.0; negative = off), `GRACE` (no contacts for N s after a state switch, default 0), `NHS` (searchers ignore trails within 2 nest radii, default 1), `PASSES` (velocity projection passes, default 3), `FOV` (anticipatory avoidance only for ants ahead, default 1), `OUT` (searchers on a trail drift away from the nest, default 1), `SOLID` (nests and non-empty piles are solid discs, pick-up / delivery on touching the rim, default 1).
- Behaviour rules worth keeping regardless of the collision model (all measured useful): carriers use **path integration** towards the nest (`homing`, the to-home channel saturates with 10k searchers and carries no direction); **proportional** three-point steering `max_turn (l - r) / (l + r)` (bang-bang steering follows noise); **solid nest and food piles** with pick-up / delivery at the rim (otherwise crowds converge on the centre and get trapped inside); fixed-point deposits; bigger nest for big colonies (Pezzza; session 1 used `--nest=10` for 10k).

### Measurements of session 1 (native, exploratory, machine load unknown; overlap numbers do not depend on timing)
- Crush stress test (10k ants walk to the nest centre forever, `scenario=crush`): with the velocity projection ("remove the velocity component into touching neighbours", 3 order-independent passes) mean overlap 0.2–0.5 % of the diameter, stable over 120 s; with the solid nest 0.03–0.1 %. Spike: ~20 %. **This part of the M2 acceptance is met by the projection rule.**
- Foraging at 10k, default scenario, 120 s (deliveries / mean overlap of colliding pairs at 120 s): strict collisions + projection, no priority: ~0 deliveries (gridlock at piles and nest); carriers with right of way + mass 3: 1,100–2,100 deliveries, 7–14 % overlap and growing; opposite states pass through + solid nest r 10: ~5,000 deliveries, 2–4 %; same + velocity-level anticipatory dodge (range 6, horizon 2.5 s, strength 0.3): ~10,000 deliveries, 9 %.
- CPU cost: anticipatory search over a 6-unit radius on the 0.6-unit grid makes behaviour ~39 ms / step at 10k (vs ~1.1 ms without): use a coarser second grid, the field-of-view cells and half the agents per tick, as Pezzza does.

### Next steps (session 2)
1. Rewrite the motion core as the paper's Algorithm 1: per-ant velocity state (the `Ant` record needs a velocity: grow to 40 bytes or drop `phase` / `blocked`; keep it a multiple of 8 and update the size assert), preferred velocity from the existing steering (heading x speed), blending, prediction, Jacobi constraint loop (short-range contact with masses, long-range constraint with tangential correction, solid discs, walls), velocity from displacement. Keep everything order-independent (sums) for the GPU port.
2. Nest radius grows with the colony population (rule to define, e.g. `max(4, k sqrt(population))`; ~10 at 10k).
3. Measure crush + foraging at 10k as above (`simbench --where=1`, `snapshot --deep`); if it jams or compresses, report to the owner with numbers before choosing a fallback.
4. Remove the env switches, keep the chosen rules as `Params` / constants, update the module docs in `sim.rs`.
5. Write the M2 acceptance tests (`MILESTONES.md` § M2): trail formation on a fixed seed, food depletion, pheromone conservation / decay (done in `field.rs`), grid (done), determinism, crowd test 10k / 60 s (mean overlap <= 5 % and no growth of pairs; mark heavy tests `#[cfg_attr(debug_assertions, ignore)]`), population respawn, colony isolation.
6. Port `tools/run_wasi.mjs` from the spike repo, record the 1k / 10k / 50k step times (ask the owner whether the machine is idle first), clippy both targets, update `CLAUDE.md` Commands (simbench, snapshot), commit only when the owner asks.

## Open issues / blockers

- `gh` is not authenticated on the agent machine: the agent cannot change repo settings; CI runs are readable through the Keychain git credential (read-only use, see decisions log).
- Browser limits differ (M1 status line): Chrome 4095 MiB storage binding / 10 storage buffers per stage, Safari 27.2 2047 MiB / 44, native Metal 4095 MiB / 29. Size ant and field buffers from the queried limits (T12), not from Chrome's.
- **Chrome performance is unmeasured.** The spike measured Safari, Firefox and native; Chrome was only checked with a trivial frame. First real Chrome numbers come in M4; if Chrome misses 10k at 60 fps there, stop and report before continuing.
- **The scope chosen by the owner is much larger than the spike brief** (full sandbox, sculptable relief, up to 4 colonies, mobile, audio, persistence): 15 implementation milestones. Any milestone that does not fit one session must be split (rule in `MILESTONES.md`).
- **Mobile is entirely unmeasured** (performance and touch). The ant caps in `PRODUCT.md` §2 are placeholders until M13. Which real devices the owner has is not recorded: ask at the start of M13.
- WebKit must keep working although desktop Safari is not guaranteed (iPhone / iPad are): run a Safari macOS smoke check when shaders, limits or input change (`PRODUCT.md` §2).

## Session log

<!-- Newest first. Format: YYYY-MM-DD — milestone — what changed, where it stopped, next step -->

- 2026-12-06 — M2 (session 2) — done. Algorithm 1 implemented; the faithful version gridlocks at 10k; three strict-collision traffic rules make it flow (owner-approved; numbers in "M2 result"); acceptance tests green in release, clippy clean on both targets, `CLAUDE.md` Commands updated. **Nothing committed** (commit only when the owner asks). Next: M3 in a new session.

- 2026-12-06 — M2 (session 1) — stopped on the owner's request to continue M2 in a NEW session (context too large). Branch `feature/m2-sim-reference`, **nothing committed** (all work is in the working tree; commit only when the owner asks). `cargo test --release -p antsim` passes (17 unit tests: rng, ant, scenario, field conservation / decay / order-independence, grid vs brute force, population); M2 acceptance tests not written yet; clippy not run. See "M2 handover" below for the full state.

- 2026-12-06 — M1 — done. Merged into `main` and deployed (workflow run green: build + deploy); `https://killkrt.github.io/antology/` checked in Chrome 158 (ground plane, status line, 60 fps). Known issues: none blocking; ground / clear colours are placeholders (art pass M15); the status line is placeholder UI (M5). Next: M2 in a new session.

- 2026-12-06 — M1 — scaffold written on `feature/m1-scaffold`; builds and lints clean on both targets; native, Chrome and Safari checks pass; "no WebGPU" message verified in headless Chrome. Branch pushed, CI green. Next: owner repo actions, merge, Pages check.

- 2026-12-06 — P0 — done on `feature/p0-product` (committed and merged into `main` on the owner's request; not pushed): owner interviewed in five rounds; wrote `docs/PRODUCT.md` and `docs/MILESTONES.md`; filled the milestone table; updated `CLAUDE.md` (product pointer, reference browser) and `README.md`. Next: M1 in a new session.
- 2026-12-06 — setup — repo created (CLAUDE.md, README, PROGRESS, spike docs snapshot). Next: P0 in a new session.
