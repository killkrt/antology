//! Food brush (F3, owner decision M5): **holding** the button with the
//! add tool grows food under the cursor (longer = more food); with the
//! remove tool the piles under the cursor shrink gradually until they are
//! gone. Pure logic: turns (piles as the backend knows them, cursor point,
//! amount for this frame) into `antsim::PileEdit`s; `app.rs` applies them
//! through `SimBackend::edit_piles`.
//!
//! Adding grows the nearest pile whose edge is within `JOIN_GAP` of the
//! cursor and moves its centre towards the cursor by the added mass (a
//! stroke drags a growing pile along); farther away a new pile starts in a
//! free slot. Piles keep `NEST_GAP` from every nest and stay inside the
//! world. At most `MAX_FOOD_PILES` piles exist (GPU array).

use antsim::scenario::food_radius;
use antsim::sim::FoodPile;
use antsim::{Circle, MAX_FOOD_PILES, MAX_PILE_AMOUNT, PileEdit};

/// Food added per second of holding the add brush.
pub const ADD_RATE: f32 = 3000.0;
/// Food removed per second of holding the remove brush, from each pile under it.
pub const REMOVE_RATE: f32 = 4000.0;
/// The add brush grows a pile whose edge is within this distance of the cursor.
pub const JOIN_GAP: f32 = 2.5;
/// The remove brush works on piles whose edge is within this distance.
pub const ERASE_RADIUS: f32 = 2.5;
/// Brush ring drawn on the ground for the add tool (world units).
pub const ADD_RING: f32 = 1.5;
/// Gap a pile keeps from every nest edge.
pub const NEST_GAP: f32 = 2.0;
/// Gap a pile keeps from the world border.
pub const WALL_GAP: f32 = 1.0;

/// What the brush needs to know about the world.
pub struct Env<'a> {
    pub half: f32,
    /// Effective nests (radius grown with the population).
    pub nests: &'a [Circle],
    pub auto_refill: bool,
}

/// Edits of one brush application, and why nothing happened if so.
#[derive(Debug, Default, PartialEq)]
pub struct Stroke {
    pub edits: Vec<(usize, PileEdit)>,
    pub problem: Option<&'static str>,
}

/// Fractional brush amounts carried between frames (a frame at 60 Hz adds 50 units).
#[derive(Default)]
pub struct Brush {
    carry: f32,
}

impl Brush {
    /// Whole units for `seconds` of brushing at `rate`.
    pub fn amount(&mut self, rate: f32, seconds: f32) -> u32 {
        self.carry += rate * seconds.max(0.0);
        let n = self.carry.floor();
        self.carry -= n;
        n.min(u32::MAX as f32) as u32
    }

    pub fn reset(&mut self) {
        self.carry = 0.0;
    }
}

/// Apply the food brush through a backend: `amount` units added at / removed
/// around simulation point (x, y). Returns why nothing happened, if so.
pub fn apply(
    backend: &mut dyn crate::backend::SimBackend,
    add: bool,
    x: f32,
    y: f32,
    amount: u32,
) -> Option<&'static str> {
    let piles = backend.piles();
    let stroke = if add {
        let sc = backend.scenario();
        let nests: Vec<Circle> = sc.colonies.iter().map(antsim::sim::effective_nest).collect();
        let env = Env { half: sc.half, nests: &nests, auto_refill: sc.params.auto_refill };
        self::add(&piles, &env, x, y, amount)
    } else {
        remove(&piles, x, y, amount)
    };
    if !stroke.edits.is_empty() {
        backend.edit_piles(&stroke.edits);
    }
    stroke.problem
}

/// Keep a pile of radius `r` at (x, y) inside the world and away from the
/// nests; `push` moves it out of a nest's gap (a growing pile slides away),
/// otherwise a conflict refuses. Returns the position or the problem.
fn fit(env: &Env, mut x: f32, mut y: f32, r: f32, push: bool) -> Result<(f32, f32), &'static str> {
    let lim = env.half - r - WALL_GAP;
    if lim <= 0.0 {
        return Err("Pile does not fit in the world");
    }
    for _ in 0..2 {
        x = x.clamp(-lim, lim);
        y = y.clamp(-lim, lim);
        for n in env.nests {
            let min = n.r + r + NEST_GAP;
            let (dx, dy) = (x - n.x, y - n.y);
            let d = dx.hypot(dy);
            if d < min {
                if !push || d < 1e-4 {
                    return Err("Too close to the nest");
                }
                x = n.x + dx / d * min;
                y = n.y + dy / d * min;
            }
        }
    }
    let ok = x.abs() <= lim + 1e-3
        && y.abs() <= lim + 1e-3
        && env.nests.iter().all(|n| (x - n.x).hypot(y - n.y) >= n.r + r + NEST_GAP - 1e-3);
    if ok { Ok((x, y)) } else { Err("Too close to the nest") }
}

