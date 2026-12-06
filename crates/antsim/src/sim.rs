//! The simulation step. Every stage is written as "one independent update
//! per ant (or per cell / pile), reading the previous state", which is how
//! the WGSL port runs it (one thread each).
//!
//! The motion core is Algorithm 1 of Weiss, Litteneker, Jiang, Terzopoulos,
//! "Position-Based Multi-Agent Dynamics for Real-Time Crowd Simulation" (MIG
//! 2017, https://arxiv.org/abs/1802.02673), with the additions of Pezzza's
//! ant simulation (heavier carrying ants, nest growing with the population,
//! long-range search limited to the field of view and to half the ants per
//! step). The fix for the spike's crowd compression (spike `LESSONS.md` L14)
//! is in it: an ant's velocity is **the displacement the solver allowed last
//! step**, and each step it only moves a fraction `blend` towards the
//! velocity it wants. A blocked ant therefore has a velocity near zero and
//! pushes with `blend` (4 %) of its speed, where the spike re-applied the
//! full speed into the crowd every step.
//!
//! One step (`SIM_DT`), in order:
//! 1. **spawn**: per slot, compare the control word with the ant's spawn word
//!    (`population`); respawn around the colony's nest or die.
//! 2. **behaviour** (reads `ants`, the field, the long-range grid and the
//!    food piles as they were at the start of the step; writes `next`,
//!    deposits, food claims, deliveries):
//!    - ants inside the nest wait and come out (`NEST_STAY_MIN`);
//!    - steering of the heading (seen target / path integration towards the
//!      nest while carrying / three-point trail sensing / wander), giving up
//!      when blocked (`Params::give_up_after`), arrival at food or nest,
//!      deposit;
//!    - preferred velocity = walking speed along the heading; blended
//!      velocity `v_b = (1 - blend) v + blend v_pref` and predicted position
//!      `x* = x + dt v_b` (paper eq. 1, Algorithm 1 l. 1-5);
//!    - **long-range constraint with tangential avoidance** (paper 4.4, 4.5),
//!      added to `x*`: `long_range` below.
//! 3. **grid**: counting sort of the predicted positions (contact grid).
//! 4. **contacts**: Jacobi non-penetration (ants by inverse mass, solid
//!    discs and walls with infinite mass), averaged corrections scaled by
//!    `omega`: `stability_iterations` passes on the current positions, whose
//!    corrections move `x` and `x*` alike (existing overlap is removed
//!    without becoming velocity), then `iterations` passes on `x*` only
//!    (Algorithm 1 l. 9-21).
//! 5. **finish**: hard clamp to solid discs and walls, velocity
//!    `v = (x* - x) / dt` clamped to the ant's walking speed, blocked timer,
//!    gait phase; `next` becomes the current state (Algorithm 1 l. 22-27).
//! 6. **field**: apply deposits, diffuse, evaporate (`field` module).
//! 7. **food**: subtract claimed units, auto-refill.
//!
//! User edits of the authored state (food piles `edit_pile`, population
//! `set_population`, parameters `set_params`) are applied between steps.
//!
//! Strict collisions between all ants on the surface (owner decision): no
//! pair passes through each other. Algorithm 1 alone then gridlocks at 10k
//! ants (measured, `docs/PROGRESS.md` M2): the rules that keep the traffic
//! moving are behaviour, not collision exceptions: ants go inside the nest
//! and come out where the rim is free (`NEST_STAY_MIN`, `NEST_REENTER`), and
//! blocked searchers give up for a while (`Params::give_up_after`).
//!
//! Deviations from the paper, on purpose:
//! - no acceleration clamp (it would keep a just-blocked ant pushing for a
//!   few steps); speed clamp only;
//! - no friction and no XSPH viscosity (paper 4.2, 4.3): not needed for the
//!   M2 criteria, and each costs a neighbour pass;
//! - the long-range constraint is evaluated once per step on the previous
//!   state instead of inside every solver iteration (as Pezzza does), and its
//!   corrections are normalised by the summed weights instead of the
//!   constraint count (`long_range`).
//!
//! Order dependence: sums over neighbours are order-independent up to float
//! rounding; deposits, claims and deliveries are integer sums. The only
//! order-dependent choice is *which* ants win the last units of a nearly
//! empty pile (claims are granted in slot order here, in arbitrary order on
//! the GPU); the number of units taken is the same.

use crate::ant::{Ant, FLAG_CARRYING, FLAG_INSIDE};
use crate::field::{Field, FieldLayout, quantise};
use crate::food::{PileEdit, apply_pile_edit};
use crate::grid::Grid;
use crate::params::{Params, SPEED_SPREAD};
use crate::population::{CONTROL_DEAD, Population, control_alive, control_colony};
use crate::rng::{hash2, hash3, pcg, unit, wrap_pi, wrap_tau};
use crate::scenario::{Circle, ColonySpec, FoodSpec, Scenario, food_radius};
use crate::{
    ANT_RADIUS, CHANNELS_PER_COLONY, CONTACT_DIST, FIELD_CELL, MAX_COLONIES, MAX_FOOD_PILES, SIM_DT, STRIDE, TO_FOOD,
    TO_HOME,
};

/// Spawned ants are scattered uniformly over a ring around the nest that
/// holds them at this packing fraction (so a large population does not appear
/// as one overlapping blob).
pub const SPAWN_PACKING: f32 = 0.3;

/// Cell size of the contact grid: the contact distance plus a margin, so
/// that pairs that come into contact during the solver iterations (the grid
/// is built once per step, on the predicted positions) are still found in
/// the 3 x 3 cells.
pub const CONTACT_CELL: f32 = CONTACT_DIST * 1.25;
/// Cell size of the long-range grid (world units).
pub const LOOK_CELL: f32 = 2.0;
/// The long-range constraint is evaluated for one ant in `LOOK_STRIDE` per
/// step (slot + step parity), with its correction multiplied by
/// `LOOK_STRIDE` (Pezzza: predicted collisions are tens of steps away).
pub const LOOK_STRIDE: usize = 2;

