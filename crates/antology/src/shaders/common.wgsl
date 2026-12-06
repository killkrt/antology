// Shared declarations, prepended to every shader module (`shader.rs`,
// `compose`), after the constants generated from Rust (`shader::constants`:
// FLAG_*, COLONY_*, MAX_COLONIES, MAX_FOOD_PILES, MOUND_FOOD, MOUND_COUNT).
// Rust mirrors (sizes asserted in Rust and checked against naga in the
// `shader` tests): `render::Globals`, `antsim::Ant`, `backend::Mound`.
// Keep both sides in sync when a field changes.

struct Globals {
    view_proj: mat4x4<f32>,
    light_dir: vec4<f32>, // xyz: direction towards the light (normalised), w: unused
    world: vec4<f32>,     // x: time s, y: half world size, z: ground grid spacing, w: unused
    field: vec4<f32>,     // x: field width (cells), y: field height, z: cell size, w: overlay gain (0 = off)
    counts: vec4<u32>,    // x: colonies, yzw: unused
    colony_color: array<vec4<f32>, 4>, // MAX_COLONIES entries, linear rgb
    food_color: vec4<f32>,
    brush: vec4<f32>,     // tool brush ring: x, z, radius, mode (0 none, 1 add food, 2 remove food)
};

// One ant slot as written by the simulation (`antsim::Ant`, 40 bytes). The
// render pass reads the simulation buffer directly (no CPU copy on the GPU
// backend, M4).
struct Ant {
    pos: vec2<f32>,   // simulation plane (x, y) = world (x, z)
    vel: vec2<f32>,   // actual velocity of the last step
    heading: f32,     // wanted direction (rad), forward = (cos, sin)
    phase: f32,       // gait phase (rad)
    timer: f32,
    blocked: f32,
    flags: u32,       // FLAG_ALIVE | FLAG_CARRYING | FLAG_INSIDE | colony << COLONY_SHIFT
    slot_word: u32,
};

// A nest or food pile drawn as a low mound (`backend::Mound`, 16 bytes).
// Fixed table of MOUND_COUNT entries: nests of colonies 0..MAX_COLONIES,
// then food piles. radius 0 = not drawn.
struct Mound {
    center: vec2<f32>,
    radius: f32,
    kind: u32, // colony index for a nest, MOUND_FOOD for a food pile
};

const PI: f32 = 3.14159265;

fn ant_colony(a: Ant) -> u32 {
    return (a.flags >> COLONY_SHIFT) & COLONY_MASK;
}
