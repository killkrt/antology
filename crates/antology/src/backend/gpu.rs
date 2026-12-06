//! GPU backend (M4): every stage of `antsim::Sim::step` as WGSL compute
//! kernels (`shaders/*.wgsl`, one thread per slot / cell / pile), writing the
//! same three render buffers as the CPU backend (ants, mound table, field) in
//! the same layouts. Nothing on the CPU needs the results: the renderer reads
//! the buffers directly, and the status line gets a small state copy back
//! through a non-blocking readback pool (`readback.rs`).
//!
//! One step, as dispatches in one compute pass (each dispatch sees the writes
//! of the previous one; all steps of a frame share the pass):
//!
//! | # | kernel | `antsim` |
//! |---|--------|----------|
//! | 1 | `spawn` | `Sim::spawn` (also clears the per-step counters) |
//! | 2 | grid build on `ants` (long-range grid, cell `LOOK_CELL`) | `look_grid.build` |
//! | 3 | `behaviour` → `next` (pos = x*), deposits, claims, deliveries | `Sim::behaviour` |
//! | 4 | grid build on `next` (contact grid, cell `CONTACT_CELL`) | `grid.build(&next)` |
//! | 5 | `contact_init`, (`contact_stability`, `stability_apply`) x stability, `contact_solve` x iterations | `Sim::contacts` |
//! | 6 | `finish` → `ants` (+ alive / on-surface / carrying counts) | `Sim::finish` |
//! | 7 | `field_apply`, `field_diffuse` (active channels only) | `Field::update` |
//! | 8 | `food` → piles, mound table, step counter | `Sim::update_food` |
//!
//! Food edits (`antsim::food`, the M5 brush) are queued by `edit_piles`,
//! written to a small buffer and applied by `food_edit` at the start of the
//! next submission, before its steps (also while paused). The CPU keeps the
//! authored amounts and centres exactly (`scenario.food`); the remaining
//! amounts live on the GPU, so `piles()` estimates them from the newest
//! state readback plus the edits submitted after it (replayed with
//! `antsim::food::apply_pile_edit`). Readbacks are tagged with the
//! submission serial for this.
//!
//! A grid build = `grid_clear`, `grid_count`, multi-level exclusive scan of
//! the cell counters (`scan.wgsl`), `grid_scatter` (exact counting sort).
//! On request (`request_overlap`) the frame's last step is followed by a
//! grid build on the final positions and the `measure` reduction: the same
//! overlap statistic as `antsim::measure_contacts`.
//!
//! The step counter, food piles, claims, deliveries and counters live in one
//! GPU buffer (`SimState`), because several steps per frame are encoded in
//! one submission: the uniform (`SimParams`) is written only when parameters
//! change and holds nothing that varies per step.
//!
//! Pipelines use automatic layouts (`layout: None`); each entry point's bind
//! group lists exactly the bindings it uses. Every layout stays within 8
//! storage buffers per stage (WebGPU default limit).

use antsim::food::{PileEdit, apply_pile_edit};
use antsim::population::Population;
use antsim::scenario::food_radius;
use antsim::sim::{CONTACT_CELL, FoodPile, LOOK_CELL, effective_nest, spawn_radius};
use antsim::{
    ANT_RADIUS, Ant, CHANNELS, CONTACT_DIST, Circle, FIELD_CELL, FieldLayout, FoodSpec, MAX_COLONIES, MAX_FOOD_PILES,
    SIM_DT, Scenario,
};
use bytemuck::{Pod, Zeroable};

use super::{GpuCtx, MOUND_COUNT, MOUND_FOOD, Mound, SceneBuffers, SimBackend, SimStats, WorldInfo};
use crate::readback::ReadbackPool;
use crate::shader;

const WG: u32 = 64;
const SCAN_BLOCK: u32 = 1024;
const MAX_GROUPS: u32 = 65_535;
const STATE_POOL: usize = 3;
/// Food edits applied per submission (more wait for the next frame).
pub const MAX_PILE_EDITS: usize = 128;

/// Mirrors `SimParams` in `shaders/sim_common.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct SimParams {
    pub capacity: u32,
    pub colonies: u32,
    pub piles: u32,
    pub seed: u32,
    pub crush: u32,
    pub look: u32,
    pub auto_refill: u32,
    pub field_cells: u32,
    pub field_w: u32,
    pub field_h: u32,
    pub field_cell: f32,
    pub half: f32,
    pub wall: f32,
    pub dt: f32,
    pub field_keep: f32,
    pub field_diffuse: f32,
    pub field_cap: f32,
    pub speed: f32,
    pub deposit: f32,
    pub sense_dist: f32,
    pub sense_angle: f32,
    pub wander: f32,
    pub turn_rate: f32,
    pub homing: f32,
    pub see_dist: f32,
    pub trail_decay: f32,
    pub sense_threshold: f32,
    pub blend: f32,
    pub look_range: f32,
    pub look_horizon: f32,
    pub look_strength: f32,
    pub give_up_after: f32,
    pub retreat_time: f32,
    pub carrier_mass: f32,
    pub omega: f32,
    pub refill_time: f32,
    pub contact_w: u32,
    pub contact_h: u32,
    pub contact_cell: f32,
    pub s_max: f32,
    pub look_w: u32,
    pub look_h: u32,
    pub look_cell: f32,
    pub _pad0: u32,
    pub nests: [[f32; 4]; MAX_COLONIES],
}