/// The nest grows with the colony: effective radius =
/// `max(authored radius, NEST_GROWTH * sqrt(population))` (10 at 10k ants).
/// The rim is where ants deliver, so its length has to follow the traffic
/// (Pezzza: a fixed nest is a massive bottleneck).
pub const NEST_GROWTH: f32 = 0.1;
/// Searching ants ignore trails within this many nest radii of their own
/// nest: every to-food trail ends there, so the field peaks at the nest and
/// would pull searchers back in.
pub const NEST_NO_TRAIL: f32 = 2.0;
/// Nests and non-empty food piles are solid discs; an ant delivers / picks
/// up when its body is within this distance of touching the disc.
pub const REACH: f32 = 0.15;
/// A delivering ant goes inside the nest (underground, `FLAG_INSIDE`) and
/// comes out again at the rim, walking outward, once it has stayed
/// `NEST_STAY_MIN + NEST_STAY_SPREAD * u` seconds (`u` in [0, 1) fixed per
/// slot) **and** the exit point is free: no ant on the surface within
/// `NEST_EXIT_CLEAR` of it. Each step it tries one point, at a random angle
/// within `NEST_EXIT_SPREAD + NEST_EXIT_WIDEN * (seconds waited)` radians of
/// where it went in (so it first tries to rejoin its trail, then anywhere).
///
/// Why: with a solid rim and strict collisions, the ants that have delivered
/// are held against the rim by the ones arriving behind them and the rim
/// becomes a dead end (measured at 10k: one ring delivers, then gridlock).
/// This way the nest always absorbs arrivals, and the colony keeps ants
/// inside while its surroundings are crowded.
///
/// A searching ant that is blocked for `NEST_REENTER` seconds (or has given
/// up) while touching its own nest goes back inside: otherwise the ants
/// that just came out, held against the rim by the arriving crowd, line the
/// whole rim and nothing can be delivered (measured at 10k).
pub const NEST_REENTER: f32 = 0.5;
pub const NEST_STAY_MIN: f32 = 1.0;
pub const NEST_STAY_SPREAD: f32 = 2.0;
pub const NEST_EXIT_SPREAD: f32 = 0.5;
pub const NEST_EXIT_WIDEN: f32 = 1.0;
pub const NEST_EXIT_CLEAR: f32 = 1.0;
/// An ant moving slower than this fraction of its walking speed counts as
/// blocked: `Ant::blocked` grows by the step; while it moves faster, the
/// value falls by `BLOCKED_DECAY` times the step.
pub const BLOCKED_SPEED: f32 = 0.5;
pub const BLOCKED_DECAY: f32 = 2.0;

/// Per-stage wall time of the last step, in milliseconds.
#[derive(Clone, Copy, Debug, Default)]
pub struct StageTimes {
    pub spawn: f64,
    pub behaviour: f64,
    pub grid: f64,
    pub contacts: f64,
    pub finish: f64,
    pub field: f64,
    pub food: f64,
}

impl StageTimes {
    pub fn total(&self) -> f64 {
        self.spawn + self.behaviour + self.grid + self.contacts + self.finish + self.field + self.food
    }
}

/// Simulated state of one food pile (remaining food lives with the
/// simulation, T1; the authored amount comes from the scenario).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FoodPile {
    pub x: f32,
    pub y: f32,
    pub authored: u32,
    pub remaining: u32,
}

impl FoodPile {
    pub fn circle(&self) -> Circle {
        Circle { x: self.x, y: self.y, r: food_radius(self.remaining) }
    }
}

#[derive(Clone)]
pub struct Sim {
    scenario: Scenario,
    ants: Vec<Ant>,
    next: Vec<Ant>,
    /// Current positions `x` of this step (moved by the stability passes).
    cur: Vec<[f32; 2]>,
    /// Predicted positions `x*`, ping-pong buffers of the Jacobi passes.
    pos_a: Vec<[f32; 2]>,
    pos_b: Vec<[f32; 2]>,
    /// Contact grid (cell `CONTACT_CELL`), built on the predicted positions.
    grid: Grid,
    /// Long-range grid (cell `LOOK_CELL`), built on the current positions.
    look_grid: Grid,
    field: Field,
    population: Population,
    /// Effective nest of each colony (`NEST_GROWTH`).
    nests: Vec<Circle>,
    spawn_radius: [f32; MAX_COLONIES],
    food: Vec<FoodPile>,
    claims: Vec<u32>,
    /// Solid discs this step (nests and non-empty food piles), radius
    /// inflated by `ANT_RADIUS` (ant centres stay outside).
    obstacles: Vec<Circle>,
    delivered: [u64; MAX_COLONIES],
    step: u32,
    pub times: StageTimes,
    /// Stress mode for the crowd test and benchmark: every ant walks to its
    /// nest centre forever (no pick-up, no delivery). Worst case for contacts.
    pub crush: bool,
}

impl Sim {
    /// Build the simulation for `scenario` with `capacity` ant slots (the
    /// device-class cap; at least the scenario's total population).
    pub fn new(scenario: Scenario, capacity: usize) -> Result<Self, String> {
        scenario.validate()?;
        let total = scenario.total_population() as usize;
        if total > capacity {
            return Err(format!("population {total} exceeds capacity {capacity}"));
        }
        let layout = FieldLayout::new(scenario.half, FIELD_CELL);
        let food: Vec<FoodPile> = scenario
            .food
            .iter()
            .map(|f| FoodPile { x: f.x, y: f.y, authored: f.amount, remaining: f.amount })
            .collect();
        let mut sim = Self {
            ants: vec![Ant::default(); capacity],
            next: vec![Ant::default(); capacity],
            cur: vec![[0.0; 2]; capacity],
            pos_a: vec![[0.0; 2]; capacity],
            pos_b: vec![[0.0; 2]; capacity],
            grid: Grid::new(scenario.half, capacity, CONTACT_CELL),
            look_grid: Grid::new(scenario.half, capacity, LOOK_CELL),
            field: Field::new(layout),
            population: Population::new(capacity),
            nests: Vec::new(),
            spawn_radius: [0.0; MAX_COLONIES],
            claims: vec![0; food.len()],
            obstacles: Vec::new(),
            food,
            delivered: [0; MAX_COLONIES],
            step: 0,
            times: StageTimes::default(),
            crush: false,
            scenario,
        };
        for c in 0..sim.scenario.colonies.len() {
            sim.population.set(c, sim.scenario.colonies[c].population);
        }
        sim.refresh_nests();
        // Spawn the initial population now, so that the state can be read
        // before the first step.
        sim.spawn();
        Ok(sim)
    }

    // --- edits (authored state, T1) ----------------------------------------

    /// Set a colony's population; returns the population actually set
    /// (limited by the free slots). New ants appear at the nest at the next
    /// step, removed ants disappear at the next step.
    pub fn set_population(&mut self, colony: usize, population: u32) -> u32 {
        assert!(colony < self.scenario.colonies.len(), "no colony {colony}");
        let n = self.population.set(colony, population);
        self.scenario.colonies[colony].population = n;
        self.refresh_nests();
        n
    }

