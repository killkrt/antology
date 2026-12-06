// Shared declarations of the GPU simulation (M4), prepended to every shader
// module after `common.wgsl` (`shader.rs`, `compose`). The simulation
// constants (ANT_RADIUS, CONTACT_DIST, NEST_*, ...) are generated from the
// `antsim` crate (`shader::constants`). Rust mirrors (sizes checked against
// naga in the `shader` tests): `backend::gpu::{SimParams, GridParams,
// SimState, Pile}`. Keep both sides in sync when a field changes.
//
// Every rule here is a port of `antsim` (`crates/antsim/src/sim.rs`); the
// headless diff harness (`--gpubench`) compares both.

// Simulation parameters, one uniform per backend; written by the CPU only
// when they change (several steps per frame share it: nothing in it may
// change from step to step — the step counter lives in `SimState`).
struct SimParams {
    capacity: u32,
    colonies: u32,
    piles: u32,
    seed: u32,

    crush: u32,       // `Sim::crush`: every ant walks to its nest centre
    look: u32,        // long-range constraint enabled
    auto_refill: u32,
    field_cells: u32, // field_w * field_h

    field_w: u32,
    field_h: u32,
    field_cell: f32,
    half: f32,

    wall: f32,        // half - ANT_RADIUS
    dt: f32,
    field_keep: f32,  // exp(-evaporation * dt), computed on the CPU in f32 (as antsim)
    field_diffuse: f32, // clamp(diffusion * dt, 0, 1)

    field_cap: f32,
    speed: f32,
    deposit: f32,
    sense_dist: f32,

    sense_angle: f32,
    wander: f32,
    turn_rate: f32,
    homing: f32,

    see_dist: f32,
    trail_decay: f32,
    sense_threshold: f32,
    blend: f32,

    look_range: f32,
    look_horizon: f32,
    look_strength: f32,
    give_up_after: f32,

    retreat_time: f32,
    carrier_mass: f32,
    omega: f32,
    refill_time: f32,

    contact_w: u32,   // contact grid (cell CONTACT_CELL), built on the predicted positions
    contact_h: u32,
    contact_cell: f32,
    s_max: f32,       // fastest walking speed, speed * (1 + SPEED_SPREAD)
    look_w: u32,      // long-range grid (cell LOOK_CELL), built on the current positions
    look_h: u32,
    look_cell: f32,
    _pad0: u32,

    // Effective nest of each colony: x, y, radius (grown with the
    // population, `Sim::nest`), spawn radius (`Sim::spawn`).
    nests: array<vec4<f32>, MAX_COLONIES>,
};

// Geometry of one counting-sort grid (`grid.wgsl`).
struct GridParams {
    w: u32,
    h: u32,
    cells: u32,     // w * h; `start` holds cells + 1 entries
    capacity: u32,
    cell: f32,
    half: f32,
    _pad0: u32,
    _pad1: u32,
};

// Simulated state of one food pile (`antsim::sim::FoodPile`).
struct Pile {
    center: vec2<f32>,
    radius: f32,         // food_radius(remaining), 0 = empty (written by `food.wgsl`)
    remaining: u32,
    authored: u32,
    claims: atomic<u32>, // pick-ups claimed this step (behaviour), applied by `food.wgsl`
    _pad0: u32,
    _pad1: u32,
};

// Everything the GPU owns besides ants and field. Copied to a non-blocking
// readback pool once per frame (status line, measurements).
struct SimState {
    step: u32,                 // steps done; incremented by `food.wgsl`
    alive: atomic<u32>,        // per step, counted by `finish`
    on_surface: atomic<u32>,
    carrying: atomic<u32>,
    delivered: array<atomic<u32>, MAX_COLONIES>, // cumulative
    // Overlap statistic (`antsim::measure_contacts`), written by `measure`
    // when requested; `ov_step` = the step it belongs to.
    ov_live: atomic<u32>,
    ov_pairs: atomic<u32>,
    ov_deep: atomic<u32>,
    ov_sum_lo: atomic<u32>,    // sum of penetrations, fixed point (1 / OVERLAP_FIX), 64-bit lo / hi
    ov_sum_hi: atomic<u32>,
    ov_max: atomic<u32>,       // f32 bits (penetration > 0: the u32 order is the float order)
    ov_step: u32,
    _pad0: u32,
    piles: array<Pile, MAX_FOOD_PILES>,
};

