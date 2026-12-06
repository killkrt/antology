//! CPU reference model of the Antology simulation.
//!
//! M1: placeholder only (the crate exists so the workspace layout and the
//! wasm build are settled). M2 fills it with the world, ants, pheromones and
//! the contact solver (`docs/MILESTONES.md` § M2). Rules:
//! - no dependencies (no wgpu / winit);
//! - parallel-update design: read the previous state, write the new state;
//! - every rule here is the reference for its WGSL port.

/// Fixed simulation step in seconds: one step per rendered frame at 60 Hz,
/// time acceleration = several steps per frame (`CLAUDE.md` conventions).
pub const SIM_DT: f32 = 1.0 / 60.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sim_dt_is_one_sixtieth() {
        assert!((SIM_DT * 60.0 - 1.0).abs() < 1e-6);
    }
}