    fn refresh_nests(&mut self) {
        self.nests.clear();
        self.nests.extend(self.scenario.colonies.iter().map(effective_nest));
    }

    pub fn set_params(&mut self, params: Params) {
        self.scenario.params = params;
    }

    /// Apply one food edit to pile slot `k` (`food` module). The slot list
    /// grows to reach `k`, and free slots at its end are dropped, here and in
    /// the scenario (the GPU backend keeps the same slot count).
    pub fn edit_pile(&mut self, k: usize, edit: PileEdit) {
        assert!(k < MAX_FOOD_PILES, "pile slot {k} out of range");
        if k >= self.food.len() {
            self.food.resize(k + 1, FoodPile { x: 0.0, y: 0.0, authored: 0, remaining: 0 });
            self.claims.resize(k + 1, 0);
        }
        apply_pile_edit(&mut self.food[k], edit);
        while self.food.last().is_some_and(FoodPile::is_free) {
            self.food.pop();
        }
        self.claims.truncate(self.food.len());
        self.scenario.food = self.food.iter().map(|f| FoodSpec { x: f.x, y: f.y, amount: f.authored }).collect();
    }

    // --- read access -------------------------------------------------------

    pub fn scenario(&self) -> &Scenario {
        &self.scenario
    }

    pub fn params(&self) -> &Params {
        &self.scenario.params
    }

    /// All ant slots (dead slots included, `alive()` false).
    pub fn ants(&self) -> &[Ant] {
        &self.ants
    }

    pub fn field(&self) -> &Field {
        &self.field
    }

    /// Effective nest of a colony: the authored position, the radius grown
    /// with the population (`NEST_GROWTH`). This is the disc to draw.
    pub fn nest(&self, colony: usize) -> Circle {
        self.nests[colony]
    }

    pub fn population(&self) -> &Population {
        &self.population
    }

    pub fn food(&self) -> &[FoodPile] {
        &self.food
    }

    pub fn food_remaining(&self) -> u64 {
        self.food.iter().map(|f| f.remaining as u64).sum()
    }

    pub fn delivered(&self, colony: usize) -> u64 {
        self.delivered[colony]
    }

    pub fn delivered_total(&self) -> u64 {
        self.delivered.iter().sum()
    }

    pub fn steps(&self) -> u32 {
        self.step
    }

    pub fn live_count(&self) -> usize {
        self.ants.iter().filter(|a| a.alive()).count()
    }

    /// Ants inside their nest (alive, not on the surface).
    pub fn inside_count(&self) -> usize {
        self.ants.iter().filter(|a| a.alive() && a.inside()).count()
    }

    pub fn carrying_count(&self) -> usize {
        self.ants.iter().filter(|a| a.alive() && a.carrying()).count()
    }

    /// Overlap statistics of the current state (all pairs of live ants).
    pub fn contact_stats(&self) -> crate::ContactStats {
        crate::stats::measure_contacts(&self.ants, self.scenario.half)
    }

    /// Bit mask of the pheromone channels of existing colonies.
    pub fn channel_mask(&self) -> u32 {
        let per = (1u32 << CHANNELS_PER_COLONY) - 1;
        (0..self.scenario.colonies.len()).fold(0, |m, c| m | per << (c * CHANNELS_PER_COLONY))
    }

    /// Walking speed of a slot (fixed per slot and seed).
    #[inline]
    pub fn ant_speed(&self, slot: usize) -> f32 {
        let u = unit(hash2(self.scenario.seed ^ 0x9e37_79b9, slot as u32));
        self.scenario.params.speed * (1.0 + SPEED_SPREAD * (2.0 * u - 1.0))
    }

    // --- the step ------------------------------------------------------------

    /// Advance one step of `SIM_DT`. `now_ms` is a monotonic clock in
    /// milliseconds for the stage timers (passed in because
    /// `std::time::Instant` does not exist on wasm32-unknown-unknown; pass
    /// `&|| 0.0` when timing is not needed).
    pub fn step(&mut self, now_ms: &dyn Fn() -> f64) {
        let dt = SIM_DT;
        let t0 = now_ms();
        self.spawn();
        let t1 = now_ms();
        self.behaviour(dt);
        let t2 = now_ms();
        self.grid.build(&self.next);
        let t3 = now_ms();
        self.contacts(dt);
        let t4 = now_ms();
        self.finish(dt);
        let t5 = now_ms();
        self.field.update(&self.scenario.params, dt, self.channel_mask());
        let t6 = now_ms();
        self.update_food(dt);
        let t7 = now_ms();
        self.step = self.step.wrapping_add(1);
        self.times = StageTimes {
            spawn: t1 - t0,
            behaviour: t2 - t1,
            grid: t3 - t2,
            contacts: t4 - t3,
            finish: t5 - t4,
            field: t6 - t5,
            food: t7 - t6,
        };
    }

    /// Stage 1: respawn or kill slots whose control word changed.
    fn spawn(&mut self) {
        let spawned = self.population.take_spawned();
        for (c, &k) in spawned.iter().enumerate() {
            if k > 0 {
                self.spawn_radius[c] = spawn_radius(self.nests[c], k);
            }
        }
        let wall = self.scenario.half - ANT_RADIUS;
        for slot in 0..self.ants.len() {
            let word = self.population.control()[slot];
            if self.ants[slot].slot_word == word {
                continue;
            }
            if !control_alive(word) {
                self.ants[slot] = Ant { slot_word: CONTROL_DEAD, ..Ant::default() };
                continue;
            }
            let c = control_colony(word);
            let nest = self.nests[c];
            let h = hash3(self.scenario.seed, slot as u32, word);
            // Uniform over the ring between the nest rim and the spawn radius.
            let (r0, r1) = (nest.r + ANT_RADIUS, self.spawn_radius[c]);
            let r = (r0 * r0 + (r1 * r1 - r0 * r0) * unit(h)).sqrt();
            let a = unit(pcg(h ^ 0x68e3_1da4)) * std::f32::consts::TAU;
            let x = (nest.x + r * a.cos()).clamp(-wall, wall);
            let y = (nest.y + r * a.sin()).clamp(-wall, wall);
            self.ants[slot] = Ant {
                pos: [x, y],
                vel: [0.0, 0.0],
                // Facing away from the nest: new ants walk out.
                heading: a,
                phase: unit(pcg(h ^ 0x1b56_c4e9)) * std::f32::consts::TAU,
                // As if the ant had walked out of the nest: gives the first
                // to-home deposits a gradient.
                timer: (r - nest.r).max(0.0) / self.ant_speed(slot),
                blocked: 0.0,
                flags: Ant::make_flags(true, false, c),
                slot_word: word,
            };
        }
    }

