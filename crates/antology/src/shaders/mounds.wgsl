// Nests and food piles as low-poly mounds (mesh: `mesh.rs`, `mound`: a unit
// dome, radius 1, height 1, `t` = 0 at the top and 1 at the rim). One draw
// call of MOUND_COUNT instances reading the backend's mound table; entries
// with radius 0 collapse. Flat (faceted) shading from screen derivatives.

@group(0) @binding(0) var<uniform> g: Globals;
@group(1) @binding(0) var<storage, read> mounds: array<Mound>;

// Mound height relative to its radius.
const NEST_HEIGHT: f32 = 0.35;
const FOOD_HEIGHT: f32 = 0.45;
// Nest entrance: dark disc around the top, as a fraction of the radius.
const ENTRANCE: f32 = 0.16;

struct VIn {
    @location(0) pos: vec3<f32>,
    @location(1) t: f32,
};

struct VOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) t: f32,
    @location(2) @interpolate(flat) kind: u32,
};

@vertex
fn vs_main(v: VIn, @builtin(instance_index) ii: u32) -> VOut {
    let m = mounds[ii];
    var out: VOut;
    out.kind = m.kind;
    out.t = v.t;
    if (m.radius <= 0.0) {
        out.clip = vec4<f32>(2.0, 2.0, 2.0, 1.0);
        out.world = vec3<f32>(0.0);
        return out;
    }
    let h = m.radius * select(NEST_HEIGHT, FOOD_HEIGHT, m.kind == MOUND_FOOD);
    // The rim ring sits slightly below the ground so the seam never shows.
    let world = vec3<f32>(m.center.x + v.pos.x * m.radius, v.pos.y * h - 0.02, m.center.y + v.pos.z * m.radius);
    out.clip = g.view_proj * vec4<f32>(world, 1.0);
    out.world = world;
    return out;
}

fn hash21(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.5453);
}

@fragment
fn fs_main(in: VOut) -> @location(0) vec4<f32> {
    // Faceted normal; the sign keeps it facing the camera side of the surface.
    var n = normalize(cross(dpdx(in.world), dpdy(in.world)));
    if (n.y < 0.0) {
        n = -n;
    }
    let diffuse = max(dot(n, g.light_dir.xyz), 0.0);
    // Derivatives only in uniform control flow (WGSL uniformity rules).
    let rim = fwidth(in.t);
    var color: vec3<f32>;
    if (in.kind == MOUND_FOOD) {
        // Crumb speckle so a pile reads as many small pieces.
        let speck = hash21(floor(in.world.xz * 4.0));
        color = g.food_color.rgb * (0.88 + 0.2 * speck);
    } else {
        let base = g.colony_color[min(in.kind, MAX_COLONIES - 1u)].rgb;
        // Earth mound tinted with the colony colour, entrance dark.
        color = mix(vec3<f32>(0.30, 0.23, 0.15), base, 0.45);
        color = mix(color, vec3<f32>(0.03, 0.02, 0.015), 1.0 - smoothstep(ENTRANCE - rim, ENTRANCE + rim, in.t));
    }
    return vec4<f32>(color * (0.4 + 0.8 * diffuse), 1.0);
}
