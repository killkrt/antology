//! Uniform grid by exact counting sort (spike D24: fixed-capacity bins
//! overflow in dense crowds). The cell size is chosen by the user of the
//! grid: with cell >= d, every pair closer than d is found in the 3 x 3 cells
//! around an ant (`for_each_near`). The simulation keeps two grids (`sim`):
//! a fine one for contacts (`CONTACT_CELL`) and a coarse one for the
//! long-range search (`LOOK_CELL`).
//!
//! GPU port: count (`atomicAdd` per cell) → exclusive prefix sum (`scan.wgsl`
//! from the spike) → scatter (`atomicAdd` on a per-cell cursor). The order
//! of ants inside a cell then differs from this reference; every consumer
//! must be order-independent up to float rounding (sums, not sequences).

use crate::Ant;

#[derive(Clone, Debug)]
pub struct Grid {
    pub w: usize,
    pub h: usize,
    pub half: f32,
    pub cell: f32,
    /// Live ants of cell `c` are `sorted[start[c]..start[c + 1]]`; `start` has
    /// `w * h + 1` entries, the last one = number of live ants.
    start: Vec<u32>,
    /// Cell of each slot (`u32::MAX` for dead slots).
    cell_of: Vec<u32>,
    sorted: Vec<u32>,
}

impl Grid {
    pub fn new(half: f32, capacity: usize, cell: f32) -> Self {
        let side = ((2.0 * half / cell).ceil() as usize).max(1);
        Self {
            w: side,
            h: side,
            half,
            cell,
            start: vec![0; side * side + 1],
            cell_of: vec![u32::MAX; capacity],
            sorted: Vec::with_capacity(capacity),
        }
    }

    #[inline]
    pub fn cell_coords(&self, x: f32, y: f32) -> (usize, usize) {
        let cx = (((x + self.half) / self.cell).floor() as isize).clamp(0, self.w as isize - 1) as usize;
        let cy = (((y + self.half) / self.cell).floor() as isize).clamp(0, self.h as isize - 1) as usize;
        (cx, cy)
    }

    /// Rebuild from the ants of `ants` that are on the surface
    /// (`Ant::on_surface`); "live" below means those.
    pub fn build(&mut self, ants: &[Ant]) {
        let cells = self.w * self.h;
        self.start.fill(0);
        let mut live = 0u32;
        for (i, a) in ants.iter().enumerate() {
            if !a.on_surface() {
                self.cell_of[i] = u32::MAX;
                continue;
            }
            let (cx, cy) = self.cell_coords(a.pos[0], a.pos[1]);
            let c = cy * self.w + cx;
            self.cell_of[i] = c as u32;
            self.start[c] += 1;
            live += 1;
        }
        // Inclusive prefix sum: start[c] = end of cell c.
        for c in 1..cells {
            self.start[c] += self.start[c - 1];
        }
        self.start[cells] = live;
        // Scatter backwards from each cell's end; afterwards start[c] = begin
        // of cell c (ascending slot order inside a cell).
        self.sorted.clear();
        self.sorted.resize(live as usize, 0);
        for i in (0..ants.len()).rev() {
            let c = self.cell_of[i];
            if c == u32::MAX {
                continue;
            }
            self.start[c as usize] -= 1;
            self.sorted[self.start[c as usize] as usize] = i as u32;
        }
    }

    pub fn live(&self) -> usize {
        self.sorted.len()
    }

    /// Slots of the live ants in cell (cx, cy).
    #[inline]
    pub fn cell_slots(&self, cx: usize, cy: usize) -> &[u32] {
        let c = cy * self.w + cx;
        &self.sorted[self.start[c] as usize..self.start[c + 1] as usize]
    }

    /// Call `f(slot)` for every live ant in the 3 x 3 cells around (x, y).
    #[inline]
    pub fn for_each_near(&self, x: f32, y: f32, mut f: impl FnMut(usize)) {
        let (cx, cy) = self.cell_coords(x, y);
        for ny in cy.saturating_sub(1)..=(cy + 1).min(self.h - 1) {
            for nx in cx.saturating_sub(1)..=(cx + 1).min(self.w - 1) {
                for &j in self.cell_slots(nx, ny) {
                    f(j as usize);
                }
            }
        }
    }

