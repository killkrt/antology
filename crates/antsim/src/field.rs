//! Pheromone field: `CHANNELS` planes of `w * h` cells covering the world
//! (T6: channel = `colony * CHANNELS_PER_COLONY + kind`, always allocated for
//! every colony). Planar layout, channel-major: value index =
//! `channel * cells + cell`.
//!
//! Parallel-update design (spike D29): during the behaviour stage ants read
//! `value` (the field as it was at the end of the previous step) and add
//! their deposits to `deposit` (fixed-point `u32`, GPU: `atomicAdd`). The
//! field stage then, per cell: adds the deposits (capped), blurs with the 4
//! neighbours (clamped edges, mass-conserving) and evaporates, writing into a
//! second buffer that is swapped in. Only channels of active colonies are
//! processed (GPU: dispatch over active channels).

use crate::{CHANNELS, DEPOSIT_SCALE, FIELD_MAX_SIDE, Params};

/// Field geometry for a world of half-size `half`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FieldLayout {
    pub w: u32,
    pub h: u32,
    /// Cell size in world units.
    pub cell: f32,
    pub half: f32,
}

impl FieldLayout {
    pub fn new(half: f32, cell: f32) -> Self {
        let cell = cell.max(2.0 * half / FIELD_MAX_SIDE as f32);
        let side = ((2.0 * half / cell).ceil() as u32).clamp(1, FIELD_MAX_SIDE);
        Self { w: side, h: side, cell, half }
    }

    #[inline]
    pub fn cells(&self) -> usize {
        (self.w * self.h) as usize
    }

    /// Cell containing (x, y), clamped to the field.
    #[inline]
    pub fn index(&self, x: f32, y: f32) -> usize {
        let cx = (((x + self.half) / self.cell).floor() as i32).clamp(0, self.w as i32 - 1);
        let cy = (((y + self.half) / self.cell).floor() as i32).clamp(0, self.h as i32 - 1);
        (cy as u32 * self.w + cx as u32) as usize
    }
}

#[derive(Clone, Debug)]
pub struct Field {
    pub layout: FieldLayout,
    pub(crate) value: Vec<f32>,
    tmp: Vec<f32>,
    pub(crate) deposit: Vec<u32>,
}

impl Field {
    pub fn new(layout: FieldLayout) -> Self {
        let n = layout.cells() * CHANNELS;
        Self { layout, value: vec![0.0; n], tmp: vec![0.0; n], deposit: vec![0; n] }
    }

    /// All channels, channel-major (`channel * cells + cell`).
    pub fn values(&self) -> &[f32] {
        &self.value
    }

    /// One channel.
    pub fn channel(&self, ch: usize) -> &[f32] {
        let n = self.layout.cells();
        &self.value[ch * n..(ch + 1) * n]
    }

    #[inline]
    pub fn sample(&self, ch: usize, x: f32, y: f32) -> f32 {
        self.value[ch * self.layout.cells() + self.layout.index(x, y)]
    }

    /// Queue a deposit of `amount` field units into the cell containing
    /// (x, y). Quantised to `1 / DEPOSIT_SCALE` (round to nearest).
    #[inline]
    pub fn deposit(&mut self, ch: usize, x: f32, y: f32, amount: f32) {
        let i = ch * self.layout.cells() + self.layout.index(x, y);
        self.deposit[i] = self.deposit[i].wrapping_add(quantise(amount));
    }

    /// Sum of one channel (f64, for tests and statistics).
    pub fn total(&self, ch: usize) -> f64 {
        self.channel(ch).iter().map(|&v| v as f64).sum()
    }

    /// Clear one channel (colony removed, M10).
    pub fn clear_channel(&mut self, ch: usize) {
        let n = self.layout.cells();
        self.value[ch * n..(ch + 1) * n].fill(0.0);
        self.deposit[ch * n..(ch + 1) * n].fill(0);
    }

    /// Apply queued deposits, then diffuse and evaporate every channel whose
    /// bit is set in `channel_mask`. Deposits of other channels are dropped.
    pub fn update(&mut self, params: &Params, dt: f32, channel_mask: u32) {
        let keep = (-params.evaporation * dt).exp();
        let d = (params.diffusion * dt).clamp(0.0, 1.0);
        let cap = params.field_cap;
        let (w, h) = (self.layout.w as usize, self.layout.h as usize);
        let n = w * h;
        for ch in 0..CHANNELS {
            let r = ch * n..(ch + 1) * n;
            if channel_mask & (1 << ch) == 0 {
                self.deposit[r].fill(0);
                continue;
            }
            // Apply deposits (one thread per cell on the GPU; part of the
            // same kernel there, done in place here because each cell only
            // touches itself).
            for (v, dep) in self.value[r.clone()].iter_mut().zip(self.deposit[r.clone()].iter_mut()) {
                *v = (*v + *dep as f32 / DEPOSIT_SCALE).min(cap);
                *dep = 0;
            }
            let src = &self.value[r.clone()];
            let dst = &mut self.tmp[r.clone()];
            for y in 0..h {
                let up = if y > 0 { y - 1 } else { y };
                let down = if y + 1 < h { y + 1 } else { y };
                for x in 0..w {
                    let left = if x > 0 { x - 1 } else { x };
                    let right = if x + 1 < w { x + 1 } else { x };
                    let c = src[y * w + x];
                    let avg = 0.25 * (src[up * w + x] + src[down * w + x] + src[y * w + left] + src[y * w + right]);
                    dst[y * w + x] = ((1.0 - d) * c + d * avg) * keep;
                }
            }
        }
        // Only processed channels were written into `tmp`; copy the others
        // across so the swap keeps them (they are zero unless a colony was
        // just deactivated, and then they are cleared by the caller).
        for ch in 0..CHANNELS {
            if channel_mask & (1 << ch) == 0 {
                let r = ch * n..(ch + 1) * n;
                self.tmp[r.clone()].copy_from_slice(&self.value[r]);
            }
        }
        std::mem::swap(&mut self.value, &mut self.tmp);
    }
}

