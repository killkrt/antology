//! Authored scenario: everything the user edits and that is saved (T1,
//! PRODUCT §7). Simulated state (ants, pheromones, remaining food) lives in
//! `Sim` and is derived from a scenario.

use crate::{FOOD_DENSITY, FOOD_MIN_RADIUS, MAX_COLONIES, MAX_FOOD_PILES, Params};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Circle {
    pub x: f32,
    pub y: f32,
    pub r: f32,
}

impl Circle {
    #[inline]
    pub fn contains(&self, x: f32, y: f32) -> bool {
        let (dx, dy) = (x - self.x, y - self.y);
        dx * dx + dy * dy <= self.r * self.r
    }
}

/// One colony: its nest and its population (number of live ants).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColonySpec {
    pub nest: Circle,
    pub population: u32,
}

/// One authored food pile: position and initial amount (food units; one ant
/// carries one unit). The radius follows the amount (`food_radius`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FoodSpec {
    pub x: f32,
    pub y: f32,
    pub amount: u32,
}

/// Radius of a pile holding `amount` units (0 when empty).
#[inline]
pub fn food_radius(amount: u32) -> f32 {
    if amount == 0 { 0.0 } else { (amount as f32 / (std::f32::consts::PI * FOOD_DENSITY)).sqrt().max(FOOD_MIN_RADIUS) }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Scenario {
    /// The world is the square [-half, half]^2; independent of the ant count.
    pub half: f32,
    /// 1..=MAX_COLONIES colonies.
    pub colonies: Vec<ColonySpec>,
    /// 0..=MAX_FOOD_PILES pile slots: slot k is pile k of the simulation
    /// (`food` module); `amount == 0` marks a free slot (only between used
    /// ones: the list never ends with a free slot after an edit).
    pub food: Vec<FoodSpec>,
    pub params: Params,
    /// Seed of every random choice (spawn positions, wander).
    pub seed: u32,
}

/// Default world half-size (200 x 200 ant lengths): 10k ants = one ant per
/// 4 square units, the spike's foraging density. M11 adds small / large.
pub const DEFAULT_HALF: f32 = 100.0;
/// Default nest radius.
pub const DEFAULT_NEST_RADIUS: f32 = 4.0;
/// Default authored amount of each food pile.
pub const DEFAULT_FOOD_AMOUNT: u32 = 4000;

impl Scenario {
    /// The default scenario (PRODUCT §5 "first load"): one colony at the
    /// centre and four food piles at different distances.
    pub fn default_with_population(population: u32) -> Self {
        Self::default_sized(population, DEFAULT_HALF)
    }

    /// The default layout in a world of half-size `half` (pile distances
    /// scale with the world).
    pub fn default_sized(population: u32, half: f32) -> Self {
        let h = half;
        let pile = |angle_deg: f32, dist: f32| {
            let a = angle_deg.to_radians();
            FoodSpec { x: a.cos() * dist * h, y: a.sin() * dist * h, amount: DEFAULT_FOOD_AMOUNT }
        };
        Self {
            half: h,
            colonies: vec![ColonySpec { nest: Circle { x: 0.0, y: 0.0, r: DEFAULT_NEST_RADIUS }, population }],
            food: vec![pile(30.0, 0.45), pile(135.0, 0.6), pile(220.0, 0.35), pile(300.0, 0.75)],
            params: Params::default(),
            seed: 1,
        }
    }

    pub fn total_population(&self) -> u32 {
        self.colonies.iter().map(|c| c.population).sum()
    }

    /// Check the structural limits (colony and pile counts, positions inside
    /// the world). Returns a description of the first problem.
    pub fn validate(&self) -> Result<(), String> {
        if !(self.half > 1.0 && self.half.is_finite()) {
            return Err(format!("world half-size {} out of range", self.half));
        }
        if self.colonies.is_empty() || self.colonies.len() > MAX_COLONIES {
            return Err(format!("{} colonies (1..={MAX_COLONIES} allowed)", self.colonies.len()));
        }
        if self.food.len() > MAX_FOOD_PILES {
            return Err(format!("{} food piles (max {MAX_FOOD_PILES})", self.food.len()));
        }
        let inside = |x: f32, y: f32| x.abs() <= self.half && y.abs() <= self.half;
        if let Some(c) = self.colonies.iter().find(|c| !inside(c.nest.x, c.nest.y) || c.nest.r <= 0.0) {
            return Err(format!("nest {c:?} outside the world or without radius"));
        }
        if let Some(f) = self.food.iter().find(|f| !inside(f.x, f.y)) {
            return Err(format!("food pile {f:?} outside the world"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_valid() {
        let s = Scenario::default_with_population(10_000);
        s.validate().unwrap();
        assert_eq!(s.total_population(), 10_000);
    }

    #[test]
    fn food_radius_follows_amount() {
        assert_eq!(food_radius(0), 0.0);
        assert_eq!(food_radius(1), FOOD_MIN_RADIUS);
        let (a, b) = (food_radius(1000), food_radius(4000));
        assert!((b / a - 2.0).abs() < 1e-5);
    }
}
