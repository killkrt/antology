# Spike knowledge (read-only copy)

Copied on 2026-12-06 from the feasibility spike repo `killkrt/antology_spike` (formerly `killkrt/antology`), commit `e6db9b2` on `main`. These files are a frozen snapshot: do not edit them here; record new findings in this project's own docs.

File paths inside these documents (`crates/spike/...`, `crates/antsim/...`, `tools/...`, `docs/PROGRESS.md`) refer to the spike repo, not to this one. To reuse spike code, read it from the spike repo at that commit.

| File | Content | Read when |
|---|---|---|
| `SPIKE_HANDOFF.md` | Original brief: concept (§1), fixed decisions (§2), questions, options A/B/C, decision rules | Starting product definition (concept and constraints) |
| `RESULTS.md` | Measurements per question and the final recommendation (Option C, all GPU) with open risks | Any architecture or performance question |
| `CARRY_OVER.md` | What to reuse as is, reuse as an idea, or discard; exact versions; benchmark scenarios | Before writing code that the spike already prototyped |
| `LESSONS.md` | Symptom → cause → fix entries (WebGPU, wgpu, WGSL, browsers, measurement) | Debugging, measuring |
| `DECISIONS.md` | Spike decisions with rationale (D1–D34) | When a choice seems arbitrary |

Open risks carried into this project (from `RESULTS.md`, Recommendation):
1. 10-minute sustained (thermal) run never done on the fanless MacBook Air.
2. Dense crowds of 50k+ keep compressing with the averaged Jacobi solver.
3. Rendering dominates the frame at ~50k ants (needs LOD / cheaper ants to go further).
4. Firefox not measured with GPU pheromones; Chrome only checked at M0; touch controls never tested on a real phone.
5. Behaviour rules and parameters are measurement placeholders, not product design.