/// Add `amount` units of food at (x, y).
pub fn add(piles: &[FoodPile], env: &Env, x: f32, y: f32, amount: u32) -> Stroke {
    if amount == 0 {
        return Stroke::default();
    }
    let edge = |p: &FoodPile| (p.x - x).hypot(p.y - y) - food_radius(p.remaining);
    let near = piles
        .iter()
        .enumerate()
        .filter(|(_, p)| p.remaining > 0 && edge(p) <= JOIN_GAP)
        .min_by(|a, b| edge(a.1).total_cmp(&edge(b.1)));
    if let Some((k, p)) = near {
        let m = p.remaining;
        if m >= MAX_PILE_AMOUNT {
            return Stroke { edits: vec![], problem: Some("This pile is as large as it gets") };
        }
        let a = amount.min(MAX_PILE_AMOUNT - m);
        let w = a as f32 / (m + a) as f32;
        let (cx, cy) = (p.x + (x - p.x) * w, p.y + (y - p.y) * w);
        return match fit(env, cx, cy, food_radius(m + a), true) {
            Ok((cx, cy)) => Stroke { edits: vec![(k, PileEdit::Grow { x: cx, y: cy, amount: a })], problem: None },
            Err(e) => Stroke { edits: vec![], problem: Some(e) },
        };
    }
    let (px, py) = match fit(env, x, y, food_radius(amount), false) {
        Ok(p) => p,
        Err(e) => return Stroke { edits: vec![], problem: Some(e) },
    };
    let reusable = |p: &FoodPile| p.is_free() || (p.remaining == 0 && !env.auto_refill);
    let slot = piles.iter().position(reusable).or((piles.len() < MAX_FOOD_PILES).then_some(piles.len()));
    match slot {
        Some(k) => Stroke { edits: vec![(k, PileEdit::Place { x: px, y: py, amount })], problem: None },
        None => Stroke { edits: vec![], problem: Some("Food pile limit reached") },
    }
}

/// Remove up to `amount` units from every pile under the brush at (x, y);
/// a pile that runs out is cleared (its slot becomes free).
pub fn remove(piles: &[FoodPile], x: f32, y: f32, amount: u32) -> Stroke {
    let mut edits = Vec::new();
    for (k, p) in piles.iter().enumerate().filter(|(_, p)| !p.is_free()) {
        if (p.x - x).hypot(p.y - y) - food_radius(p.remaining) > ERASE_RADIUS {
            continue;
        }
        if amount >= p.remaining {
            edits.push((k, PileEdit::Clear));
        } else if amount > 0 {
            edits.push((k, PileEdit::Shrink { amount }));
        }
    }
    Stroke { edits, problem: None }
}

#[cfg(test)]
mod tests {
    use super::*;
    use antsim::food::apply_pile_edit;

    const NEST: [Circle; 1] = [Circle { x: 0.0, y: 0.0, r: 4.0 }];

