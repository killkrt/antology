//! CPU reference model of the Antology simulation (milestone M2).
//!
//! Every simulation rule is written here first and ported to WGSL second
//! (`CLAUDE.md` conventions); this crate is also the reference for the
//! headless CPU-vs-GPU diff (M4) and the CPU debug backend (M3).
//!
//! Rules for this crate:
//! - no dependencies (no wgpu / winit): it builds for native,
//!   `wasm32-unknown-unknown` (inside the app) and `wasm32-wasip1` (headless
//!   V8 benchmark);
//! - parallel-update design: every stage reads the previous state and writes
//!   a new state, so that one GPU thread per ant / cell computes the same
//!   result (`sim` module docs list the stages);
//! - integer accumulation where many writers meet (pheromone deposits, food
//!   claims, deliveries): fixed-point `u32` sums are order-independent, so the
//!   GPU port can use `atomicAdd` and still match.
//!
//! Units: world units = ant lengths; the simulation plane is (x, y), rendered
//! as (x, z). Heading: forward = (cos h, sin h). Time in seconds.

pub mod ant;
pub mod field;
pub mod food;
pub mod grid;
pub mod params;
pub mod population;
pub mod rng;
pub mod scenario;
pub mod sim;
pub mod stats;

pub use ant::{Ant, ants_as_bytes};
pub use field::{Field, FieldLayout};
pub use food::{MAX_PILE_AMOUNT, PileEdit};
pub use grid::Grid;
pub use params::Params;
pub use population::Population;
pub use scenario::{Circle, ColonySpec, FoodSpec, Scenario};
pub use sim::{Sim, StageTimes};
pub use stats::{ContactStats, measure_contacts};

/// Fixed simulation step in seconds: one step per rendered frame at 60 Hz,
/// time acceleration = several steps per frame (`CLAUDE.md` conventions).
pub const SIM_DT: f32 = 1.0 / 60.0;

/// Contact disc radius (ant body is ~1 long, ~0.3 wide; legs overlap visually).
pub const ANT_RADIUS: f32 = 0.3;
/// Two ants overlap when their centres are closer than this (one diameter).
pub const CONTACT_DIST: f32 = 2.0 * ANT_RADIUS;
/// World units per full gait cycle (render-only gait phase).
pub const STRIDE: f32 = 0.6;

/// Maximum number of colonies per scenario (PRODUCT §2, owner decision).
pub const MAX_COLONIES: usize = 4;
/// Pheromone channels per colony (T6): the field holds `MAX_COLONIES * 2`
/// channels, channel index = `colony * CHANNELS_PER_COLONY + kind`.
pub const CHANNELS_PER_COLONY: usize = 2;
/// Total pheromone channels allocated (always all colonies, T6).
pub const CHANNELS: usize = MAX_COLONIES * CHANNELS_PER_COLONY;
/// Channel kind deposited by searching ants and followed by carrying ants.
pub const TO_HOME: usize = 0;
/// Channel kind deposited by carrying ants and followed by searching ants.
pub const TO_FOOD: usize = 1;

/// Maximum number of food piles in one scenario (fixed-size GPU array).
pub const MAX_FOOD_PILES: usize = 64;
/// Food units per square world unit of a pile: a pile's radius follows its
/// remaining amount, `r = sqrt(amount / (pi * FOOD_DENSITY))`.
pub const FOOD_DENSITY: f32 = 50.0;
/// Smallest pick-up radius of a non-empty pile, so that the last units stay
/// reachable.
pub const FOOD_MIN_RADIUS: f32 = 0.5;

/// Fixed-point scale of pheromone deposits: one deposit unit = `1 / DEPOSIT_SCALE`.
/// Deposits are summed as `u32` (GPU: `atomicAdd`), which makes the sum
/// independent of the order of the writers. Worst case per cell and step at
/// 50k ants is far below `u32::MAX / DEPOSIT_SCALE` (65,536 field units).
pub const DEPOSIT_SCALE: f32 = 65_536.0;

/// Default pheromone field cell size in world units (one ant length).
pub const FIELD_CELL: f32 = 1.0;
/// The pheromone field is capped at this many cells per side; above it the
/// cell grows.
pub const FIELD_MAX_SIDE: u32 = 1024;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sim_dt_is_one_sixtieth() {
        assert!((SIM_DT * 60.0 - 1.0).abs() < 1e-6);
    }

    #[test]
    fn deposit_headroom() {
        // 50k ants all depositing full intensity into one cell in one step
        // must not overflow the u32 accumulator.
        let worst = 50_000.0 * Params::default().deposit * SIM_DT * DEPOSIT_SCALE;
        assert!(worst < u32::MAX as f32);
    }
}