    /// Stage 2: behaviour of every live ant (reads `ants`, writes `next` with
    /// `pos` = predicted position `x*`).
    fn behaviour(&mut self, dt: f32) {
        let p = self.scenario.params;
        let wall = self.scenario.half - ANT_RADIUS;
        let max_turn = p.turn_rate * dt;
        let frame_seed = hash2(self.scenario.seed, self.step.wrapping_mul(0x85eb_ca6b).wrapping_add(0x1234));
        let piles: Vec<Circle> = self.food.iter().map(FoodPile::circle).collect();
        self.claims.fill(0);
        let inflate = |c: &Circle| Circle { r: c.r + ANT_RADIUS, ..*c };
        self.obstacles.clear();
        self.obstacles.extend(self.nests.iter().map(inflate));
        self.obstacles.extend(piles.iter().filter(|c| c.r > 0.0).map(inflate));
        let reach = ANT_RADIUS + REACH;
        let cells = self.field.layout.cells();
        let layout = self.field.layout;
        self.look_grid.build(&self.ants);
        let look = p.look_strength > 0.0 && p.look_horizon > 0.0 && p.look_range > CONTACT_DIST;
        let parity = self.step as usize % LOOK_STRIDE;
        let s_max = p.speed * (1.0 + SPEED_SPREAD);

        for i in 0..self.ants.len() {
            let a = self.ants[i];
            if !a.alive() {
                self.next[i] = a;
                continue;
            }
            let colony = a.colony();
            let nest = self.nests[colony];
            let [x, y] = a.pos;
            if a.inside() {
                // Underground: wait, then come out at the rim.
                let stay = NEST_STAY_MIN + NEST_STAY_SPREAD * unit(hash2(self.scenario.seed ^ 0x3c6e_f372, i as u32));
                let mut out = Ant { timer: a.timer + dt, ..a };
                if a.timer >= stay {
                    let spread = (NEST_EXIT_SPREAD + NEST_EXIT_WIDEN * (a.timer - stay)).min(std::f32::consts::PI);
                    let jitter = (unit(pcg(i as u32 ^ frame_seed ^ 0x2545_f491)) - 0.5) * 2.0 * spread;
                    let ang = (y - nest.y).atan2(x - nest.x) + jitter;
                    let r = nest.r + ANT_RADIUS;
                    let (ex, ey) = (nest.x + r * ang.cos(), nest.y + r * ang.sin());
                    let c = NEST_EXIT_CLEAR;
                    let mut free = true;
                    let ants = &self.ants;
                    self.look_grid.for_each_in_box(ex - c, ey - c, ex + c, ey + c, |j| {
                        let (dx, dy) = (ants[j].pos[0] - ex, ants[j].pos[1] - ey);
                        free &= dx * dx + dy * dy >= c * c;
                    });
                    if free {
                        // Walking out at full speed: the exit point is free
                        // again sooner.
                        // `pos` is the predicted position (one step out); the
                        // contact stage takes the exit point as the current
                        // position.
                        let s = self.ant_speed(i);
                        let v = [s * ang.cos(), s * ang.sin()];
                        out = Ant {
                            pos: [ex + v[0] * dt, ey + v[1] * dt],
                            vel: v,
                            heading: wrap_tau(ang),
                            timer: 0.0,
                            blocked: 0.0,
                            flags: a.flags & !FLAG_INSIDE,
                            ..a
                        };
                    }
                }
                self.next[i] = out;
                continue;
            }
            let mut h = a.heading;
            let mut carrying = a.carrying();
            let mut timer = a.timer;
            let mut vel = a.vel;
            let mut blocked = a.blocked;
            let rnd = unit(pcg(i as u32) ^ frame_seed);
            let s = self.ant_speed(i);
            // --- Giving up: a searching ant that has been blocked for
            // `give_up_after` turns back (anywhere within 90 degrees of the
            // opposite direction) and walks away for a while, ignoring food
            // and trails. This keeps the crowd around a food pile loose
            // enough for the loaded ants to get out.
            if !carrying && !self.crush && blocked > p.give_up_after {
                h += std::f32::consts::PI * (0.5 + unit(pcg(i as u32 ^ frame_seed ^ 0x51ed)));
                blocked = -p.retreat_time * (0.5 + unit(pcg(i as u32 ^ frame_seed ^ 0x77aa)));
            }
            let retreating = blocked < 0.0;

            // --- Steering.
            let target = if self.crush {
                Some(Circle { x: nest.x, y: nest.y, r: 0.0 })
            } else if carrying {
                Some(nest)
            } else {
                nearest(&piles, x, y)
            };
            h += (rnd - 0.5) * p.wander * dt;
            let target = if retreating { None } else { target };
            let seen = target.filter(|t| {
                let (dx, dy) = (t.x - x, t.y - y);
                let see = t.r + if self.crush { f32::INFINITY } else { p.see_dist };
                dx * dx + dy * dy <= see * see
            });
            if let Some(t) = seen {
                h += wrap_pi((t.y - y).atan2(t.x - x) - h).clamp(-max_turn, max_turn);
            } else if !retreating {
                if carrying {
                    let max_home = p.homing * dt;
                    h += wrap_pi((nest.y - y).atan2(nest.x - x) - h).clamp(-max_home, max_home);
                }
                let at_home = !carrying && {
                    let r = nest.r * NEST_NO_TRAIL;
                    (x - nest.x).powi(2) + (y - nest.y).powi(2) < r * r
                };
                let ch = colony * CHANNELS_PER_COLONY + if carrying { TO_HOME } else { TO_FOOD };
                let plane = &self.field.value[ch * cells..(ch + 1) * cells];
                let sense = |ang: f32| plane[layout.index(x + ang.cos() * p.sense_dist, y + ang.sin() * p.sense_dist)];
                // Proportional steering: turn towards the stronger side by
                // the normalised difference, so a saturated, noisy field
                // gives small turns and a trail edge a full turn.
                let (l, r) = (sense(h + p.sense_angle), sense(h - p.sense_angle));
                if !at_home && l + r > p.sense_threshold {
                    h += max_turn * (l - r) / (l + r);
                    // On a to-food trail, a searcher prefers the direction
                    // away from its nest (a trail itself has no direction,
                    // and all of them end at the nest).
                    if !carrying {
                        let max_out = p.homing * dt;
                        h += wrap_pi((y - nest.y).atan2(x - nest.x) - h).clamp(-max_out, max_out);
                    }
                }
            }
            // At a wall: reflect a heading that points out of the world.
            if (x >= wall - 1e-3 && h.cos() > 0.0) || (x <= -wall + 1e-3 && h.cos() < 0.0) {
                h = std::f32::consts::PI - h;
            }
            if (y >= wall - 1e-3 && h.sin() > 0.0) || (y <= -wall + 1e-3 && h.sin() < 0.0) {
                h = -h;
            }

            // --- Arrival at the target: the ant touches the solid disc,
            // stops, and turns back.
            let mut entered = 0;
            if !self.crush {
                let mut arrived = false;
                if carrying {
                    if (Circle { r: nest.r + reach, ..nest }).contains(x, y) {
                        // Delivered: the ant goes inside the nest.
                        self.delivered[colony] += 1;
                        carrying = false;
                        arrived = true;
                        entered = FLAG_INSIDE;
                    }
                } else if (retreating || blocked > NEST_REENTER)
                    && (Circle { r: nest.r + reach, ..nest }).contains(x, y)
                {
                    // Held against its own nest (typically just after coming
                    // out, by the ants arriving): go back inside and try
                    // again later. Keeps the rim free for deliveries.
                    blocked = 0.0;
                    arrived = true;
                    entered = FLAG_INSIDE;
                } else if retreating {
                    // No pick-up while walking away.
                } else if let Some(k) =
                    piles.iter().position(|c| c.r > 0.0 && Circle { r: c.r + reach, ..*c }.contains(x, y))
                {
                    // GPU: old = atomicAdd(&claims[k], 1); granted if old < remaining.
                    let old = self.claims[k];
                    self.claims[k] += 1;
                    if old < self.food[k].remaining {
                        carrying = true;
                        arrived = true;
                    }
                }
                if arrived {
                    h += std::f32::consts::PI;
                    timer = 0.0;
                    vel = [0.0, 0.0];
                }
            }

            // --- Deposit on the channel the other state follows, per
            // distance walked (a blocked ant leaves nothing, so a jam does
            // not turn into a pheromone peak).
            let ch = colony * CHANNELS_PER_COLONY + if carrying { TO_FOOD } else { TO_HOME };
            let walked = ((a.vel[0] * a.vel[0] + a.vel[1] * a.vel[1]).sqrt() / s).min(1.0);
            let walked = if entered != 0 { 0.0 } else { walked };
            let amount = p.deposit * (-timer * p.trail_decay).exp() * walked * dt;
            let di = ch * cells + layout.index(x, y);
            self.field.deposit[di] = self.field.deposit[di].wrapping_add(quantise(amount));
            timer += dt;

            // --- Blended velocity and predicted position.
            let (ux, uy) = (h.cos(), h.sin());
            let vx = vel[0] + p.blend * (ux * s - vel[0]);
            let vy = vel[1] + p.blend * (uy * s - vel[1]);
            let (vx, vy) = if entered != 0 { (0.0, 0.0) } else { (vx, vy) };
            let (mut px, mut py) = (x + vx * dt, y + vy * dt);

            // --- Long-range constraint (tangential avoidance).
            if look && entered == 0 && i % LOOK_STRIDE == parity {
                let d = long_range(&self.look_grid, &self.ants, i, [ux, uy], &p, s_max, dt);
                px += d[0] * LOOK_STRIDE as f32;
                py += d[1] * LOOK_STRIDE as f32;
            }

            self.next[i] = Ant {
                pos: [px, py],
                vel: [vx, vy],
                heading: wrap_tau(h),
                phase: a.phase,
                timer,
                blocked,
                flags: (a.flags & !FLAG_CARRYING) | if carrying { FLAG_CARRYING } else { 0 } | entered,
                slot_word: a.slot_word,
            };
        }
    }