/// Mirrors `GridParams` in `shaders/sim_common.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct GridParams {
    pub w: u32,
    pub h: u32,
    pub cells: u32,
    pub capacity: u32,
    pub cell: f32,
    pub half: f32,
    pub _pad0: u32,
    pub _pad1: u32,
}

impl GridParams {
    /// Same geometry as `antsim::Grid::new`.
    fn new(half: f32, cell: f32, capacity: u32) -> Self {
        let side = ((2.0 * half / cell).ceil() as u32).max(1);
        Self { w: side, h: side, cells: side * side, capacity, cell, half, _pad0: 0, _pad1: 0 }
    }
}

/// Mirrors `Pile` in `shaders/sim_common.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct Pile {
    pub center: [f32; 2],
    pub radius: f32,
    pub remaining: u32,
    pub authored: u32,
    pub claims: u32,
    pub _pad: [u32; 2],
}

/// Mirrors `SimState` in `shaders/sim_common.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct SimState {
    pub step: u32,
    pub alive: u32,
    pub on_surface: u32,
    pub carrying: u32,
    pub delivered: [u32; MAX_COLONIES],
    pub ov_live: u32,
    pub ov_pairs: u32,
    pub ov_deep: u32,
    pub ov_sum_lo: u32,
    pub ov_sum_hi: u32,
    pub ov_max: u32,
    pub ov_step: u32,
    pub _pad0: u32,
    pub piles: [Pile; MAX_FOOD_PILES],
}

/// Mirrors `PileEdit` in `shaders/sim_common.wgsl` (`antsim::PileEdit::encode`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct PileEditGpu {
    pub center: [f32; 2],
    pub slot: u32,
    pub op: u32,
    pub amount: u32,
    pub _pad0: u32,
}

/// Mirrors `PileEdits` in `shaders/sim_common.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct PileEdits {
    pub count: u32,
    pub _pad0: u32,
    pub items: [PileEditGpu; MAX_PILE_EDITS],
}

fn pile_from_gpu(p: &Pile) -> FoodPile {
    FoodPile { x: p.center[0], y: p.center[1], authored: p.authored, remaining: p.remaining }
}

/// Fixed-point scale of the overlap sum (`OVERLAP_FIX` in `sim_common.wgsl`).
const OVERLAP_FIX: f64 = 65_536.0;

impl SimState {
    pub fn delivered_total(&self) -> u64 {
        self.delivered.iter().map(|&d| d as u64).sum()
    }

    pub fn food_remaining(&self, piles: usize) -> u64 {
        self.piles[..piles].iter().map(|p| p.remaining as u64).sum()
    }

    /// The last overlap measurement (`None` before the first one).
    pub fn overlap(&self) -> Option<antsim::ContactStats> {
        (self.ov_step > 0).then(|| {
            let sum = (((self.ov_sum_hi as u64) << 32) | self.ov_sum_lo as u64) as f64 / OVERLAP_FIX;
            antsim::ContactStats {
                live: self.ov_live,
                pairs: self.ov_pairs,
                deep_pairs: self.ov_deep,
                mean_overlap: if self.ov_pairs > 0 { (sum / self.ov_pairs as f64) as f32 } else { 0.0 },
                max_overlap: f32::from_bits(self.ov_max),
            }
        })
    }
}

/// (x, y) workgroups for `n` threads of a 1D problem (`flat_id` in WGSL).
fn groups(n: u32) -> (u32, u32) {
    let g = n.div_ceil(WG).max(1);
    let x = g.min(MAX_GROUPS);
    (x, g.div_ceil(x))
}

fn dispatch(pass: &mut wgpu::ComputePass<'_>, pipeline: &wgpu::ComputePipeline, bg: &wgpu::BindGroup, n: u32) {
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, bg, &[]);
    let (x, y) = groups(n);
    pass.dispatch_workgroups(x, y, 1);
}

/// One level of the multi-level scan. Automatic layouts are exclusive to
/// their pipeline, so each kernel gets its own bind group.
struct ScanLevel {
    scan_bg: wgpu::BindGroup,
    add_bg: wgpu::BindGroup,
    blocks: u32,
}

/// One counting-sort grid: its buffers and the bind groups that do not
/// depend on the source of the positions.
struct Grid {
    geom: GridParams,
    start: wgpu::Buffer,
    sorted: wgpu::Buffer,
    clear_bg: wgpu::BindGroup,
    scatter_bg: wgpu::BindGroup,
    scan: Vec<ScanLevel>,
}

struct Pipelines {
    grid_clear: wgpu::ComputePipeline,
    grid_count: wgpu::ComputePipeline,
    grid_scatter: wgpu::ComputePipeline,
    scan_blocks: wgpu::ComputePipeline,
    add_sums: wgpu::ComputePipeline,
    spawn: wgpu::ComputePipeline,
    behaviour: wgpu::ComputePipeline,
    contact_init: wgpu::ComputePipeline,
    contact_stability: wgpu::ComputePipeline,
    stability_apply: wgpu::ComputePipeline,
    contact_solve: wgpu::ComputePipeline,
    finish: wgpu::ComputePipeline,
    measure_clear: wgpu::ComputePipeline,
    measure: wgpu::ComputePipeline,
    field_apply: wgpu::ComputePipeline,
    field_diffuse: wgpu::ComputePipeline,
    food: wgpu::ComputePipeline,
    food_edit: wgpu::ComputePipeline,
}

