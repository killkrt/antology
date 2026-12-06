# Progress

Single source of truth for cross-session continuity. Read this first at the start of every session; keep it updated during the session. Written for Claude agents (Opus / Fable).

Documents to read at the start of a session:
- [`PRODUCT.md`](PRODUCT.md) — what v1 is (features F1–F14, targets, technical consequences T1–T13, definition of done).
- [`MILESTONES.md`](MILESTONES.md) — scope and acceptance criteria of every milestone; read the section of the current milestone.
- [`spike/README.md`](spike/README.md) — architecture background (Option C, all GPU) and where to find spike measurements, lessons and reusable code. Read spike files only where the milestone section points to them.

## Current state

- **Current milestone:** M1 — scaffold and deploy (in progress).
- **Active branch:** `feature/m1-scaffold`.
- **Done in M1:** workspace (`crates/antology` app, `crates/antsim` placeholder), platform module, ground plane + orbit camera + status line, `index.html` with the "no WebGPU" message, `Trunk.toml`, Pages workflow; native build, wasm release build (`trunk build`), unit tests and both clippy targets clean.
- **Checks done (2026-12-06, owner-approved, not timed):** native run (Metal, Apple M4) 60 fps; Chrome 158.0.8127.108 at `localhost:8080` 60 fps; Safari 27.2 smoke check 60 fps; headless Chrome 158: frame renders with the same colours as native; "no WebGPU" message shown both when `navigator.gpu` is missing (insecure origin via `--host-resolver-rules`) and when no adapter is available (`--disable-gpu --disable-software-rasterizer`). Limits seen: Chrome storage binding 4095 MiB, 10 storage buffers/stage; Safari 2047 MiB, 44/stage; native 4095 MiB, 29/stage.
- **CI verified (2026-12-06):** `feature/m1-scaffold` pushed; workflow `pages` run green (unit tests + Trunk release build), upload / deploy skipped on the feature branch as intended.
- **Next step (M1 remainder):** owner makes the repo public, sets Pages source "GitHub Actions" and allows `main` in the `github-pages` environment, then merges `feature/m1-scaffold` into `main`; the agent then checks the deploy run and the Pages URL `https://killkrt.github.io/antology/` in Chrome (ask before the on-screen run) and marks M1 done.

## Milestones

Scope and acceptance criteria: [`MILESTONES.md`](MILESTONES.md).

| # | Milestone | Status | Branch | Notes |
|---|-----------|--------|--------|-------|
| P0 | Product definition | done | `feature/p0-product` | `PRODUCT.md`, `MILESTONES.md` written from the owner interview |
| M1 | Scaffold and deploy | in-progress | `feature/m1-scaffold` | Needs the repo public + Pages settings (owner, before the merge) |
| M2 | Simulation reference model (CPU) | todo | `feature/m2-sim-reference` | Solves the crowd-compression risk |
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

## Open issues / blockers

- **M1 needs three owner actions before the merge** (owner agreed): make the repo public (Pages on a free account will not deploy otherwise); set Pages source to "GitHub Actions"; allow `main` in the `github-pages` environment (spike `LESSONS.md` L2). `gh` is not authenticated on the agent machine: the agent cannot change repo settings (CI runs are readable, see decisions log).
- **Chrome performance is unmeasured.** The spike measured Safari, Firefox and native; Chrome was only checked with a trivial frame. First real Chrome numbers come in M4; if Chrome misses 10k at 60 fps there, stop and report before continuing.
- **The scope chosen by the owner is much larger than the spike brief** (full sandbox, sculptable relief, up to 4 colonies, mobile, audio, persistence): 15 implementation milestones. Any milestone that does not fit one session must be split (rule in `MILESTONES.md`).
- **Mobile is entirely unmeasured** (performance and touch). The ant caps in `PRODUCT.md` §2 are placeholders until M13. Which real devices the owner has is not recorded: ask at the start of M13.
- WebKit must keep working although desktop Safari is not guaranteed (iPhone / iPad are): run a Safari macOS smoke check when shaders, limits or input change (`PRODUCT.md` §2).

## Session log

<!-- Newest first. Format: YYYY-MM-DD — milestone — what changed, where it stopped, next step -->

- 2026-12-06 — M1 — scaffold written on `feature/m1-scaffold`; builds and lints clean on both targets; native, Chrome and Safari checks pass; "no WebGPU" message verified in headless Chrome. Branch pushed, CI green. Next: owner repo actions, merge, Pages check.

- 2026-12-06 — P0 — done on `feature/p0-product` (committed and merged into `main` on the owner's request; not pushed): owner interviewed in five rounds; wrote `docs/PRODUCT.md` and `docs/MILESTONES.md`; filled the milestone table; updated `CLAUDE.md` (product pointer, reference browser) and `README.md`. Next: M1 in a new session.
- 2026-12-06 — setup — repo created (CLAUDE.md, README, PROGRESS, spike docs snapshot). Next: P0 in a new session.