    /// Stage 4: Jacobi contacts (the contact grid is built on `next`).
    fn contacts(&mut self, dt: f32) {
        let p = self.scenario.params;
        let wall = self.scenario.half - ANT_RADIUS;
        for i in 0..self.next.len() {
            let n = &self.next[i];
            // An ant that came out of the nest this step was not on the
            // surface before: its current position is the exit point (one
            // step behind its prediction), not where it went in.
            self.cur[i] = if self.ants[i].inside() {
                [n.pos[0] - n.vel[0] * dt, n.pos[1] - n.vel[1] * dt]
            } else {
                self.ants[i].pos
            };
            self.pos_a[i] = n.pos;
        }
        // Stability passes: contacts of the current positions; the same
        // correction moves x and x*, so it does not become velocity.
        for _ in 0..p.stability_iterations {
            for i in 0..self.next.len() {
                self.pos_b[i] = if self.next[i].on_surface() {
                    contact_delta(&self.grid, &self.next, &self.cur, &self.obstacles, wall, &p, i)
                } else {
                    [0.0, 0.0]
                };
            }
            for i in 0..self.next.len() {
                let d = self.pos_b[i];
                self.cur[i] = [self.cur[i][0] + d[0], self.cur[i][1] + d[1]];
                self.pos_a[i] = [self.pos_a[i][0] + d[0], self.pos_a[i][1] + d[1]];
            }
        }
        // Solver passes on the predicted positions.
        for _ in 0..p.iterations {
            for i in 0..self.next.len() {
                let x = self.pos_a[i];
                self.pos_b[i] = if self.next[i].on_surface() {
                    let d = contact_delta(&self.grid, &self.next, &self.pos_a, &self.obstacles, wall, &p, i);
                    [x[0] + d[0], x[1] + d[1]]
                } else {
                    x
                };
            }
            std::mem::swap(&mut self.pos_a, &mut self.pos_b);
        }
    }