struct BindGroups {
    spawn: wgpu::BindGroup,
    look_count: wgpu::BindGroup,
    behaviour: wgpu::BindGroup,
    contact_count: wgpu::BindGroup,
    contact_init: wgpu::BindGroup,
    stability: wgpu::BindGroup,
    stability_apply: wgpu::BindGroup,
    /// src = pos_a, dst = pos_b / src = pos_b, dst = pos_a.
    solve_ab: wgpu::BindGroup,
    solve_ba: wgpu::BindGroup,
    /// Final positions in pos_a (even iteration count) / pos_b (odd).
    finish_a: wgpu::BindGroup,
    finish_b: wgpu::BindGroup,
    measure_count: wgpu::BindGroup,
    measure_clear: wgpu::BindGroup,
    measure: wgpu::BindGroup,
    field_apply: wgpu::BindGroup,
    field_diffuse: wgpu::BindGroup,
    food: wgpu::BindGroup,
    food_edit: wgpu::BindGroup,
}

pub struct GpuBackend {
    scenario: Scenario,
    /// CPU-owned slot control words (T7); M7 edits them (`set_population`)
    /// and uploads the dirty range to `control`.
    #[allow(dead_code)]
    population: Population,
    nests: [Circle; MAX_COLONIES],
    spawn_radius: [f32; MAX_COLONIES],
    capacity: u32,
    layout: FieldLayout,
    crush: bool,
    params_dirty: bool,
    params_buf: wgpu::Buffer,
    ants: wgpu::Buffer,
    field: wgpu::Buffer,
    mounds: wgpu::Buffer,
    state: wgpu::Buffer,
    look: Grid,
    contact: Grid,
    pipes: Pipelines,
    bgs: BindGroups,
    /// Every other buffer, kept alive for the bind groups (the WebGPU
    /// backend destroys a buffer when its handle is dropped).
    _keep: Vec<wgpu::Buffer>,
    /// Steps encoded so far.
    steps: u32,
    overlap_requested: bool,
    pool: ReadbackPool,
    latest: Option<SimState>,
    edits: wgpu::Buffer,
    /// Food edits not yet encoded (applied at the next submission).
    edit_queue: Vec<(usize, PileEdit)>,
    /// Food edits submitted but not yet visible in a readback: (submission
    /// serial, slot, edit).
    pending: Vec<(u64, usize, PileEdit)>,
    /// Submissions encoded so far (readback tag).
    submissions: u64,
    /// Piles as of submission `base_tag` (newest readback, or the scenario).
    base_piles: [FoodPile; MAX_FOOD_PILES],
    base_tag: u64,
}

fn buffer(device: &wgpu::Device, label: &str, size: u64, usage: wgpu::BufferUsages) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        // Bindings of `array<T>` need at least one element (spike LESSONS).
        size: size.max(16),
        usage,
        mapped_at_creation: false,
    })
}

fn bind(
    device: &wgpu::Device,
    label: &str,
    pipeline: &wgpu::ComputePipeline,
    entries: &[(u32, &wgpu::Buffer)],
) -> wgpu::BindGroup {
    let entries: Vec<wgpu::BindGroupEntry> = entries
        .iter()
        .map(|&(binding, buf)| wgpu::BindGroupEntry { binding, resource: buf.as_entire_binding() })
        .collect();
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &entries,
    })
}

