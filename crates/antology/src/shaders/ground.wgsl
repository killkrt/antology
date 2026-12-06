// Flat ground plane covering the world square with faint grid lines.
// M1 placeholder look; the terrain (M8) replaces it with a height field.

@group(0) @binding(0) var<uniform> g: Globals;

struct VOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vi: u32) -> VOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(1.0, -1.0),
        vec2<f32>(-1.0, -1.0), vec2<f32>(-1.0, 1.0), vec2<f32>(1.0, 1.0),
    );
    let xz = corners[vi] * g.world.y;
    var out: VOut;
    out.clip = g.view_proj * vec4<f32>(xz.x, 0.0, xz.y, 1.0);
    out.world = xz;
    return out;
}

@fragment
fn fs_main(in: VOut) -> @location(0) vec4<f32> {
    // Anti-aliased grid lines every `g.world.z` units.
    let cell = in.world / g.world.z;
    let d = abs(fract(cell - 0.5) - 0.5) / max(fwidth(cell), vec2<f32>(1e-4));
    let line = 1.0 - min(min(d.x, d.y), 1.0);
    // Darken towards the world border so its edge reads clearly.
    let edge = max(abs(in.world.x), abs(in.world.y)) / g.world.y;
    let base = vec3<f32>(0.42, 0.36, 0.25) * mix(1.0, 0.8, smoothstep(0.9, 1.0, edge));
    let color = mix(base, base * 0.8, line * 0.6);
    // Simple Lambert term so later lit geometry matches the ground.
    let lambert = 0.75 + 0.25 * max(dot(vec3<f32>(0.0, 1.0, 0.0), g.light_dir.xyz), 0.0);
    return vec4<f32>(color * lambert, 1.0);
}