    /// Call `f(slot)` for every live ant in the cells that overlap the box
    /// [x0, x1] x [y0, y1] (candidates; the caller tests the distance).
    #[inline]
    pub fn for_each_in_box(&self, x0: f32, y0: f32, x1: f32, y1: f32, mut f: impl FnMut(usize)) {
        let (cx0, cy0) = self.cell_coords(x0, y0);
        let (cx1, cy1) = self.cell_coords(x1, y1);
        for ny in cy0..=cy1 {
            for nx in cx0..=cx1 {
                for &j in self.cell_slots(nx, ny) {
                    f(j as usize);
                }
            }
        }
    }

    /// Cell of a slot at build time (`None` for dead slots).
    pub fn cell_of(&self, slot: usize) -> Option<usize> {
        let c = self.cell_of[slot];
        (c != u32::MAX).then_some(c as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CONTACT_DIST;
    use crate::rng::{pcg, unit};

    fn random_ants(n: usize, half: f32) -> Vec<Ant> {
        (0..n)
            .map(|i| {
                let i = i as u32;
                let x = (unit(pcg(i * 2)) * 2.0 - 1.0) * half;
                let y = (unit(pcg(i * 2 + 1)) * 2.0 - 1.0) * half;
                // Every fifth slot is dead.
                Ant { pos: [x, y], flags: Ant::make_flags(!i.is_multiple_of(5), false, 0), ..Default::default() }
            })
            .collect()
    }

    #[test]
    fn every_live_ant_once_in_its_cell() {
        let half = 15.0;
        let ants = random_ants(3000, half);
        let mut g = Grid::new(half, ants.len(), CONTACT_DIST);
        g.build(&ants);
        let live: Vec<usize> = (0..ants.len()).filter(|&i| ants[i].alive()).collect();
        assert_eq!(g.live(), live.len());
        let mut seen = vec![0u32; ants.len()];
        for cy in 0..g.h {
            for cx in 0..g.w {
                for &s in g.cell_slots(cx, cy) {
                    seen[s as usize] += 1;
                    assert_eq!(g.cell_coords(ants[s as usize].pos[0], ants[s as usize].pos[1]), (cx, cy));
                }
            }
        }
        for i in 0..ants.len() {
            assert_eq!(seen[i], ants[i].alive() as u32, "slot {i}");
        }
    }

    #[test]
    fn neighbour_search_matches_brute_force() {
        let half = 6.0;
        let ants = random_ants(2000, half);
        let mut g = Grid::new(half, ants.len(), CONTACT_DIST);
        g.build(&ants);
        let d2 = CONTACT_DIST * CONTACT_DIST;
        for i in 0..ants.len() {
            if !ants[i].alive() {
                continue;
            }
            let p = ants[i].pos;
            let close = |j: usize| {
                let (dx, dy) = (ants[j].pos[0] - p[0], ants[j].pos[1] - p[1]);
                j != i && ants[j].alive() && dx * dx + dy * dy < d2
            };
            let mut brute: Vec<usize> = (0..ants.len()).filter(|&j| close(j)).collect();
            let mut found = vec![];
            g.for_each_near(p[0], p[1], |j| {
                if close(j) {
                    found.push(j)
                }
            });
            brute.sort_unstable();
            found.sort_unstable();
            assert_eq!(brute, found, "slot {i}");
        }
    }

    #[test]
    fn box_search_finds_everything_inside() {
        let half = 10.0;
        let ants = random_ants(2000, half);
        let mut g = Grid::new(half, ants.len(), 1.5);
        g.build(&ants);
        let (x0, y0, x1, y1) = (-3.2, 1.1, 4.7, 12.0);
        let mut found = vec![false; ants.len()];
        g.for_each_in_box(x0, y0, x1, y1, |j| {
            assert!(!found[j], "slot {j} twice");
            found[j] = true;
        });
        for (i, a) in ants.iter().enumerate() {
            let inside = a.alive() && (x0..=x1).contains(&a.pos[0]) && (y0..=y1).contains(&a.pos[1]);
            assert!(!inside || found[i], "slot {i} missed");
        }
    }
}