impl GpuBackend {
    /// Build the backend for `scenario` (capacity = its total population).
    /// Async: shader modules are checked through error scopes.
    pub async fn new(device: &wgpu::Device, queue: &wgpu::Queue, scenario: Scenario) -> Result<Self, String> {
        scenario.validate()?;
        let capacity = scenario.total_population().max(1);
        let layout = FieldLayout::new(scenario.half, FIELD_CELL);
        let field_bytes = (layout.cells() * CHANNELS * 4) as u64;
        let limits = device.limits();
        let max_binding = limits.max_storage_buffer_binding_size.min(limits.max_buffer_size);
        let ant_bytes = capacity as u64 * size_of::<Ant>() as u64;
        if ant_bytes.max(field_bytes) > max_binding {
            return Err(format!(
                "{capacity} ants / field {}x{} need {} MiB buffers; this device allows {} MiB",
                layout.w,
                layout.h,
                ant_bytes.max(field_bytes) >> 20,
                max_binding >> 20
            ));
        }

        // --- Shaders and pipelines (one error scope for everything).
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let mut modules = Vec::new();
        for (label, body) in shader::SIM_MODULES {
            modules.push(shader::create_module(device, label, body).await?);
        }
        let module = |label: &str| &modules[shader::SIM_MODULES.iter().position(|(l, _)| *l == label).expect("module")];
        let pipe = |label: &str, entry: &str| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: None,
                module: module(label),
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let pipes = Pipelines {
            grid_clear: pipe("grid", "grid_clear"),
            grid_count: pipe("grid", "grid_count"),
            grid_scatter: pipe("grid", "grid_scatter"),
            scan_blocks: pipe("scan", "scan_blocks"),
            add_sums: pipe("scan", "add_sums"),
            spawn: pipe("spawn", "spawn"),
            behaviour: pipe("behaviour", "behaviour"),
            contact_init: pipe("contacts", "contact_init"),
            contact_stability: pipe("contacts", "contact_stability"),
            stability_apply: pipe("contacts", "stability_apply"),
            contact_solve: pipe("contacts", "contact_solve"),
            finish: pipe("finish", "finish"),
            measure_clear: pipe("finish", "measure_clear"),
            measure: pipe("finish", "measure"),
            field_apply: pipe("field", "field_apply"),
            field_diffuse: pipe("field", "field_diffuse"),
            food: pipe("food", "food"),
            food_edit: pipe("food", "food_edit"),
        };

        // --- Buffers (zero-initialised: every slot starts dead, like antsim).
        use wgpu::BufferUsages as U;
        let st = U::STORAGE;
        let cap = capacity as u64;
        let params_buf = buffer(device, "sim params", size_of::<SimParams>() as u64, U::UNIFORM | U::COPY_DST);
        let control = buffer(device, "control words", cap * 4, st | U::COPY_DST);
        let ants = buffer(device, "ants (gpu)", ant_bytes, st | U::COPY_DST | U::COPY_SRC);
        let next = buffer(device, "next ants", ant_bytes, st | U::COPY_SRC);
        let cur = buffer(device, "current positions", cap * 8, st);
        let pos_a = buffer(device, "predicted positions A", cap * 8, st);
        let pos_b = buffer(device, "predicted positions B", cap * 8, st);
        let field = buffer(device, "field (gpu)", field_bytes, st | U::COPY_DST | U::COPY_SRC);
        let field_tmp = buffer(device, "field tmp", field_bytes, st);
        let deposit = buffer(device, "deposits", field_bytes, st | U::COPY_DST);
        let mounds = buffer(device, "mounds (gpu)", (MOUND_COUNT * size_of::<Mound>()) as u64, st | U::COPY_DST);
        let state = buffer(device, "sim state", size_of::<SimState>() as u64, st | U::COPY_DST | U::COPY_SRC);
        let edits = buffer(device, "food edits", size_of::<PileEdits>() as u64, st | U::COPY_DST);
        let ant_cell = buffer(device, "ant cell", cap * 4, st);
        let ant_rank = buffer(device, "ant rank", cap * 4, st);

        let make_grid = |label: &str, geom: GridParams| {
            let params = buffer(device, label, size_of::<GridParams>() as u64, U::UNIFORM | U::COPY_DST);
            queue.write_buffer(&params, 0, bytemuck::bytes_of(&geom));
            let start = buffer(device, label, (geom.cells as u64 + 1) * 4, st);
            let sorted = buffer(device, label, cap * 4, st);
            let clear_bg = bind(device, label, &pipes.grid_clear, &[(0, &params), (2, &start)]);
            let scatter_bg = bind(
                device,
                label,
                &pipes.grid_scatter,
                &[(0, &params), (2, &start), (3, &sorted), (4, &ant_cell), (5, &ant_rank)],
            );
            // Multi-level scan over the cells + 1 counters.
            let mut keep = vec![params.clone()];
            let mut scan = Vec::new();
            let mut data = start.clone();
            let mut n = geom.cells + 1;
            loop {
                let blocks = n.div_ceil(SCAN_BLOCK);
                let sums = buffer(device, "scan sums", blocks as u64 * 4, st);
                let sp = buffer(device, "scan params", 16, U::UNIFORM | U::COPY_DST);
                queue.write_buffer(&sp, 0, bytemuck::cast_slice(&[n, 0u32, 0, 0]));
                let level = [(0, &sp), (1, &data), (2, &sums)];
                let scan_bg = bind(device, "scan blocks", &pipes.scan_blocks, &level);
                let add_bg = bind(device, "add sums", &pipes.add_sums, &level);
                scan.push(ScanLevel { scan_bg, add_bg, blocks });
                keep.extend([sums.clone(), sp]);
                if blocks <= 1 {
                    break;
                }
                data = sums;
                n = blocks;
            }
            (Grid { geom, start, sorted, clear_bg, scatter_bg, scan }, params, keep)
        };
        let (look, look_params, mut keep) = make_grid("look grid", GridParams::new(scenario.half, LOOK_CELL, capacity));
        let (contact, contact_params, keep_contact) =
            make_grid("contact grid", GridParams::new(scenario.half, CONTACT_CELL, capacity));
        keep.extend(keep_contact);
        let count_bg = |label: &str, params: &wgpu::Buffer, src: &wgpu::Buffer, grid: &Grid| {
            bind(
                device,
                label,
                &pipes.grid_count,
                &[(0, params), (1, src), (2, &grid.start), (4, &ant_cell), (5, &ant_rank)],
            )
        };
        let p = &params_buf;
        let bgs = BindGroups {
            spawn: bind(device, "spawn", &pipes.spawn, &[(0, p), (1, &ants), (2, &control), (3, &state)]),
            look_count: count_bg("look count", &look_params, &ants, &look),
            behaviour: bind(
                device,
                "behaviour",
                &pipes.behaviour,
                &[
                    (0, p),
                    (1, &ants),
                    (2, &next),
                    (3, &field),
                    (4, &deposit),
                    (5, &look.start),
                    (6, &look.sorted),
                    (7, &state),
                ],
            ),
            contact_count: count_bg("contact count", &contact_params, &next, &contact),
            contact_init: bind(
                device,
                "contact init",
                &pipes.contact_init,
                &[(0, p), (1, &ants), (2, &next), (3, &cur), (4, &pos_a)],
            ),
            stability: bind(
                device,
                "stability",
                &pipes.contact_stability,
                &[(0, p), (2, &next), (5, &cur), (6, &pos_b), (7, &contact.start), (8, &contact.sorted), (9, &mounds)],
            ),
            stability_apply: bind(
                device,
                "stability apply",
                &pipes.stability_apply,
                &[(0, p), (3, &cur), (4, &pos_a), (5, &pos_b)],
            ),
            solve_ab: bind(
                device,
                "solve a->b",
                &pipes.contact_solve,
                &[
                    (0, p),
                    (2, &next),
                    (5, &pos_a),
                    (6, &pos_b),
                    (7, &contact.start),
                    (8, &contact.sorted),
                    (9, &mounds),
                ],
            ),
            solve_ba: bind(
                device,
                "solve b->a",
                &pipes.contact_solve,
                &[
                    (0, p),
                    (2, &next),
                    (5, &pos_b),
                    (6, &pos_a),
                    (7, &contact.start),
                    (8, &contact.sorted),
                    (9, &mounds),
                ],
            ),
            finish_a: bind(
                device,
                "finish a",
                &pipes.finish,
                &[(0, p), (1, &next), (2, &pos_a), (3, &cur), (4, &mounds), (5, &ants), (6, &state)],
            ),
            finish_b: bind(
                device,
                "finish b",
                &pipes.finish,
                &[(0, p), (1, &next), (2, &pos_b), (3, &cur), (4, &mounds), (5, &ants), (6, &state)],
            ),
            measure_count: count_bg("measure count", &contact_params, &ants, &contact),
            measure_clear: bind(device, "measure clear", &pipes.measure_clear, &[(6, &state)]),
            measure: bind(
                device,
                "measure",
                &pipes.measure,
                &[(0, p), (5, &ants), (6, &state), (7, &contact.start), (8, &contact.sorted)],
            ),
            field_apply: bind(
                device,
                "field apply",
                &pipes.field_apply,
                &[(0, p), (1, &field), (2, &field_tmp), (3, &deposit)],
            ),
            field_diffuse: bind(device, "field diffuse", &pipes.field_diffuse, &[(0, p), (1, &field), (2, &field_tmp)]),
            food: bind(device, "food", &pipes.food, &[(0, p), (1, &state), (2, &mounds)]),
            food_edit: bind(device, "food edit", &pipes.food_edit, &[(1, &state), (2, &mounds), (3, &edits)]),
        };
        if let Some(e) = scope.pop().await {
            return Err(format!("GPU simulation setup failed: {e}"));
        }
        keep.extend([cur, pos_a, pos_b, field_tmp, deposit, ant_cell, ant_rank, next, control.clone()]);

        // --- Authored state (T1): population control words, nests, piles.
        let mut population = Population::new(capacity as usize);
        for (c, spec) in scenario.colonies.iter().enumerate() {
            population.set(c, spec.population);
        }
        population.take_dirty();
        let mut nests = [Circle::default(); MAX_COLONIES];
        let mut radius = [0.0; MAX_COLONIES];
        for (c, spec) in scenario.colonies.iter().enumerate() {
            nests[c] = effective_nest(spec);
        }
        for (c, &k) in population.take_spawned().iter().enumerate() {
            if k > 0 {
                radius[c] = spawn_radius(nests[c], k);
            }
        }
        queue.write_buffer(&control, 0, bytemuck::cast_slice(population.control()));
        let mut table = [Mound::default(); MOUND_COUNT];
        for (c, n) in nests.iter().enumerate().take(scenario.colonies.len()) {
            table[c] = Mound { center: [n.x, n.y], radius: n.r, kind: c as u32 };
        }
        let mut sim_state = SimState::zeroed();
        for (k, f) in scenario.food.iter().enumerate() {
            let r = food_radius(f.amount);
            sim_state.piles[k] =
                Pile { center: [f.x, f.y], radius: r, remaining: f.amount, authored: f.amount, ..Default::default() };
            table[MAX_COLONIES + k] = Mound { center: [f.x, f.y], radius: r, kind: MOUND_FOOD };
        }
        queue.write_buffer(&mounds, 0, bytemuck::cast_slice(&table));
        queue.write_buffer(&state, 0, bytemuck::bytes_of(&sim_state));
        let mut base_piles = [FoodPile { x: 0.0, y: 0.0, authored: 0, remaining: 0 }; MAX_FOOD_PILES];
        for (b, p) in base_piles.iter_mut().zip(&sim_state.piles) {
            *b = pile_from_gpu(p);
        }

        let backend = Self {
            population,
            nests,
            spawn_radius: radius,
            capacity,
            layout,
            crush: false,
            params_dirty: true,
            params_buf,
            ants,
            field,
            mounds,
            state,
            look,
            contact,
            pipes,
            bgs,
            _keep: keep,
            steps: 0,
            overlap_requested: false,
            pool: ReadbackPool::new(device, "sim state readback", size_of::<SimState>() as u64, STATE_POOL),
            latest: None,
            edits,
            edit_queue: Vec::new(),
            pending: Vec::new(),
            submissions: 0,
            base_piles,
            base_tag: 0,
            scenario,
        };
        backend.upload_params(queue);
        Ok(backend)
    }

