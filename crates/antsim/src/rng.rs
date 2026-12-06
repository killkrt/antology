//! Stateless hash-based randomness and angle helpers. Everything random in
//! the simulation is a pure function of (seed, slot, step), so one GPU thread
//! per ant reproduces it (`pcg` is the same function as in the WGSL shaders).

/// PCG-style 32-bit hash (same function as `pcg` in the spike WGSL shaders).
#[inline]
pub fn pcg(v: u32) -> u32 {
    let s = v.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
    let w = ((s >> ((s >> 28) + 4)) ^ s).wrapping_mul(277_803_737);
    (w >> 22) ^ w
}

/// Hash of two values.
#[inline]
pub fn hash2(a: u32, b: u32) -> u32 {
    pcg(a ^ pcg(b))
}

/// Hash of three values.
#[inline]
pub fn hash3(a: u32, b: u32, c: u32) -> u32 {
    pcg(a ^ pcg(b ^ pcg(c)))
}

/// Uniform in [0, 1) from a hash (24 bits of mantissa).
#[inline]
pub fn unit(h: u32) -> f32 {
    (h >> 8) as f32 / 16_777_216.0
}

/// Wrap an angle to [-pi, pi).
#[inline]
pub fn wrap_pi(a: f32) -> f32 {
    let tau = std::f32::consts::TAU;
    a - tau * ((a + std::f32::consts::PI) / tau).floor()
}

/// Wrap an angle to [0, 2pi).
#[inline]
pub fn wrap_tau(a: f32) -> f32 {
    let tau = std::f32::consts::TAU;
    a - tau * (a / tau).floor()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_range() {
        for i in 0..10_000u32 {
            let u = unit(pcg(i));
            assert!((0.0..1.0).contains(&u));
        }
    }

    #[test]
    fn wrap_ranges() {
        for k in -50..50 {
            let a = k as f32 * 0.37;
            let p = wrap_pi(a);
            let t = wrap_tau(a);
            assert!((-std::f32::consts::PI..std::f32::consts::PI + 1e-6).contains(&p));
            assert!((0.0..std::f32::consts::TAU + 1e-6).contains(&t));
            assert!((p.sin() - a.sin()).abs() < 1e-4 && (t.cos() - a.cos()).abs() < 1e-4);
        }
    }
}
