//! Behaviour and solver parameters. One struct for every rule; the fields
//! marked F11 are the user-facing live sliders (PRODUCT §5), global for all
//! colonies. M4 mirrors this struct in a GPU uniform.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Params {
    // --- F11 (user-facing) -------------------------------------------------
    /// F11 "ant speed": mean walking speed (world units / s). Each ant walks
    /// at `speed * (1 +- SPEED_SPREAD)` (fixed per slot).
    pub speed: f32,
    /// F11 "trail evaporation": field decay rate (1 / s).
    pub evaporation: f32,
    /// F11 "trail diffusion": 4-neighbour blur rate (1 / s).
    pub diffusion: f32,
    /// F11 "deposit strength": deposit per second at full intensity.
    pub deposit: f32,
    /// F11 "sensing distance": sensor distance ahead of the ant (world units).
    pub sense_dist: f32,
    /// F11 "sensing angle": half-angle between the centre and side sensors (rad).
    pub sense_angle: f32,
    /// F11 "wander randomness": random steering (rad / s per unit of uniform
    /// noise in [-0.5, 0.5]).
    pub wander: f32,
    /// F11 "auto-refill food": empty and depleted piles grow back to their
    /// authored amount.
    pub auto_refill: bool,

    // --- internal tuning (not exposed as sliders) -------------------------
    /// Seconds for an auto-refilled pile to grow from empty to its authored
    /// amount.
    pub refill_time: f32,
    /// Maximum steering rate (rad / s) towards a trail or a seen target.
    pub turn_rate: f32,
    /// Path integration: a carrying ant that does not see its nest turns
    /// towards it at up to this rate (rad / s), on top of trail following.
    /// Real foragers know the way home; without it the to-home channel,
    /// which every searching ant writes, saturates and carries no direction.
    pub homing: f32,
    /// A target circle (food pile, own nest) is "seen" within `r + see_dist`:
    /// the ant then steers straight at it.
    pub see_dist: f32,
    /// Deposit intensity = `exp(-timer * trail_decay)`: trails are strongest
    /// near the target the ant last reached.
    pub trail_decay: f32,
    /// Per-cell pheromone cap.
    pub field_cap: f32,
    /// Minimum sensed value that causes steering.
    pub sense_threshold: f32,
    /// Velocity blending coefficient per step (Weiss et al. 2017, eq. 1):
    /// `v_b = (1 - blend) v + blend v_pref`. The velocity `v` is the
    /// displacement the solver allowed last step, so a blocked ant pushes
    /// with only `blend` of its speed. Paper value 0.0385.
    pub blend: f32,
    /// Long-range collision constraint with the tangential avoidance model
    /// (Weiss et al. 2017, sections 4.4 - 4.5; `sim` module docs): ants ahead
    /// within `look_range` whose predicted time to collision is below
    /// `look_horizon` (s) shift the predicted position sideways by
    /// `look_strength` times the tangential part of the pair's relative
    /// displacement, weighted by `exp(-tau^2 / look_horizon)`.
    /// `look_strength = 0` turns it off.
    pub look_range: f32,
    pub look_horizon: f32,
    pub look_strength: f32,
    /// A searching ant blocked for longer than this (s) gives up: it turns
    /// back and walks away for `retreat_time * (0.5 .. 1.5)` seconds,
    /// ignoring food and trails.
    pub give_up_after: f32,
    pub retreat_time: f32,
    /// Mass of a carrying ant relative to a searching one (1): corrections
    /// of a pair (avoidance and contacts) are split by inverse mass, so
    /// unloaded ants make way for loaded ones.
    pub carrier_mass: f32,
    /// Contact iterations per step that move both the current and the
    /// predicted position (they remove existing overlap without creating
    /// velocity). Paper value 1.
    pub stability_iterations: u32,
    /// Contact iterations per step on the predicted position. Paper value 6.
    pub iterations: u32,
    /// Relaxation factor of the averaged Jacobi correction ("delta averaging
    /// coefficient"). Paper value 1.2.
    pub omega: f32,
}

/// Per-ant speed spread around `Params::speed` (fraction).
pub const SPEED_SPREAD: f32 = 0.25;

impl Default for Params {
    fn default() -> Self {
        Self {
            speed: 2.25,
            evaporation: 0.05,
            diffusion: 0.2,
            deposit: 1.0,
            sense_dist: 2.5,
            sense_angle: 0.6,
            wander: 8.0,
            auto_refill: false,
            refill_time: 60.0,
            turn_rate: 5.0,
            homing: 1.5,
            see_dist: 5.0,
            trail_decay: 0.03,
            field_cap: 5.0,
            sense_threshold: 0.002,
            blend: 0.0385,
            look_range: 6.0,
            look_horizon: 1.0,
            look_strength: 0.3,
            give_up_after: 1.0,
            retreat_time: 4.0,
            carrier_mass: 3.0,
            stability_iterations: 1,
            iterations: 6,
            omega: 1.2,
        }
    }
}