    pub fn sim_params(&self) -> SimParams {
        let p = &self.scenario.params;
        let dt = SIM_DT;
        let nest = |c: usize| {
            let n = self.nests[c];
            [n.x, n.y, n.r, self.spawn_radius[c]]
        };
        SimParams {
            capacity: self.capacity,
            colonies: self.scenario.colonies.len() as u32,
            piles: self.scenario.food.len() as u32,
            seed: self.scenario.seed,
            crush: self.crush as u32,
            look: (p.look_strength > 0.0 && p.look_horizon > 0.0 && p.look_range > CONTACT_DIST) as u32,
            auto_refill: p.auto_refill as u32,
            field_cells: self.layout.cells() as u32,
            field_w: self.layout.w,
            field_h: self.layout.h,
            field_cell: self.layout.cell,
            half: self.scenario.half,
            wall: self.scenario.half - ANT_RADIUS,
            dt,
            field_keep: (-p.evaporation * dt).exp(),
            field_diffuse: (p.diffusion * dt).clamp(0.0, 1.0),
            field_cap: p.field_cap,
            speed: p.speed,
            deposit: p.deposit,
            sense_dist: p.sense_dist,
            sense_angle: p.sense_angle,
            wander: p.wander,
            turn_rate: p.turn_rate,
            homing: p.homing,
            see_dist: p.see_dist,
            trail_decay: p.trail_decay,
            sense_threshold: p.sense_threshold,
            blend: p.blend,
            look_range: p.look_range,
            look_horizon: p.look_horizon,
            look_strength: p.look_strength,
            give_up_after: p.give_up_after,
            retreat_time: p.retreat_time,
            carrier_mass: p.carrier_mass,
            omega: p.omega,
            refill_time: p.refill_time,
            contact_w: self.contact.geom.w,
            contact_h: self.contact.geom.h,
            contact_cell: self.contact.geom.cell,
            s_max: p.speed * (1.0 + antsim::params::SPEED_SPREAD),
            look_w: self.look.geom.w,
            look_h: self.look.geom.h,
            look_cell: self.look.geom.cell,
            _pad0: 0,
            nests: [nest(0), nest(1), nest(2), nest(3)],
        }
    }