    /// Stage 5: hard clamp, velocity from the displacement, blocked timer,
    /// gait phase; publish `next` as the current state.
    fn finish(&mut self, dt: f32) {
        let wall = self.scenario.half - ANT_RADIUS;
        let k = std::f32::consts::TAU / STRIDE;
        for i in 0..self.next.len() {
            if !self.next[i].on_surface() {
                continue;
            }
            let mut p = self.pos_a[i];
            // Push out of solid discs (nests, food piles) and into the world:
            // the averaged Jacobi correction can leave a rest.
            for o in &self.obstacles {
                let (dx, dy) = (p[0] - o.x, p[1] - o.y);
                let d2 = dx * dx + dy * dy;
                if d2 < o.r * o.r {
                    let d = d2.sqrt();
                    let (ux, uy) = if d > 1e-6 { (dx / d, dy / d) } else { (1.0, 0.0) };
                    p = [o.x + ux * o.r, o.y + uy * o.r];
                }
            }
            p = [p[0].clamp(-wall, wall), p[1].clamp(-wall, wall)];
            // Velocity = what the solver let the ant do, never faster than
            // the ant walks (a dodge turns the velocity, a push from behind
            // does not accelerate).
            let s = self.ant_speed(i);
            let x0 = self.cur[i];
            let (mut vx, mut vy) = ((p[0] - x0[0]) / dt, (p[1] - x0[1]) / dt);
            let mut v = (vx * vx + vy * vy).sqrt();
            if v > s {
                (vx, vy) = (vx * s / v, vy * s / v);
                v = s;
            }
            let o = x0;
            let n = &mut self.next[i];
            n.blocked = if n.blocked < 0.0 {
                (n.blocked + dt).min(0.0)
            } else if v < BLOCKED_SPEED * s {
                n.blocked + dt
            } else {
                (n.blocked - BLOCKED_DECAY * dt).max(0.0)
            };
            n.phase = wrap_tau(n.phase + (p[0] - o[0]).hypot(p[1] - o[1]) * k);
            n.pos = p;
            n.vel = [vx, vy];
        }
        std::mem::swap(&mut self.ants, &mut self.next);
    }

    /// Stage 7: take claimed food, auto-refill.
    fn update_food(&mut self, dt: f32) {
        let p = self.scenario.params;
        for (f, c) in self.food.iter_mut().zip(self.claims.iter_mut()) {
            f.remaining -= (*c).min(f.remaining);
            *c = 0;
            if p.auto_refill && f.remaining < f.authored {
                let add = ((f.authored as f32 * dt / p.refill_time.max(dt)).round() as u32).max(1);
                f.remaining = (f.remaining + add).min(f.authored);
            }
        }
    }
}

/// Effective nest of a colony: the authored disc, its radius grown with the
/// population (`NEST_GROWTH`). Shared with the GPU backend.
pub fn effective_nest(c: &ColonySpec) -> Circle {
    Circle { r: c.nest.r.max(NEST_GROWTH * (c.population as f32).sqrt()), ..c.nest }
}

/// Outer radius of the ring around `nest` over which `spawned` new ants are
/// scattered (`SPAWN_PACKING`). Shared with the GPU backend.
pub fn spawn_radius(nest: Circle, spawned: u32) -> f32 {
    let r0 = nest.r + ANT_RADIUS;
    (r0 * r0 + spawned as f32 * ANT_RADIUS * ANT_RADIUS / SPAWN_PACKING).sqrt()
}

/// Mass of an ant for splitting corrections: carrying ants are heavier, so
/// searching ants make way for them (Pezzza's variant of Weiss et al.).
#[inline]
fn mass(a: &Ant, carrier_mass: f32) -> f32 {
    if a.carrying() { carrier_mass } else { 1.0 }
}

/// Long-range collision constraint with the tangential avoidance model
/// (Weiss et al. 2017, sections 4.4 and 4.5) for ant `i`: the correction of
/// its predicted position. Reads the previous state only (positions and
/// velocities of `ants`), so both ants of a pair see the same collision.
///
/// For every ant `j` on the surface ahead of `i` (`fwd` = unit heading of
/// `i`) within `look_range`:
/// - relative position `xr = x_i - x_j` and velocity `vr = v_i - v_j`; time to
///   collision of the two discs `tau = (b - sqrt(b^2 - a c)) / a` with
///   `a = |vr|^2`, `b = -xr . vr`, `c = |xr|^2 - CONTACT_DIST^2`; kept when
///   the discs approach, hit, and `tau < look_horizon`;
/// - `tau_hat = dt floor(tau / dt)` (the step before the impact); contact
///   normal `n` = direction of the relative position one step later,
///   `xr + (tau_hat + dt) vr`;
/// - relative displacement during that step `d = dt vr`; its tangential part
///   `d_t = d - (d . n) n` is the sliding motion that makes the pair miss.
///   Ant `i` receives `share_i * w * d_t` (it slides faster the way it
///   already slides), `share_i = m_j / (m_i + m_j)`,
///   `w = exp(-tau_hat^2 / look_horizon)`. The normal part is dropped: it
///   would only brake the ants (paper 4.5).
///
/// The sum over `j` is divided by `max(1, sum of w)`: an average weighted by
/// urgency when many collisions are predicted, the plain value for one.
#[inline]
fn long_range(grid: &Grid, ants: &[Ant], i: usize, fwd: [f32; 2], p: &Params, s_max: f32, dt: f32) -> [f32; 2] {
    let a = &ants[i];
    let [x, y] = a.pos;
    // Nothing further away than this can hit within the horizon (`s_max` =
    // fastest walking speed): a slow ant searches a smaller area.
    let own = (a.vel[0] * a.vel[0] + a.vel[1] * a.vel[1]).sqrt();
    let range = p.look_range.min(CONTACT_DIST + (own + s_max) * p.look_horizon);
    let range2 = range * range;
    let contact2 = CONTACT_DIST * CONTACT_DIST;
    let mi = mass(a, p.carrier_mass);
    // Bounding box of the half disc ahead.
    let ext = |f: f32, side: f32| if f * side >= 0.0 { range } else { range * (1.0 - f * f).max(0.0).sqrt() };
    let (x0, x1) = (x - ext(fwd[0], -1.0), x + ext(fwd[0], 1.0));
    let (y0, y1) = (y - ext(fwd[1], -1.0), y + ext(fwd[1], 1.0));
    let (mut sx, mut sy, mut sw) = (0.0f32, 0.0f32, 0.0f32);
    grid.for_each_in_box(x0, y0, x1, y1, |j| {
        if j == i {
            return;
        }
        let b = &ants[j];
        let (xr, yr) = (x - b.pos[0], y - b.pos[1]);
        let d2 = xr * xr + yr * yr;
        // In range, not touching (contacts handle that), ahead.
        if d2 >= range2 || d2 <= contact2 || xr * fwd[0] + yr * fwd[1] > 0.0 {
            return;
        }
        let (vxr, vyr) = (a.vel[0] - b.vel[0], a.vel[1] - b.vel[1]);
        let qa = vxr * vxr + vyr * vyr;
        let qb = -(xr * vxr + yr * vyr);
        if qb <= 0.0 || qa < 1e-8 {
            return; // separating
        }
        let disc = qb * qb - qa * (d2 - contact2);
        if disc <= 0.0 {
            return; // passes clear
        }
        let tau = (qb - disc.sqrt()) / qa;
        if tau >= p.look_horizon {
            return;
        }
        let tau_hat = dt * (tau / dt).floor();
        let (nx, ny) = (xr + (tau_hat + dt) * vxr, yr + (tau_hat + dt) * vyr);
        let nl = (nx * nx + ny * ny).sqrt();
        if nl < 1e-6 {
            return;
        }
        let (nx, ny) = (nx / nl, ny / nl);
        let dn = (vxr * nx + vyr * ny) * dt;
        let (tx, ty) = (vxr * dt - dn * nx, vyr * dt - dn * ny);
        let w = (-tau_hat * tau_hat / p.look_horizon).exp();
        let share = mass(b, p.carrier_mass) / (mi + mass(b, p.carrier_mass));
        sx += share * w * tx;
        sy += share * w * ty;
        sw += w;
    });
    let f = p.look_strength / sw.max(1.0);
    [sx * f, sy * f]
}

