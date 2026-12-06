//! Procedural meshes: the low-poly ant (ported from the spike `ant_mesh.rs`,
//! plus the carried pellet) and the unit mound used for nests and food piles.
//! No asset pipeline.

use bytemuck::{Pod, Zeroable};
use glam::Vec3;

/// Uniform scale of the ant model. The modelled ant is ~0.95 long (antennae
/// excluded); the contact disc is only `2 * antsim::ANT_RADIUS` = 0.6 wide,
/// so at full size ants touching head to tail would visibly interpenetrate.
/// At 0.75 the body is ~0.7 long: a queue of touching ants barely overlaps.
pub const ANT_SCALE: f32 = 0.75;

/// Part index of rigid body vertices (`AntVertex::part`).
pub const PART_BODY: f32 = -1.0;
/// Part index of the pellet (drawn only while carrying).
pub const PART_PELLET: f32 = -2.0;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct AntVertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub pivot: [f32; 3],
    /// `PART_BODY`, `PART_PELLET`, or 0..=5 = leg index (pair * 2 + side; side 0 = +Z).
    pub part: f32,
}

pub const ANT_ATTRS: [wgpu::VertexAttribute; 4] =
    wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x3, 3 => Float32];

pub struct Mesh<V> {
    pub vertices: Vec<V>,
    pub indices: Vec<u16>,
}

/// Ellipsoid as a UV sphere with its pole axis along X (elongated segments).
fn ellipsoid(m: &mut Mesh<AntVertex>, center: Vec3, radii: Vec3, slices: u32, stacks: u32, part: f32) {
    let base = m.vertices.len() as u16;
    let mut push = |unit: Vec3| {
        let p = center + unit * radii;
        // Ellipsoid normal: gradient of (x/a)^2 + (y/b)^2 + (z/c)^2.
        let n = (unit / radii).normalize();
        m.vertices.push(AntVertex { pos: p.into(), normal: n.into(), pivot: [0.0; 3], part });
    };
    push(Vec3::X); // front pole
    for st in 1..stacks {
        let theta = std::f32::consts::PI * st as f32 / stacks as f32;
        for sl in 0..slices {
            let phi = std::f32::consts::TAU * sl as f32 / slices as f32;
            push(Vec3::new(theta.cos(), theta.sin() * phi.cos(), theta.sin() * phi.sin()));
        }
    }
    push(-Vec3::X); // back pole
    let ring = |st: u32, sl: u32| base + 1 + ((st * slices) + (sl % slices)) as u16;
    let back = base + 1 + ((stacks - 1) * slices) as u16;
    for sl in 0..slices {
        m.indices.extend_from_slice(&[base, ring(0, sl + 1), ring(0, sl)]);
        m.indices.extend_from_slice(&[back, ring(stacks - 2, sl), ring(stacks - 2, sl + 1)]);
    }
    for st in 0..stacks - 2 {
        for sl in 0..slices {
            let (a, b, c, d) = (ring(st, sl), ring(st, sl + 1), ring(st + 1, sl), ring(st + 1, sl + 1));
            m.indices.extend_from_slice(&[a, b, c, b, d, c]);
        }
    }
}

/// Open triangular prism from `a` to `b` (3 flat-shaded side quads, no caps).
fn prism(m: &mut Mesh<AntVertex>, a: Vec3, b: Vec3, radius: f32, pivot: Vec3, part: f32) {
    let axis = (b - a).normalize();
    let helper = if axis.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
    let u = axis.cross(helper).normalize();
    let v = axis.cross(u);
    let corner = |k: u32| {
        let ang = std::f32::consts::TAU * k as f32 / 3.0;
        (u * ang.cos() + v * ang.sin()) * radius
    };
    for k in 0..3 {
        let (c0, c1) = (corner(k), corner(k + 1));
        let n = (c0 + c1).normalize();
        let base = m.vertices.len() as u16;
        for p in [a + c0, a + c1, b + c0, b + c1] {
            m.vertices.push(AntVertex { pos: p.into(), normal: n.into(), pivot: pivot.into(), part });
        }
        m.indices.extend_from_slice(&[base, base + 2, base + 1, base + 1, base + 2, base + 3]);
    }
}

