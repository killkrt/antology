# Antology — product definition (v1)

Written for Claude agents (Opus / Fable). Defines what v1 is: what the user sees and does, targets, scope, and the technical consequences that follow. Source: owner interview on 2026-12-06 (milestone P0). The owner's answers are marked **[owner]**; everything else was decided by the P0 agent as a sensible default and may be refined inside a milestone **without** asking the owner, unless it changes something marked **[owner]**.

Related documents:
- Milestone plan with scope and acceptance criteria: [`MILESTONES.md`](MILESTONES.md).
- Status and session continuity: [`PROGRESS.md`](PROGRESS.md).
- Architecture background and measurements: [`spike/README.md`](spike/README.md).

## 1. Summary

Antology is a browser sandbox in which the user watches ant colonies forage with pheromone trails and reshapes their world with "god" tools: sculpt the terrain, drop rocks and food, create colonies, change the ants' parameters, and observe what emerges. There are no goals, scores or win/lose states **[owner]**.

- Rendering is 3D (instanced low-poly ants on a sculptable terrain); the simulation is 2D on the ground plane, modulated by the terrain height.
- Static site on GitHub Pages; no server, no accounts.
- Delivered as **incremental public releases** **[owner]**: every milestone from M3 on leaves a working, richer site online.

## 2. Platforms and targets

| Topic | Decision |
|---|---|
| Desktop browser | **Chrome is the only guaranteed desktop browser** and the reference for every measurement **[owner]**. Safari (macOS) and Firefox are best effort: never blocked, not verified, bugs there do not block a milestone. |
| Mobile | **iPhone / iPad (Safari) and Android (Chrome) are guaranteed** **[owner]**. Real-device checks are done by the owner (the agent cannot run them). |
| Consequence | WebKit must work because of iPhone / iPad. Safari on macOS is the agent's cheap WebKit proxy: run a smoke check there whenever shaders, limits or input handling change in a way that could be engine-specific. |
| No WebGPU | Show a clear, friendly "your browser does not support WebGPU" page. No WebGL fallback. |
| UI language | English only **[owner]**. Prefer icons with short labels / tooltips. |
| Ant count, desktop | **10,000 ants total at 60 fps guaranteed**; user-adjustable up to **~50,000**, not guaranteed (the UI shows the frame rate; no automatic reduction) **[owner]**. Totals are across all colonies. |
| Ant count, mobile | Automatic lower defaults and caps per device class **[owner]**. Provisional, **unmeasured** numbers to validate in M13: phone default 2,000 / cap 5,000; tablet default 5,000 / cap 20,000. |
| Frame-rate criterion | "Holds 60 fps" = mean frame interval ≤ 17.5 ms and ≤ 1 % of intervals > 25 ms over a 60-s run (spike criterion, `spike/DECISIONS.md` D12). |
| Reference machine | MacBook Air M4, 24 GB, fanless: sustained performance matters. A 10-minute run is part of M12. |
| Colonies | 1 to **4** per scenario **[owner]**. |

Device classes (layout and defaults): **phone** = touch device whose shorter viewport side is < 600 CSS px; **tablet** = other touch devices; **desktop** = everything else.

## 3. The world

- **World**: a bounded square area. Size is chosen when a new scenario is created (small / medium / large; exact sizes fixed in M11, a single default size before that). Ants cannot leave it.
- **Terrain relief** **[owner]**: a height field the user sculpts (hills, hollows, ridges, trenches). Ants walk on the surface; they slow down uphill. Slopes steeper than a threshold cannot be crossed, so steep relief also works as a wall.
- **Rocks** **[owner]**: placeable solid obstacles in a few sizes. Ants cannot pass through them and steer around them.
- **Painted walls are not part of v1** **[owner]** (obstacles are steep terrain and rocks only).
- **Food**: finite piles the user drops with a brush. A pile visibly shrinks as ants carry it away and disappears when empty. A scenario setting "auto-refill food" (default off) restores piles over time so that an unattended scenario keeps running.
- **Nest**: one per colony, shown as a small mound with an entrance, in the colony colour. Foragers start from it and deliver food to it. The nest shows the amount of food collected (counter in the UI; optional visual stockpile).
- **Colonies** **[owner]**: up to 4, each with its own colour, nest, population and its own pair of pheromone trails. Colonies **ignore each other**: an ant neither senses nor follows another colony's trails, and there is no fighting. Ants of different colonies still collide physically and compete for the same food piles.