    fn upload_params(&self, queue: &wgpu::Queue) {
        queue.write_buffer(&self.params_buf, 0, bytemuck::bytes_of(&self.sim_params()));
    }

    fn encode_grid(&self, pass: &mut wgpu::ComputePass<'_>, grid: &Grid, count_bg: &wgpu::BindGroup) {
        dispatch(pass, &self.pipes.grid_clear, &grid.clear_bg, grid.geom.cells + 1);
        dispatch(pass, &self.pipes.grid_count, count_bg, self.capacity);
        pass.set_pipeline(&self.pipes.scan_blocks);
        for l in &grid.scan {
            pass.set_bind_group(0, &l.scan_bg, &[]);
            pass.dispatch_workgroups(l.blocks, 1, 1);
        }
        pass.set_pipeline(&self.pipes.add_sums);
        for l in grid.scan[..grid.scan.len() - 1].iter().rev() {
            pass.set_bind_group(0, &l.add_bg, &[]);
            pass.dispatch_workgroups(l.blocks, 1, 1);
        }
        dispatch(pass, &self.pipes.grid_scatter, &grid.scatter_bg, self.capacity);
    }

    fn encode_step(&self, pass: &mut wgpu::ComputePass<'_>) {
        let (pipes, bgs, n) = (&self.pipes, &self.bgs, self.capacity);
        let p = &self.scenario.params;
        dispatch(pass, &pipes.spawn, &bgs.spawn, n);
        self.encode_grid(pass, &self.look, &bgs.look_count);
        dispatch(pass, &pipes.behaviour, &bgs.behaviour, n);
        self.encode_grid(pass, &self.contact, &bgs.contact_count);
        dispatch(pass, &pipes.contact_init, &bgs.contact_init, n);
        for _ in 0..p.stability_iterations {
            dispatch(pass, &pipes.contact_stability, &bgs.stability, n);
            dispatch(pass, &pipes.stability_apply, &bgs.stability_apply, n);
        }
        for it in 0..p.iterations {
            dispatch(pass, &pipes.contact_solve, if it % 2 == 0 { &bgs.solve_ab } else { &bgs.solve_ba }, n);
        }
        let finish = if p.iterations.is_multiple_of(2) { &bgs.finish_a } else { &bgs.finish_b };
        dispatch(pass, &pipes.finish, finish, n);
        let active = (self.scenario.colonies.len() * antsim::CHANNELS_PER_COLONY * self.layout.cells()) as u32;
        dispatch(pass, &pipes.field_apply, &bgs.field_apply, active);
        dispatch(pass, &pipes.field_diffuse, &bgs.field_diffuse, active);
        dispatch(pass, &pipes.food, &bgs.food, MAX_FOOD_PILES as u32);
    }