/// The ant: faces +X, Y up, feet on y = 0, scaled by `ANT_SCALE`. Three body
/// segments, six legs (per-vertex hip pivot + leg index, animated in
/// `ants.wgsl`), two antennae, and a pellet held in the mandibles.
pub fn ant() -> Mesh<AntVertex> {
    let mut m = Mesh { vertices: Vec::new(), indices: Vec::new() };
    // Body: abdomen (gaster), thorax (mesosoma), head.
    ellipsoid(&mut m, Vec3::new(-0.25, 0.16, 0.0), Vec3::new(0.24, 0.13, 0.15), 6, 4, PART_BODY);
    ellipsoid(&mut m, Vec3::new(0.10, 0.14, 0.0), Vec3::new(0.15, 0.07, 0.07), 6, 4, PART_BODY);
    ellipsoid(&mut m, Vec3::new(0.35, 0.16, 0.0), Vec3::new(0.10, 0.08, 0.09), 6, 4, PART_BODY);

    // Legs: hips on the thorax; knee raised; foot on the ground.
    let hips_x = [0.17, 0.10, 0.03];
    let feet_x = [0.38, 0.10, -0.24];
    let knees_x = [0.25, 0.10, -0.08];
    for pair in 0..3 {
        for side in 0..2 {
            let s = if side == 0 { 1.0 } else { -1.0 };
            let hip = Vec3::new(hips_x[pair], 0.12, 0.05 * s);
            let knee = Vec3::new(knees_x[pair], 0.20, 0.22 * s);
            let foot = Vec3::new(feet_x[pair], 0.0, 0.36 * s);
            let leg = (pair * 2 + side) as f32;
            prism(&mut m, hip, knee, 0.018, hip, leg);
            prism(&mut m, knee, foot, 0.014, hip, leg);
        }
    }
    // Antennae (rigid): scape up/forward, funiculus forward.
    for s in [1.0f32, -1.0] {
        let root = Vec3::new(0.42, 0.20, 0.03 * s);
        let elbow = Vec3::new(0.50, 0.30, 0.10 * s);
        let tip = Vec3::new(0.66, 0.22, 0.16 * s);
        prism(&mut m, root, elbow, 0.010, Vec3::ZERO, PART_BODY);
        prism(&mut m, elbow, tip, 0.008, Vec3::ZERO, PART_BODY);
    }
    // Pellet in the mandibles, slightly oversized so it reads from afar.
    ellipsoid(&mut m, Vec3::new(0.53, 0.13, 0.0), Vec3::splat(0.10), 6, 4, PART_PELLET);

    for v in &mut m.vertices {
        v.pos = (Vec3::from(v.pos) * ANT_SCALE).into();
        v.pivot = (Vec3::from(v.pivot) * ANT_SCALE).into();
    }
    m
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct MoundVertex {
    pub pos: [f32; 3],
    /// 0 at the top, 1 at the rim (radial parameter).
    pub t: f32,
}

pub const MOUND_ATTRS: [wgpu::VertexAttribute; 2] = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32];

/// Unit dome (radius 1, height 1) for nests and food piles: an apex and
/// `RINGS` rings of `SEGMENTS` vertices, profile `y = cos(t * pi / 2)`.
/// Rendered with faceted shading, so vertices are shared.
pub fn mound() -> Mesh<MoundVertex> {
    const SEGMENTS: u16 = 14;
    const RINGS: [f32; 4] = [0.3, 0.6, 0.85, 1.0];
    let mut m = Mesh { vertices: vec![MoundVertex { pos: [0.0, 1.0, 0.0], t: 0.0 }], indices: Vec::new() };
    for (r, &t) in RINGS.iter().enumerate() {
        // Alternate rings are rotated by half a segment for a less regular look.
        let offset = if r % 2 == 1 { 0.5 } else { 0.0 };
        for k in 0..SEGMENTS {
            let a = std::f32::consts::TAU * (k as f32 + offset) / SEGMENTS as f32;
            let y = (t * std::f32::consts::FRAC_PI_2).cos();
            m.vertices.push(MoundVertex { pos: [t * a.cos(), y, t * a.sin()], t });
        }
    }
    let ring = |r: u16, k: u16| 1 + r * SEGMENTS + k % SEGMENTS;
    for k in 0..SEGMENTS {
        m.indices.extend_from_slice(&[0, ring(0, k + 1), ring(0, k)]);
    }
    for r in 0..RINGS.len() as u16 - 1 {
        for k in 0..SEGMENTS {
            let (a, b, c, d) = (ring(r, k), ring(r, k + 1), ring(r + 1, k), ring(r + 1, k + 1));
            m.indices.extend_from_slice(&[a, b, c, b, d, c]);
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ant_mesh_is_small_and_valid() {
        let m = ant();
        let tris = m.indices.len() / 3;
        assert!((100..=400).contains(&tris), "{tris} triangles");
        assert!(m.indices.iter().all(|&i| (i as usize) < m.vertices.len()));
        assert!(m.vertices.iter().any(|v| v.part == PART_PELLET));
        // Feet on the ground, nothing below it.
        let min_y = m.vertices.iter().map(|v| v.pos[1]).fold(f32::INFINITY, f32::min);
        assert!(min_y.abs() < 0.02, "min y {min_y}");
    }

    #[test]
    fn mound_mesh_is_valid() {
        let m = mound();
        assert!(m.indices.iter().all(|&i| (i as usize) < m.vertices.len()));
        let rim = m.vertices.iter().filter(|v| v.t == 1.0);
        assert!(rim.into_iter().all(|v| v.pos[1].abs() < 1e-6));
    }
}
