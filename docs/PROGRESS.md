# Progress

Single source of truth for cross-session continuity. Read this first at the start of every session; keep it updated during the session. Written for Claude agents (Opus / Fable).

Background: architecture decided by the feasibility spike — see [`docs/spike/README.md`](spike/README.md) (Option C, all GPU; open risks listed there). Concept and fixed constraints: [`docs/spike/SPIKE_HANDOFF.md`](spike/SPIKE_HANDOFF.md) §1–§2.

## Current state

- **Current milestone:** P0 — product definition (not started).
- **Active branch:** none.
- **Next step:** start P0 in a NEW session (see below).

## Milestones

| # | Milestone | Status | Branch | Notes |
|---|-----------|--------|--------|-------|
| P0 | Product definition: write `docs/PRODUCT.md` and the milestone plan | todo | `feature/p0-product` | Interview the owner (AskUserQuestion), no code |
| … | Defined at the end of P0 | — | — | |

Status values: `todo`, `in-progress`, `blocked`, `done`.

### P0 plan (product definition)

Goal: a `docs/PRODUCT.md` that a fresh session can implement from, plus the milestone table above filled in (each milestone sized for one session, with acceptance criteria).

Topics to settle with the owner (product-level questions only; decide technical details yourself):
- What the user sees and can do (spike brief: pure observation, no gameplay — confirm or change; camera, time controls, placing food / obstacles, inspecting ants, settings).
- Colony scope for v1: one colony or several, nest / food / terrain, what ants do beyond foraging (castes, digging, fighting, life cycle).
- Scale and targets: ant count target (spike: 10k at 60 fps validated; 50k sparse holds 60 fps in Safari), devices (desktop browsers; phones yes/no), browsers (Chrome was dropped in the spike — confirm for the product).
- Visual style (low-poly 3D ants, ground look, pheromone overlay) and audio (yes/no).
- What "done" means for v1 and what is explicitly out of scope.
- How to handle the spike's open risks (thermal run, dense-crowd solver, rendering LOD, Firefox / phone checks): which go into early milestones.

First implementation milestone (expected, confirm in P0): workspace scaffold + Pages deploy + empty WebGPU frame, reusing the spike's validated infrastructure (`docs/spike/CARRY_OVER.md` "Reuse as is").

## Decisions log

<!-- Newest first. Format: YYYY-MM-DD — decision — rationale -->

- 2026-12-06 — Repo created with documents only (owner choice); spike code is ported milestone by milestone from `killkrt/antology_spike` @ `e6db9b2`.
- 2026-12-06 — Repo named `antology`, **private for now** (owner choice; GitHub Pages on a free account needs it public — make it public before the first deploy). The spike repo was renamed to `antology_spike` (owner choice).
- 2026-12-06 — Architecture: Option C (all GPU), from the spike recommendation.

## Open issues / blockers

- Repo is private: GitHub Pages will not deploy until the owner makes it public (ask the owner before the first deploy milestone).

- GitHub Pages for this repo: when the first workflow lands, set Pages source to "GitHub Actions" and allow `main` in the `github-pages` environment (spike `LESSONS.md` L2).

## Session log

<!-- Newest first. Format: YYYY-MM-DD — milestone — what changed, where it stopped, next step -->

- 2026-12-06 — setup — repo created (CLAUDE.md, README, PROGRESS, spike docs snapshot). Next: P0 in a new session.