// One food edit (`antsim::PileEdit`, `PileEdit::encode`), applied by
// `food_edit` (food.wgsl) between steps, in order.
struct PileEdit {
    center: vec2<f32>,
    slot: u32,
    op: u32,     // 1 place, 2 grow, 3 shrink, 4 clear (PileEdit::OP_*)
    amount: u32,
    _pad0: u32,
};

// The edits of one frame (`backend::gpu::PileEdits`).
struct PileEdits {
    count: u32,
    _pad0: u32,
    items: array<PileEdit, MAX_PILE_EDITS>,
};

const TAU: f32 = 6.28318530717958647;
const WG: u32 = 64u;
const NO_CELL: u32 = 0xffffffffu;
const OVERLAP_FIX: f32 = 65536.0;

// Thread index of a 1D problem dispatched as (x, y) workgroups (`gpu.rs`
// `groups`): x is capped at the per-dimension limit.
fn flat_id(gid: vec3<u32>, nwg: vec3<u32>) -> u32 {
    return gid.x + gid.y * nwg.x * WG;
}

// --- antsim::rng ----------------------------------------------------------

fn pcg(v: u32) -> u32 {
    let s = v * 747796405u + 2891336453u;
    let w = ((s >> ((s >> 28u) + 4u)) ^ s) * 277803737u;
    return (w >> 22u) ^ w;
}

fn hash2(a: u32, b: u32) -> u32 {
    return pcg(a ^ pcg(b));
}

fn hash3(a: u32, b: u32, c: u32) -> u32 {
    return pcg(a ^ pcg(b ^ pcg(c)));
}

fn unit(h: u32) -> f32 {
    return f32(h >> 8u) / 16777216.0;
}

fn wrap_pi(a: f32) -> f32 {
    return a - TAU * floor((a + PI) / TAU);
}

fn wrap_tau(a: f32) -> f32 {
    return a - TAU * floor(a / TAU);
}

// --- antsim::ant ----------------------------------------------------------

fn is_alive(a: Ant) -> bool {
    return (a.flags & FLAG_ALIVE) != 0u;
}

fn on_surface(a: Ant) -> bool {
    return (a.flags & (FLAG_ALIVE | FLAG_INSIDE)) == FLAG_ALIVE;
}

fn is_inside(a: Ant) -> bool {
    return (a.flags & FLAG_INSIDE) != 0u;
}

fn is_carrying(a: Ant) -> bool {
    return (a.flags & FLAG_CARRYING) != 0u;
}

// `Sim::ant_speed`: walking speed of a slot, fixed per slot and seed.
fn ant_speed(p: SimParams, slot: u32) -> f32 {
    let u = unit(hash2(p.seed ^ 0x9e3779b9u, slot));
    return p.speed * (1.0 + SPEED_SPREAD * (2.0 * u - 1.0));
}

// `sim::mass`: carrying ants are heavier.
fn ant_mass(a: Ant, carrier_mass: f32) -> f32 {
    return select(1.0, carrier_mass, is_carrying(a));
}

// --- grids and field ------------------------------------------------------

// Cell coordinates of q in a w x h grid of `cell`-sized cells over
// [-half, half]^2, clamped (`Grid::cell_coords`, `FieldLayout::index`).
fn cell_xy(q: vec2<f32>, w: u32, h: u32, cell: f32, half: f32) -> vec2<i32> {
    let c = floor((q + vec2<f32>(half)) / cell);
    return vec2<i32>(clamp(i32(c.x), 0, i32(w) - 1), clamp(i32(c.y), 0, i32(h) - 1));
}

fn field_index(p: SimParams, q: vec2<f32>) -> u32 {
    let c = cell_xy(q, p.field_w, p.field_h, p.field_cell, p.half);
    return u32(c.y) * p.field_w + u32(c.x);
}

// `scenario::food_radius`.
fn food_radius(amount: u32) -> f32 {
    if (amount == 0u) {
        return 0.0;
    }
    return max(sqrt(f32(amount) / (PI * FOOD_DENSITY)), FOOD_MIN_RADIUS);
}

// `sim::coincident_dir`: deterministic, antisymmetric separation direction.
fn coincident_dir(i: u32, j: u32) -> vec2<f32> {
    let a = min(i, j);
    let b = max(i, j);
    let ang = unit(hash2(a, b ^ 0x5bd1e995u)) * TAU;
    let s = select(-1.0, 1.0, i < j);
    return vec2<f32>(cos(ang), sin(ang)) * s;
}
