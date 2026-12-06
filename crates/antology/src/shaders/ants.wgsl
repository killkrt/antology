// Instanced low-poly ants (mesh: `mesh.rs`, `ant`). One draw call of
// `capacity` instances; per-instance data comes from the simulation's ant
// buffer indexed by instance_index. Slots that are dead or inside the nest
// collapse to a degenerate point. Legs swing around their hip in a tripod
// gait driven by the gait phase; the pellet is shown only while carrying.

@group(0) @binding(0) var<uniform> g: Globals;
@group(1) @binding(0) var<storage, read> ants: array<Ant>;

struct VIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) pivot: vec3<f32>,
    @location(3) part: f32, // -1 body, -2 pellet, 0..=5 leg index
};

struct VOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) @interpolate(flat) color: vec3<f32>,
};

const SWING_AMP: f32 = 0.45; // rad, around the vertical axis
const LIFT_AMP: f32 = 0.35;  // rad, around the body axis
// The body follows the actual motion (`vel`) above this speed and the wanted
// direction (`heading`) when the ant stands (world units / s, blended between).
const ORIENT_SLOW: f32 = 0.2;
const ORIENT_FAST: f32 = 0.8;

fn rot_y(v: vec3<f32>, a: f32) -> vec3<f32> {
    let c = cos(a); let s = sin(a);
    return vec3<f32>(v.x * c + v.z * s, v.y, -v.x * s + v.z * c);
}

fn rot_x(v: vec3<f32>, a: f32) -> vec3<f32> {
    let c = cos(a); let s = sin(a);
    return vec3<f32>(v.x, v.y * c - v.z * s, v.y * s + v.z * c);
}

@vertex
fn vs_main(v: VIn, @builtin(instance_index) ii: u32) -> VOut {
    let ant = ants[ii];
    var out: VOut;
    let carrying = (ant.flags & FLAG_CARRYING) != 0u;
    let hidden = (ant.flags & (FLAG_ALIVE | FLAG_INSIDE)) != FLAG_ALIVE;
    if (hidden || (v.part < -1.5 && !carrying)) {
        // Every vertex of the instance (or of the pellet) at the same point
        // outside the clip volume: degenerate triangles, nothing rasterised.
        out.clip = vec4<f32>(2.0, 2.0, 2.0, 1.0);
        out.normal = vec3<f32>(0.0, 1.0, 0.0);
        out.color = vec3<f32>(0.0);
        return out;
    }

    var p = v.pos;
    var n = v.normal;
    var color = g.colony_color[min(ant_colony(ant), MAX_COLONIES - 1u)].rgb;
    if (v.part >= 0.0) {
        let li = u32(v.part);
        let pair = li / 2u;
        let side_bit = li % 2u;
        let side = select(-1.0, 1.0, side_bit == 0u); // +1 left (+Z), -1 right
        // Tripod gait: front-left, mid-right, back-left move together.
        let group = f32((pair + side_bit) % 2u);
        let ph = ant.phase + group * PI;
        let swing = sin(ph) * SWING_AMP * side;
        // Lift only while the leg moves forward (d/dph sin = cos > 0).
        let lift = -max(cos(ph), 0.0) * LIFT_AMP * side;
        p = v.pivot + rot_y(rot_x(p - v.pivot, lift), swing);
        n = rot_y(rot_x(n, lift), swing);
        color = color * 0.7;
    } else if (v.part < -1.5) {
        color = g.food_color.rgb;
    }

    // Orientation: actual motion when moving, wanted direction when standing.
    let hd = vec2<f32>(cos(ant.heading), sin(ant.heading));
    let speed = length(ant.vel);
    var dir = hd;
    if (speed > 1e-4) {
        let m = mix(hd, ant.vel / speed, smoothstep(ORIENT_SLOW, ORIENT_FAST, speed));
        if (dot(m, m) > 1e-6) {
            dir = normalize(m);
        }
    }
    // Rotate model +X onto `dir`, translate on (x, z).
    let c = dir.x;
    let s = dir.y;
    let world = vec3<f32>(ant.pos.x + p.x * c - p.z * s, p.y, ant.pos.y + p.x * s + p.z * c);
    out.clip = g.view_proj * vec4<f32>(world, 1.0);
    out.normal = vec3<f32>(n.x * c - n.z * s, n.y, n.x * s + n.z * c);
    out.color = color;
    return out;
}

@fragment
fn fs_main(in: VOut) -> @location(0) vec4<f32> {
    let n = normalize(in.normal);
    let diffuse = max(dot(n, g.light_dir.xyz), 0.0);
    return vec4<f32>(in.color * (0.35 + 0.9 * diffuse), 1.0);
}