    fn env(auto_refill: bool) -> Env<'static> {
        Env { half: 100.0, nests: &NEST, auto_refill }
    }

    /// Apply a stroke like `Sim::edit_pile` does (slot list grows / trims).
    fn commit(piles: &mut Vec<FoodPile>, s: &Stroke) {
        for &(k, e) in &s.edits {
            if k >= piles.len() {
                piles.resize(k + 1, FoodPile { x: 0.0, y: 0.0, authored: 0, remaining: 0 });
            }
            apply_pile_edit(&mut piles[k], e);
            while piles.last().is_some_and(FoodPile::is_free) {
                piles.pop();
            }
        }
    }

    #[test]
    fn holding_grows_one_pile_and_a_stroke_drags_it() {
        let mut piles = Vec::new();
        for _ in 0..60 {
            let s = add(&piles, &env(false), 30.0, 0.0, 50);
            assert_eq!(s.problem, None);
            commit(&mut piles, &s);
        }
        assert_eq!(piles.len(), 1);
        assert_eq!(piles[0].remaining, 3000);
        assert_eq!((piles[0].x, piles[0].y), (30.0, 0.0));
        // Moving slowly within the join gap: same pile, centre follows.
        for i in 1..=20 {
            let s = add(&piles, &env(false), 30.0 + i as f32 * 0.1, 0.0, 50);
            commit(&mut piles, &s);
        }
        assert_eq!(piles.len(), 1);
        assert!(piles[0].x > 30.0 && piles[0].x < 32.0, "{}", piles[0].x);
        // Far away: a second pile.
        let s = add(&piles, &env(false), -40.0, 20.0, 50);
        commit(&mut piles, &s);
        assert_eq!(piles.len(), 2);
        // A stroke (30 units / s at 60 Hz over 40 units) leaves a row of
        // piles, spaced by the join gap, not one per frame.
        for i in 0..80 {
            let s = add(&piles, &env(false), -40.0, -20.0 + i as f32 * 0.5, 50);
            commit(&mut piles, &s);
        }
        let row = piles.len() - 2;
        assert!((3..=12).contains(&row), "{row} piles in the stroke");
    }

    #[test]
    fn piles_avoid_the_nest_and_the_border() {
        let s = add(&[], &env(false), 1.0, 1.0, 50);
        assert_eq!(s.problem, Some("Too close to the nest"));
        let s = add(&[], &env(false), 150.0, -150.0, 50);
        let PileEdit::Place { x, y, .. } = s.edits[0].1 else { panic!("{s:?}") };
        assert!(x < 100.0 - WALL_GAP && y > -100.0 + WALL_GAP);
        // A pile next to the nest grows away from it instead of into it.
        let mut piles = vec![FoodPile { x: 9.0, y: 0.0, authored: 1000, remaining: 1000 }];
        for _ in 0..100 {
            let s = add(&piles, &env(false), 8.0, 0.0, 100);
            commit(&mut piles, &s);
        }
        let r = food_radius(piles[0].remaining);
        assert!(piles[0].x >= 4.0 + r + NEST_GAP - 1e-3, "pile at {} radius {r}", piles[0].x);
    }

    #[test]
    fn slots_are_reused_and_limited() {
        let full: Vec<FoodPile> = (0..MAX_FOOD_PILES)
            .map(|i| FoodPile { x: -90.0 + 3.0 * i as f32, y: 90.0, authored: 10, remaining: 10 })
            .collect();
        assert_eq!(add(&full, &env(false), 50.0, -50.0, 50).problem, Some("Food pile limit reached"));
        // A depleted pile frees its slot unless it refills by itself.
        let mut eaten = full.clone();
        eaten[7].remaining = 0;
        let s = add(&eaten, &env(false), 50.0, -50.0, 50);
        assert_eq!(s.edits[0].0, 7);
        assert_eq!(add(&eaten, &env(true), 50.0, -50.0, 50).problem, Some("Food pile limit reached"));
    }

    #[test]
    fn remove_shrinks_gradually_then_clears() {
        let mut piles = vec![
            FoodPile { x: 30.0, y: 0.0, authored: 1000, remaining: 900 },
            FoodPile { x: -30.0, y: 0.0, authored: 1000, remaining: 1000 },
        ];
        let s = remove(&piles, 31.0, 0.0, 400);
        assert_eq!(s.edits, vec![(0, PileEdit::Shrink { amount: 400 })]);
        commit(&mut piles, &s);
        let s = remove(&piles, 31.0, 0.0, 400);
        commit(&mut piles, &s);
        assert_eq!(piles[0].remaining, 100);
        let s = remove(&piles, 31.0, 0.0, 400);
        commit(&mut piles, &s);
        assert!(piles[0].is_free());
        assert_eq!(piles.len(), 2, "slot 0 stays (slot 1 is used)");
        assert!(remove(&piles, 0.0, 50.0, 400).edits.is_empty());
    }

    #[test]
    fn brush_amount_carries_fractions() {
        let mut b = Brush::default();
        let total: u32 = (0..60).map(|_| b.amount(ADD_RATE, 1.0 / 60.0)).sum();
        assert!(total.abs_diff(3000) <= 1, "{total}");
        let mut b = Brush::default();
        let total: u32 = (0..600).map(|_| b.amount(10.0, 1.0 / 60.0)).sum();
        assert!(total.abs_diff(100) <= 1, "{total}");
    }
}
