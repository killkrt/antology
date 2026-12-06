// Flat ground plane covering the world square with faint grid lines and the
// optional pheromone overlay (F7) and the tool brush ring. Placeholder look;
// the terrain (M8) replaces it with a height field.

@group(0) @binding(0) var<uniform> g: Globals;
// Pheromone field (`antsim::Field` layout): channel-major f32 planes of
// field.x * field.y cells, channel = colony * 2 + kind (0 to-home, 1 to-food).
// Only the channels of existing colonies are up to date.
@group(1) @binding(0) var<storage, read> field: array<f32>;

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

fn cell_value(base: u32, x: i32, y: i32) -> f32 {
    let w = i32(g.field.x);
    let h = i32(g.field.y);
    let cx = clamp(x, 0, w - 1);
    let cy = clamp(y, 0, h - 1);
    return field[base + u32(cy * w + cx)];
}

// Bilinear sample of one channel at world position p (cell centres at (i + 0.5) * cell).
fn sample_channel(ch: u32, p: vec2<f32>) -> f32 {
    let cells = u32(g.field.x) * u32(g.field.y);
    let base = ch * cells;
    let f = (p + vec2<f32>(g.world.y)) / g.field.z - 0.5;
    let i = vec2<i32>(floor(f));
    let t = f - floor(f);
    let a = mix(cell_value(base, i.x, i.y), cell_value(base, i.x + 1, i.y), t.x);
    let b = mix(cell_value(base, i.x, i.y + 1), cell_value(base, i.x + 1, i.y + 1), t.x);
    return mix(a, b, t.y);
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
    var color = mix(base, base * 0.8, line * 0.6);

    let gain = g.field.w;
    if (gain > 0.0) {
        // Summed over colonies for now (per-colony colours and modes: M5 / M10).
        var home = 0.0;
        var food = 0.0;
        for (var c = 0u; c < min(g.counts.x, MAX_COLONIES); c++) {
            home += sample_channel(c * 2u, in.world);
            food += sample_channel(c * 2u + 1u, in.world);
        }
        let a = vec2<f32>(1.0) - exp(-vec2<f32>(home, food) * gain);
        color = mix(color, vec3<f32>(0.20, 0.45, 0.95), a.x * 0.75); // to-home: blue
        color = mix(color, vec3<f32>(0.95, 0.30, 0.12), a.y * 0.85); // to-food: red
    }

    // Tool brush ring (M5 food tools): a faint disc with an anti-aliased rim.
    if (g.brush.w > 0.0) {
        let dist = length(in.world - g.brush.xy);
        let px = max(fwidth(dist), 1e-4);
        let rim = 1.0 - smoothstep(px, 2.5 * px, abs(dist - g.brush.z));
        let tint = select(vec3<f32>(0.95, 0.25, 0.15), vec3<f32>(0.85, 0.95, 0.30), g.brush.w < 1.5);
        color = mix(color, tint, select(0.0, 0.15, dist < g.brush.z));
        color = mix(color, tint, rim * 0.9);
    }

    // Simple Lambert term so lit geometry matches the ground.
    let lambert = 0.75 + 0.25 * max(dot(vec3<f32>(0.0, 1.0, 0.0), g.light_dir.xyz), 0.0);
    return vec4<f32>(color * lambert, 1.0);
}
