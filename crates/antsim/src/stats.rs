//! Contact (overlap) statistics, measured on demand on a fresh grid. Used by
//! the crowd tests and the benchmark; the GPU port computes the same numbers
//! with per-workgroup reductions (M4).

use crate::{Ant, CONTACT_DIST, Grid};

/// Penetrations below this are numerical noise of a resolved contact
/// (touching ants), not overlap.
pub const OVERLAP_EPS: f32 = 1e-4;
/// A pair is "deep" when it overlaps by more than this fraction of the
/// diameter (the M2 acceptance threshold for the mean).
pub const DEEP_FRACTION: f32 = 0.05;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ContactStats {
    /// Ants on the surface.
    pub live: u32,
    /// Pairs whose penetration exceeds `OVERLAP_EPS` (each pair once).
    pub pairs: u32,
    /// Pairs overlapping by more than `DEEP_FRACTION` of the diameter.
    pub deep_pairs: u32,
    /// Mean and max penetration over `pairs` (world units; diameter =
    /// `CONTACT_DIST`).
    pub mean_overlap: f32,
    pub max_overlap: f32,
}

impl ContactStats {
    /// Mean penetration as a fraction of the ant diameter.
    pub fn mean_fraction(&self) -> f32 {
        self.mean_overlap / CONTACT_DIST
    }

    pub fn max_fraction(&self) -> f32 {
        self.max_overlap / CONTACT_DIST
    }
}

/// Measure the overlap of the ants on the surface in a world of half-size `half`.
pub fn measure_contacts(ants: &[Ant], half: f32) -> ContactStats {
    measure_contacts_filtered(ants, half, |_, _| false)
}

/// As `measure_contacts`, skipping the pairs `(i, j)` for which `skip`
/// returns true (pairs the rules let pass over each other).
pub fn measure_contacts_filtered(ants: &[Ant], half: f32, skip: impl Fn(usize, usize) -> bool) -> ContactStats {
    let mut grid = Grid::new(half, ants.len(), CONTACT_DIST);
    grid.build(ants);
    let d2max = CONTACT_DIST * CONTACT_DIST;
    let deep = DEEP_FRACTION * CONTACT_DIST;
    let mut s = ContactStats { live: grid.live() as u32, ..Default::default() };
    let mut sum = 0.0f64;
    for (i, a) in ants.iter().enumerate() {
        if !a.on_surface() {
            continue;
        }
        grid.for_each_near(a.pos[0], a.pos[1], |j| {
            if j <= i || skip(i, j) {
                return;
            }
            let (dx, dy) = (a.pos[0] - ants[j].pos[0], a.pos[1] - ants[j].pos[1]);
            let d2 = dx * dx + dy * dy;
            if d2 >= d2max {
                return;
            }
            let pen = CONTACT_DIST - d2.sqrt();
            if pen > OVERLAP_EPS {
                s.pairs += 1;
                sum += pen as f64;
                s.max_overlap = s.max_overlap.max(pen);
                if pen > deep {
                    s.deep_pairs += 1;
                }
            }
        });
    }
    s.mean_overlap = if s.pairs > 0 { (sum / s.pairs as f64) as f32 } else { 0.0 };
    s
}