    fn encode_measure(&self, pass: &mut wgpu::ComputePass<'_>) {
        self.encode_grid(pass, &self.contact, &self.bgs.measure_count);
        dispatch(pass, &self.pipes.measure_clear, &self.bgs.measure_clear, 1);
        dispatch(pass, &self.pipes.measure, &self.bgs.measure, self.capacity);
    }

    /// Encode `steps` steps (and the overlap measurement if requested) into
    /// `encoder`, with the frame's timestamp writes if given. Returns whether
    /// anything was encoded.
    pub fn encode(
        &mut self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        steps: u32,
        timestamps: Option<wgpu::ComputePassTimestampWrites<'_>>,
    ) -> bool {
        if self.params_dirty {
            self.upload_params(queue);
            self.params_dirty = false;
        }
        if steps == 0 && !self.overlap_requested && self.edit_queue.is_empty() {
            return false;
        }
        self.submissions += 1;
        let edits = self.edit_queue.len().min(MAX_PILE_EDITS);
        if edits > 0 {
            let mut buf = PileEdits::zeroed();
            buf.count = edits as u32;
            for ((slot, e), item) in self.edit_queue.drain(..edits).zip(buf.items.iter_mut()) {
                let (op, x, y, amount) = e.encode();
                *item = PileEditGpu { center: [x, y], slot: slot as u32, op, amount, _pad0: 0 };
                self.pending.push((self.submissions, slot, e));
            }
            queue.write_buffer(&self.edits, 0, bytemuck::bytes_of(&buf));
        }
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("simulation (gpu)"),
                timestamp_writes: if steps > 0 { timestamps } else { None },
            });
            if edits > 0 {
                pass.set_pipeline(&self.pipes.food_edit);
                pass.set_bind_group(0, &self.bgs.food_edit, &[]);
                pass.dispatch_workgroups(1, 1, 1);
            }
            for _ in 0..steps {
                self.encode_step(&mut pass);
            }
            if std::mem::take(&mut self.overlap_requested) {
                self.encode_measure(&mut pass);
            }
        }
        self.steps = self.steps.wrapping_add(steps);
        true
    }

    /// Blocking copy of the simulation state (ants, field, `SimState`) for
    /// the headless tools (`gpubench`, `shot`). Never call it in the frame loop.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn snapshot(&self, device: &wgpu::Device, queue: &wgpu::Queue) -> Snapshot {
        let read = |src: &wgpu::Buffer, size: u64| -> Vec<u8> {
            let dst = buffer(device, "snapshot", size, wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST);
            let mut encoder = device.create_command_encoder(&Default::default());
            encoder.copy_buffer_to_buffer(src, 0, &dst, 0, size);
            queue.submit([encoder.finish()]);
            dst.slice(..size).map_async(wgpu::MapMode::Read, |r| r.expect("map failed"));
            device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
            let v = dst.slice(..size).get_mapped_range().expect("mapped").to_vec();
            dst.unmap();
            v
        };
        let ant_bytes = read(&self.ants, self.capacity as u64 * size_of::<Ant>() as u64);
        let ants = ant_bytes.as_chunks::<{ size_of::<Ant>() }>().0.iter().map(|b| ant_from_bytes(b)).collect();
        let field_bytes = read(&self.field, (self.layout.cells() * CHANNELS * 4) as u64);
        let field = bytemuck::pod_collect_to_vec(&field_bytes);
        let state = bytemuck::pod_read_unaligned(&read(&self.state, size_of::<SimState>() as u64));
        Snapshot { ants, field, state }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl GpuBackend {
    /// Stress mode of the crowd test (`antsim::Sim::crush`; headless tools).
    pub fn set_crush(&mut self, crush: bool) {
        self.crush = crush;
        self.params_dirty = true;
    }

    /// Overwrite the simulated state with a CPU simulation's state (same
    /// scenario, between steps): ants, field, food piles, deliveries, step
    /// counter. Headless diff harness only (`gpubench`, re-synced steps).
    pub fn load(&mut self, queue: &wgpu::Queue, sim: &antsim::Sim) {
        queue.write_buffer(&self.ants, 0, antsim::ants_as_bytes(sim.ants()));
        queue.write_buffer(&self.field, 0, antsim::field::field_as_bytes(sim.field().values()));
        let mut state = SimState::zeroed();
        state.step = sim.steps();
        let mut table = [Mound::default(); MOUND_COUNT];
        for c in 0..self.scenario.colonies.len() {
            state.delivered[c] = sim.delivered(c) as u32;
            let n = sim.nest(c);
            table[c] = Mound { center: [n.x, n.y], radius: n.r, kind: c as u32 };
        }
        for (k, f) in sim.food().iter().enumerate() {
            let r = f.circle().r;
            state.piles[k] = Pile {
                center: [f.x, f.y],
                radius: r,
                remaining: f.remaining,
                authored: f.authored,
                ..Default::default()
            };
            table[MAX_COLONIES + k] = Mound { center: [f.x, f.y], radius: r, kind: MOUND_FOOD };
        }
        queue.write_buffer(&self.state, 0, bytemuck::bytes_of(&state));
        queue.write_buffer(&self.mounds, 0, bytemuck::cast_slice(&table));
        self.steps = sim.steps();
        self.scenario.food = sim.scenario().food.clone();
        self.params_dirty = true;
        self.edit_queue.clear();
        self.pending.clear();
        self.base_tag = self.submissions;
        for (b, p) in self.base_piles.iter_mut().zip(&state.piles) {
            *b = pile_from_gpu(p);
        }
    }
}