/// One averaged Jacobi contact correction for ant `i` at `src[i]`:
/// non-penetration with the neighbouring ants (split by inverse mass), with
/// the solid discs and with the walls (infinite mass), summed, divided by the
/// number of active constraints and scaled by `omega`.
#[inline]
fn contact_delta(
    grid: &Grid,
    ants: &[Ant],
    src: &[[f32; 2]],
    obstacles: &[Circle],
    wall: f32,
    p: &Params,
    i: usize,
) -> [f32; 2] {
    let [xi, yi] = src[i];
    let mi = mass(&ants[i], p.carrier_mass);
    let d2max = CONTACT_DIST * CONTACT_DIST;
    let (mut ax, mut ay, mut k) = (0.0f32, 0.0f32, 0u32);
    grid.for_each_near(xi, yi, |j| {
        if j == i {
            return;
        }
        let (dx, dy) = (xi - src[j][0], yi - src[j][1]);
        let d2 = dx * dx + dy * dy;
        if d2 >= d2max {
            return;
        }
        let d = d2.sqrt();
        let pen = CONTACT_DIST - d;
        let (ux, uy) = if d > 1e-6 { (dx / d, dy / d) } else { coincident_dir(i, j) };
        let mj = mass(&ants[j], p.carrier_mass);
        let share = mj / (mi + mj);
        ax += ux * pen * share;
        ay += uy * pen * share;
        k += 1;
    });
    for o in obstacles {
        let (dx, dy) = (xi - o.x, yi - o.y);
        let d2 = dx * dx + dy * dy;
        if d2 < o.r * o.r {
            let d = d2.sqrt();
            let (ux, uy) = if d > 1e-6 { (dx / d, dy / d) } else { (1.0, 0.0) };
            ax += ux * (o.r - d);
            ay += uy * (o.r - d);
            k += 1;
        }
    }
    if xi.abs() > wall {
        ax += xi.clamp(-wall, wall) - xi;
        k += 1;
    }
    if yi.abs() > wall {
        ay += yi.clamp(-wall, wall) - yi;
        k += 1;
    }
    if k == 0 {
        return [0.0, 0.0];
    }
    let f = p.omega / k as f32;
    [ax * f, ay * f]
}

/// Nearest non-empty circle (by distance to its edge).
#[inline]
fn nearest(circles: &[Circle], x: f32, y: f32) -> Option<Circle> {
    let mut best = None;
    let mut best_d = f32::INFINITY;
    for c in circles.iter().filter(|c| c.r > 0.0) {
        let d = (c.x - x).hypot(c.y - y) - c.r;
        if d < best_d {
            best_d = d;
            best = Some(*c);
        }
    }
    best
}

