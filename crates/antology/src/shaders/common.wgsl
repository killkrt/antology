// Shared declarations, prepended to every shader module (`shader.rs`,
// `compose`). Rust mirror: `gpu::Globals` (size asserted there). Keep both in
// sync when a field changes.

struct Globals {
    view_proj: mat4x4<f32>,
    light_dir: vec4<f32>, // xyz: direction towards the light (normalised), w: unused
    world: vec4<f32>,     // x: time s, y: half world size, z: ground grid spacing, w: unused
};

const PI: f32 = 3.14159265;