/// Decode one `antsim::Ant` record (40 bytes, ten little-endian words).
#[cfg(not(target_arch = "wasm32"))]
pub fn ant_from_bytes(b: &[u8]) -> Ant {
    let w = |k: usize| u32::from_le_bytes(b[k * 4..k * 4 + 4].try_into().expect("4 bytes"));
    let f = |k: usize| f32::from_bits(w(k));
    Ant {
        pos: [f(0), f(1)],
        vel: [f(2), f(3)],
        heading: f(4),
        phase: f(5),
        timer: f(6),
        blocked: f(7),
        flags: w(8),
        slot_word: w(9),
    }
}

/// Full simulation state copied back from the GPU (headless tools only).
#[cfg(not(target_arch = "wasm32"))]
pub struct Snapshot {
    pub ants: Vec<Ant>,
    /// All `CHANNELS` planes, `antsim::Field` layout.
    pub field: Vec<f32>,
    pub state: SimState,
}

impl SimBackend for GpuBackend {
    fn name(&self) -> &'static str {
        "gpu"
    }

    fn world(&self) -> WorldInfo {
        WorldInfo {
            half: self.scenario.half,
            capacity: self.capacity,
            colonies: self.scenario.colonies.len() as u32,
            field: self.layout,
        }
    }

    fn buffers(&self) -> SceneBuffers<'_> {
        SceneBuffers { ants: &self.ants, mounds: &self.mounds, field: &self.field }
    }

    fn step(&mut self, gpu: &GpuCtx, steps: u32) {
        let mut encoder =
            gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("simulation (gpu)") });
        let timestamps = if steps > 0 { gpu.timer.map(|t| t.sim_writes()) } else { None };
        if !self.encode(gpu.queue, &mut encoder, steps, timestamps) {
            return;
        }
        self.pool.encode_copy(&mut encoder, &self.state, self.submissions);
        gpu.queue.submit([encoder.finish()]);
        self.pool.after_submit();
    }

    fn prepare(&mut self, _gpu: &GpuCtx, _field: bool) {
        if let Some((tag, bytes)) = self.pool.take_latest() {
            let state: SimState = bytemuck::pod_read_unaligned(&bytes);
            if tag >= self.base_tag {
                self.base_tag = tag;
                for (b, p) in self.base_piles.iter_mut().zip(&state.piles) {
                    *b = pile_from_gpu(p);
                }
                self.pending.retain(|&(serial, _, _)| serial > tag);
            }
            self.latest = Some(state);
        }
    }

    fn scenario(&self) -> &Scenario {
        &self.scenario
    }

    fn piles(&self) -> Vec<FoodPile> {
        let mut piles = self.base_piles;
        let queued = self.edit_queue.iter().map(|&(k, e)| (k, e));
        for (k, e) in self.pending.iter().map(|&(_, k, e)| (k, e)).chain(queued) {
            apply_pile_edit(&mut piles[k], e);
        }
        piles[..self.scenario.food.len()].to_vec()
    }

    fn set_params(&mut self, params: antsim::Params) {
        self.scenario.params = params;
        self.params_dirty = true;
    }

    fn edit_piles(&mut self, edits: &[(usize, PileEdit)]) {
        let before = self.scenario.food.len();
        for &(k, e) in edits {
            assert!(k < MAX_FOOD_PILES, "pile slot {k} out of range");
            let food = &mut self.scenario.food;
            if k >= food.len() {
                food.resize(k + 1, FoodSpec { x: 0.0, y: 0.0, amount: 0 });
            }
            // Authored amounts follow the same rule exactly (remaining <=
            // authored always holds, so it does not affect them).
            let f = food[k];
            let mut pile = FoodPile { x: f.x, y: f.y, authored: f.amount, remaining: f.amount };
            apply_pile_edit(&mut pile, e);
            food[k] = FoodSpec { x: pile.x, y: pile.y, amount: pile.authored };
            while food.last().is_some_and(|f| f.amount == 0) {
                food.pop();
            }
            self.edit_queue.push((k, e));
        }
        self.params_dirty |= self.scenario.food.len() != before;
    }

    fn stats(&self) -> SimStats {
        let Some(s) = &self.latest else { return SimStats { steps: self.steps, ..Default::default() } };
        SimStats {
            population: s.alive,
            on_surface: s.on_surface,
            carrying: s.carrying,
            delivered: s.delivered_total(),
            food_remaining: s.food_remaining(self.scenario.food.len()),
            steps: self.steps,
            overlap: s.overlap(),
        }
    }

    fn request_overlap(&mut self) {
        self.overlap_requested = true;
    }
}