/// Fixed-point deposit amount (round to nearest, negative clamped to 0).
#[inline]
pub fn quantise(amount: f32) -> u32 {
    (amount * DEPOSIT_SCALE + 0.5).max(0.0) as u32
}

/// View field values as bytes for GPU upload.
pub fn field_as_bytes(v: &[f32]) -> &[u8] {
    // SAFETY: f32 has no padding; any byte pattern is a valid [u8].
    unsafe { std::slice::from_raw_parts(v.as_ptr().cast::<u8>(), std::mem::size_of_val(v)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params(evaporation: f32, diffusion: f32) -> Params {
        Params { evaporation, diffusion, field_cap: 1e9, ..Params::default() }
    }

    fn seeded(layout: FieldLayout) -> Field {
        let mut f = Field::new(layout);
        // A spot in the middle, one on an edge and one in a corner.
        let h = layout.half;
        f.deposit(0, 0.0, 0.0, 3.0);
        f.deposit(0, -h + 0.1, 0.3, 1.5);
        f.deposit(0, h - 0.1, h - 0.1, 0.75);
        f.deposit(3, 1.0, 2.0, 2.0);
        f
    }

    #[test]
    fn diffusion_conserves_mass() {
        let layout = FieldLayout::new(10.0, 1.0);
        let mut f = seeded(layout);
        let p = params(0.0, 0.5);
        f.update(&p, crate::SIM_DT, 0xff);
        let (a0, b0) = (f.total(0), f.total(3));
        assert!((a0 - 5.25).abs() < 1e-4, "{a0}");
        for _ in 0..600 {
            f.update(&p, crate::SIM_DT, 0xff);
        }
        assert!((f.total(0) - a0).abs() < 1e-3 * a0, "{} vs {a0}", f.total(0));
        assert!((f.total(3) - b0).abs() < 1e-3 * b0);
        // It actually spread.
        assert!(f.channel(0).iter().filter(|&&v| v > 1e-6).count() > 50);
    }

    #[test]
    fn evaporation_decays_exponentially() {
        let layout = FieldLayout::new(10.0, 1.0);
        let mut f = seeded(layout);
        let p = params(0.1, 0.3);
        f.update(&p, crate::SIM_DT, 0xff);
        let a0 = f.total(0);
        let steps = 300;
        for _ in 0..steps {
            f.update(&p, crate::SIM_DT, 0xff);
        }
        let expected = a0 * (-0.1f64 * steps as f64 / 60.0).exp();
        assert!((f.total(0) - expected).abs() < 1e-3 * expected, "{} vs {expected}", f.total(0));
    }

    #[test]
    fn deposits_are_order_independent_and_quantised() {
        let layout = FieldLayout::new(10.0, 1.0);
        let amounts = [0.013f32, 0.5, 1e-3, 0.0333, 0.25];
        let mut a = Field::new(layout);
        let mut b = Field::new(layout);
        for &v in &amounts {
            a.deposit(1, 0.2, 0.2, v);
        }
        for &v in amounts.iter().rev() {
            b.deposit(1, 0.2, 0.2, v);
        }
        let p = params(0.0, 0.0);
        a.update(&p, crate::SIM_DT, 0xff);
        b.update(&p, crate::SIM_DT, 0xff);
        assert_eq!(a.values(), b.values());
        let sum: f32 = amounts.iter().sum();
        assert!((a.total(1) as f32 - sum).abs() < amounts.len() as f32 / DEPOSIT_SCALE);
    }

    #[test]
    fn inactive_channels_untouched() {
        let layout = FieldLayout::new(5.0, 1.0);
        let mut f = Field::new(layout);
        f.deposit(0, 0.0, 0.0, 1.0);
        f.deposit(2, 0.0, 0.0, 1.0);
        f.update(&params(0.0, 0.0), crate::SIM_DT, 0b11);
        assert!(f.total(0) > 0.99);
        assert_eq!(f.total(2), 0.0);
    }

    #[test]
    fn layout_covers_world() {
        let l = FieldLayout::new(100.0, 1.0);
        assert_eq!((l.w, l.h), (200, 200));
        assert_eq!(l.index(-100.0, -100.0), 0);
        assert_eq!(l.index(100.0, 100.0), l.cells() - 1);
        let big = FieldLayout::new(2000.0, 1.0);
        assert_eq!(big.w, FIELD_MAX_SIDE);
    }
}