/// Deterministic, antisymmetric separation direction for coincident ants.
#[inline]
fn coincident_dir(i: usize, j: usize) -> (f32, f32) {
    let (a, b) = if i < j { (i, j) } else { (j, i) };
    let ang = unit(hash2(a as u32, b as u32 ^ 0x5bd1_e995)) * std::f32::consts::TAU;
    let s = if i < j { 1.0 } else { -1.0 };
    (ang.cos() * s, ang.sin() * s)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ant(pos: [f32; 2], vel: [f32; 2], carrying: bool) -> Ant {
        Ant { pos, vel, flags: Ant::make_flags(true, carrying, 0), ..Default::default() }
    }

    fn look(ants: &[Ant], i: usize, fwd: [f32; 2]) -> [f32; 2] {
        let mut grid = Grid::new(20.0, ants.len(), LOOK_CELL);
        grid.build(ants);
        long_range(&grid, ants, i, fwd, &Params::default(), 3.0, SIM_DT)
    }

    #[test]
    fn long_range_dodges_sideways_and_apart() {
        // Head-on along x, ant 0 slightly above ant 1.
        let ants = [ant([-1.5, 0.1], [2.0, 0.0], false), ant([1.5, -0.1], [-2.0, 0.0], false)];
        let (d0, d1) = (look(&ants, 0, [1.0, 0.0]), look(&ants, 1, [-1.0, 0.0]));
        // Ant 0 goes further up, ant 1 further down, by the same amount.
        assert!(d0[1] > 1e-4 && d1[1] < -1e-4, "{d0:?} {d1:?}");
        assert!((d0[0] + d1[0]).abs() < 1e-6 && (d0[1] + d1[1]).abs() < 1e-6);
        // Mostly sideways: the ants do not brake.
        assert!(d0[0].abs() < d0[1].abs());
    }

    #[test]
    fn long_range_ignores_misses_and_ants_behind() {
        // Exactly head-on: no tangential part, no correction.
        let ants = [ant([-1.5, 0.0], [2.0, 0.0], false), ant([1.5, 0.0], [-2.0, 0.0], false)];
        assert_eq!(look(&ants, 0, [1.0, 0.0]), [0.0, 0.0]);
        // Passing clear of each other.
        let ants = [ant([-1.5, 0.5], [2.0, 0.0], false), ant([1.5, -0.5], [-2.0, 0.0], false)];
        assert_eq!(look(&ants, 0, [1.0, 0.0]), [0.0, 0.0]);
        // Moving apart.
        let ants = [ant([-1.5, 0.1], [-2.0, 0.0], false), ant([1.5, -0.1], [2.0, 0.0], false)];
        assert_eq!(look(&ants, 0, [-1.0, 0.0]), [0.0, 0.0]);
        // Too far ahead in time (beyond the horizon).
        let ants = [ant([-5.0, 0.1], [0.5, 0.0], false), ant([5.0, -0.1], [-0.5, 0.0], false)];
        assert_eq!(look(&ants, 0, [1.0, 0.0]), [0.0, 0.0]);
        // A faster ant coming from behind is not seen (it sees us).
        let ants = [ant([0.0, 0.1], [1.0, 0.0], false), ant([-2.0, -0.1], [3.0, 0.0], false)];
        assert_eq!(look(&ants, 0, [1.0, 0.0]), [0.0, 0.0]);
        assert_ne!(look(&ants, 1, [1.0, 0.0]), [0.0, 0.0]);
    }

    #[test]
    fn loaded_ants_are_heavier() {
        let p = Params::default();
        // Avoidance: the searching ant makes most of the way.
        let ants = [ant([-1.5, 0.1], [2.0, 0.0], true), ant([1.5, -0.1], [-2.0, 0.0], false)];
        let (d0, d1) = (look(&ants, 0, [1.0, 0.0]), look(&ants, 1, [-1.0, 0.0]));
        assert!((d1[1].abs() / d0[1].abs() - p.carrier_mass).abs() < 1e-3, "{d0:?} {d1:?}");
        // Contact: same split.
        let ants = [ant([0.0, 0.0], [0.0; 2], true), ant([0.5, 0.0], [0.0; 2], false)];
        let mut grid = Grid::new(20.0, 2, CONTACT_CELL);
        grid.build(&ants);
        let src = [ants[0].pos, ants[1].pos];
        let c0 = contact_delta(&grid, &ants, &src, &[], 19.0, &p, 0);
        let c1 = contact_delta(&grid, &ants, &src, &[], 19.0, &p, 1);
        assert!(c0[0] < 0.0 && c1[0] > 0.0);
        assert!((c1[0] / -c0[0] - p.carrier_mass).abs() < 1e-3);
        // Together they remove the overlap, over-relaxed by omega.
        assert!((c1[0] - c0[0] - 0.1 * p.omega).abs() < 1e-5);
    }

    /// Two groups of 200 ants walking through each other (the demo of
    /// Pezzza's video): returns (mean progress along the own direction as a
    /// fraction of the free walk, worst mean overlap fraction, ants that
    /// ended on the far side of the midline).
    fn counterflow(look_strength: f32, angle: f32) -> (f32, f32, usize) {
        let mut scenario = Scenario {
            half: 45.0,
            colonies: vec![crate::ColonySpec { nest: Circle { x: -40.0, y: 40.0, r: 1.0 }, population: 400 }],
            food: vec![],
            params: Params::default(),
            seed: 5,
        };
        let p = &mut scenario.params;
        (p.wander, p.deposit, p.give_up_after, p.look_strength) = (0.0, 0.0, f32::INFINITY, look_strength);
        let mut sim = Sim::new(scenario, 400).unwrap();
        // Group 0 walks along +x from the left, group 1 comes from the
        // direction `angle` (pi = head-on, pi / 2 = crossing).
        let mut start = vec![[0.0f32; 2]; 400];
        let mut dir = vec![[0.0f32; 2]; 400];
        for i in 0..400 {
            let (g, k) = (i % 2, i / 2);
            let (col, row) = ((k % 20) as f32, (k / 20) as f32);
            let jitter = (unit(pcg(i as u32 ^ 0x9e37)) - 0.5) * 0.3;
            // Lattice in the group's own frame: 6..25 units before the centre.
            let (along, across) = (-(6.0 + col), row - 4.5 + jitter);
            let h = if g == 0 { 0.0 } else { angle };
            let (c, s_) = (h.cos(), h.sin());
            let pos = [along * c - across * s_, along * s_ + across * c];
            let speed = sim.ant_speed(i);
            let a = &mut sim.ants[i];
            (a.pos, a.heading, a.vel) = (pos, wrap_tau(h), [c * speed, s_ * speed]);
            (start[i], dir[i]) = (pos, [c, s_]);
        }
        // Long enough for the slowest ant of the last row to cross the centre.
        let seconds = 16.0;
        let mut worst = 0.0f32;
        for k in 0..(seconds / SIM_DT) as usize {
            sim.step(&|| 0.0);
            if k % 30 == 0 {
                worst = worst.max(sim.contact_stats().mean_fraction());
            }
        }
        let (mut progress, mut through) = (0.0f32, 0usize);
        for i in 0..400 {
            let a = &sim.ants[i];
            let walked = (a.pos[0] - start[i][0]) * dir[i][0] + (a.pos[1] - start[i][1]) * dir[i][1];
            progress += walked / (sim.ant_speed(i) * seconds) / 400.0;
            through += (a.pos[0] * dir[i][0] + a.pos[1] * dir[i][1] > 0.0) as usize;
        }
        (progress, worst, through)
    }

    #[test]
    #[cfg_attr(debug_assertions, ignore = "slow in debug: run with --release")]
    fn groups_pass_through_each_other() {
        for (name, angle) in [("head-on", std::f32::consts::PI), ("crossing", std::f32::consts::FRAC_PI_2)] {
            let (off, on) = (counterflow(0.0, angle), counterflow(Params::default().look_strength, angle));
            println!(
                "{name}: avoidance off: progress {:.2} overlap {:.2} % through {}; on: progress {:.2} overlap {:.2} % through {}",
                off.0,
                100.0 * off.1,
                off.2,
                on.0,
                100.0 * on.1,
                on.2
            );
            // Trajectories are chaotic and libm `sin` / `cos` / `exp` differ
            // between platforms: macOS aarch64 gets ~400 through, Linux x86-64
            // (CI) 385 head-on. The thresholds leave room for that.
            assert!(on.2 >= 370, "{name}: only {} of 400 ants got through", on.2);
            assert!(on.0 >= 0.8, "{name}: progress {:.2}", on.0);
            assert!(on.0 > off.0 + 0.05, "{name}: avoidance does not help: {:.2} vs {:.2}", on.0, off.0);
            assert!(on.1 <= 0.02, "{name}: overlap {:.2} %", 100.0 * on.1);
        }
    }

    #[test]
    fn contacts_push_out_of_discs_and_walls() {
        let p = Params::default();
        let ants = [ant([1.0, 0.0], [0.0; 2], false), ant([18.9, 5.0], [0.0; 2], false)];
        let mut grid = Grid::new(20.0, 2, CONTACT_CELL);
        grid.build(&ants);
        let src = [ants[0].pos, ants[1].pos];
        let disc = [Circle { x: 0.0, y: 0.0, r: 2.0 }];
        let c = contact_delta(&grid, &ants, &src, &disc, 18.5, &p, 0);
        assert!((c[0] - p.omega).abs() < 1e-5 && c[1] == 0.0);
        let c = contact_delta(&grid, &ants, &src, &disc, 18.5, &p, 1);
        assert!((c[0] + 0.4 * p.omega).abs() < 1e-5 && c[1] == 0.0);
    }
}