## 4. Ant behaviour

Foraging only, done well **[owner]**. No life cycle, queen, castes, fighting, predators or digging.

- States: *searching* (wanders, follows its colony's to-food trail, deposits to-home trail) and *carrying* (follows its colony's to-home trail, deposits to-food trail, visibly carries a food pellet). Switches on reaching food / its nest.
- Three-point pheromone sensing ahead (left / centre / right), random wander, evaporation and diffusion of trails (spike model, parameters to be tuned as product behaviour in M2).
- Ants never overlap (contact solver), avoid rocks and impassable slopes, and stay inside the world.
- **Population is fixed per colony and set by the user** (slider per colony); "adding / removing ants" means changing it. New ants appear at the nest; removed ants disappear.
- Behaviour must not make crowds compress (spike risk 2): an ant that is blocked stops pushing. The nest entrance and food piles are the dense spots that must look right.
- Traffic rules (M2, owner-approved 2026-12-06; they keep strict collisions and stop gridlock at 10k ants): an ant that delivers **goes inside the nest** (it is not on the surface: not drawn, no contacts) and walks out again after 1–3 s where the nest rim is free; a searching ant blocked for more than 1 s **turns back** and walks away for a few seconds; a searching ant held against its own nest goes back inside. The nest radius **grows with the colony population** (`max(authored, 0.1 * sqrt(population))`). Loaded ants are heavier: unloaded ants make way. Ants anticipate collisions and side-step (Weiss et al. 2017, as in Pezzza's video).
- Quality bar: within about one minute of simulated time on the default scenario, clear trails form between the nest and the food piles, and trails re-route when the user blocks them with a rock or a ridge.

## 5. What the user can do

Full "god" sandbox **[owner]**. Features and where they are available **[owner]: phones get the essential set; tablets and desktop get everything**.

| # | Feature | Description | Phone | Tablet / desktop |
|---|---|---|---|---|
| F1 | Camera | Orbit, pan, zoom over the world; never goes below the terrain. Desktop: wheel = zoom, right-drag = orbit, middle-drag or Shift+drag = pan (left button belongs to the active tool; with the navigate tool, left-drag = pan). Touch: two-finger drag = pan, pinch = zoom, twist = orbit; one finger = active tool (pan with the navigate tool). | yes | yes |
| F2 | Time control | Pause, 1×, 2×, 4×, 8× (several fixed steps per frame). If the device cannot keep the requested speed, the UI shows the speed actually reached. | yes | yes |
| F3 | Food tool | Drop food piles (brush), remove food. | yes | yes |
| F4 | Rock tool | Place rocks (3 sizes), remove rocks. | yes | yes |
| F5 | Follow an ant | Tap / click an ant: the camera follows it and a small card shows its colony and state. Tap elsewhere or press Esc to release. | yes | yes |
| F6 | Scenarios | Start a preset scenario, restore the last saved scenario, auto-resume on reopening (see §7). | yes (load only) | yes |
| F7 | Pheromone overlay | Toggle the trail overlay (per-colony colours); off / all colonies / one colony. | yes | yes |
| F8 | Statistics | Per colony: population, food collected. Global: ant count, frame rate. | compact | yes |
| F9 | Terrain sculpting | Raise, lower, smooth, flatten; brush size and strength. | no | yes |
| F10 | Colony management | Add a colony (place its nest), move a nest, remove a colony, set each colony's population. | no | yes |
| F11 | Behaviour parameters | Live sliders: ant speed, trail evaporation, trail diffusion, deposit strength, sensing distance and angle, wander randomness, auto-refill food. Global for all colonies in v1. "Reset to defaults" button. | no | yes |
| F12 | Scenario files | New scenario (world size), export to a file, import from a file. | no | yes |
| F13 | Audio | Ambient sound and small UI sounds, mute button (see §8). | yes | yes |
| F14 | Help | A short first-run hint overlay (controls for the current device) that can be reopened. | yes | yes |

**No undo in v1** **[owner]**: the escape hatches are "restore last saved scenario" and the presets.

On first load the site opens directly on a default preset scenario that is already running (one colony, a few food piles, gentle relief once M8 is done). No landing page, no menu before the simulation.

## 6. Visual style

Clean, stylised low-poly **[owner]**:
- Ants: simple, well-proportioned 3D ants with procedural leg animation, flat colour per colony, a visible pellet when carrying.
- Terrain: stylised ground with flat or gently shaded colours that read the relief (height / slope tint); no photographic textures.
- Rocks, nests and food piles: low-poly, same palette family.
- Pheromone trails: optional coloured overlay on the terrain (F7).
- Lighting: one directional light, simple shading. Shadow maps are optional polish (M15), not a requirement.
- Readability with thousands of ants takes priority over detail. Four colony colours must be distinguishable, including for colour-blind users (vary lightness, not only hue).

## 7. Persistence

**[owner]**: the **scenario** is saved, not the simulation instant.

- Scenario = world size, height field, rocks, food piles (with their authored amounts), nests / colonies with populations and colours, behaviour parameters, scenario settings. Per-ant state and pheromone fields are **not** saved; loading restarts the simulation on the scenario.
- Auto-save in the browser after every edit (debounced) and auto-resume on reopening the site.
- Export to / import from a single file (extension `.antology`), with a format version number; importing an unknown newer version fails with a clear message.
- Presets: a small set of built-in scenarios (at least: default, maze-like relief, multi-colony competition).
- UI preferences (mute, overlay mode, hint dismissed) are stored separately from the scenario.

## 8. Audio

Light ambience **[owner]**: a quiet ambient bed plus small sounds for user actions (placing, removing, sculpting, selecting). Mute button, state remembered. Audio starts only after the first user gesture (browser rule). No music.

## 9. Out of scope for v1

Life cycle, queen, castes, fighting, predators; underground view and tunnel digging; painted walls; water, weather, day / night; goals, scores, achievements; undo / redo; saving the exact simulation instant; sharing by link, cloud saves, accounts, multiplayer; UI languages other than English; guaranteed Firefox or desktop Safari support; WebGL fallback; WebAssembly threads; per-colony behaviour parameters.

## 10. Technical consequences (binding for implementers)

Decided in P0 from the product choices above and the project rules in `CLAUDE.md`. Details not listed here are decided inside each milestone.

- **T1 — Authored state lives on the CPU, simulated state on the GPU.** The CPU owns the authoritative scenario (height field, rocks, food piles as authored, nests, populations, parameters) and uploads changes to the GPU (CPU → GPU is cheap). Ant state, pheromone fields and remaining food live on the GPU. Saving serialises the CPU scenario only, so it never needs a readback.
- **T2 — Picking the ground never uses the GPU.** Tool positions come from a ray cast against the CPU copy of the height field.
- **T3 — Anything that needs GPU state on the CPU is asynchronous and tolerant of latency** (`map_async` with a buffer pool): statistics (F8), the followed ant's info card (F5), picking an ant by click. A few frames of delay are acceptable there.
- **T4 — Follow camera.** The camera target for a followed ant must not wait for a readback every frame. Either derive the camera target on the GPU (a small compute pass / vertex-stage read of the followed ant's slot), or drive the camera from asynchronous readbacks with smoothing. Decide and record in M7; the result must not stutter.
- **T5 — Obstacles and relief enter the simulation as fields.** Rocks and impassable slopes are presented to the ant kernels as CPU-rasterised grids (blocked mask and / or distance-like field, plus a slope / speed field) uploaded on edit. The simulation stays 2D. The Rust reference model implements every rule first (`CLAUDE.md` conventions), then the WGSL port, then the headless CPU-vs-GPU diff.
- **T6 — Multi-colony data layout from the start.** From M2 on, every ant carries a colony id and the pheromone field is indexed by `colony × 2` channels, even while only one colony exists. Keep each pipeline layout at ≤ 8 storage buffers per stage (pack channels into one buffer).
- **T7 — Variable population without CPU bookkeeping of ants.** Population changes are user edits (T1): the mechanism (per-colony slot ranges or alive flags with per-colony targets) is chosen in M2 so that M7 and M10 only add UI. Buffers are sized for the device-class cap.
- **T8 — UI is an HTML / CSS overlay above the canvas**, driven from Rust through `web-sys`; no JavaScript framework, no npm. All UI actions go through one platform-neutral command type so that the native build (developer tool only: fast iteration, headless benchmarks) can issue the same commands from the keyboard / CLI. Rationale: responsive and touch-friendly layouts for phone / tablet / desktop, accessibility, small wasm.
- **T9 — Storage.** Scenario auto-save in IndexedDB (a height field is too large for `localStorage`); small UI preferences in `localStorage`. Auto-save and file export share one versioned serialisation.
- **T10 — Audio is synthesised with the Web Audio API where possible** (noise-based ambience, short synthesised effects): no asset licensing, no download weight. Any audio file that is added must be CC0 and listed with its source in the repo.
- **T11 — Measurements run in Chrome desktop** (reference browser), using the spike's unattended tooling (`?report=PORT`, listener, batch script) adapted to Chrome. The rules in `CLAUDE.md` § "Measurements and on-screen runs" apply unchanged (ask first, machine idle, short runs, close tabs).
- **T12 — Mobile limits.** Query adapter limits at start-up; never assume desktop limits. The same WGSL must run in Chrome (Dawn), Safari / iOS (WebKit) and, best effort, Firefox.
- **T13 — Releases.** A release = the owner merges the milestone branch into `main`, which deploys to Pages. The repo must be public before the first deploy (M1).

## 11. Definition of done for v1

v1 is done when all of the following hold on the deployed Pages site:

1. Every feature F1–F14 works as described, with the phone / tablet / desktop availability of §5.
2. Chrome desktop on the reference machine holds 60 fps with 10,000 ants on the default scenario and on the multi-colony preset, including a 10-minute sustained run; 50,000 ants can be selected and the simulation stays correct (frame rate reported, not guaranteed).
3. The owner has confirmed on a real iPhone or iPad and on a real Android device: the site loads, touch controls work, the essential tool set works, and the default population holds a smooth frame rate.
4. A scenario survives closing and reopening the browser, and an exported file imports back identically.
5. The headless CPU-vs-GPU diff passes for every simulation rule, and both clippy targets are warning-free.
6. Browsers without WebGPU get the friendly message.

## 12. Open points and unmeasured assumptions

- Chrome was only verified at the spike's first milestone (trivial frame). All spike performance numbers are from Safari / Firefox / native. Chrome performance of the GPU kernels and of ant rendering is **unmeasured** until M4.
- Phone and tablet performance and touch input are **unmeasured**; the ant caps in §2 are placeholders until M13.
- Which real devices the owner will test on (iPhone / iPad model, Android model) is not recorded yet: ask at the start of M13.
- Spike open risks and where they are handled: dense-crowd compression → M2 (rule) and M4 (GPU check); rendering cost at 50k → M12; 10-minute thermal run → M12; Chrome / WebKit / phone checks → M4, M13.
- Slope rules (how much uphill slows an ant, the impassable threshold, whether trails are affected by relief) are product tuning to settle in M9.
