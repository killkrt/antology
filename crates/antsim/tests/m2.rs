//! M2 acceptance tests of the CPU reference model (`docs/MILESTONES.md` § M2).
//!
//! Tests that run the simulation for many steps are ignored in debug builds
//! (too slow): run `cargo test --release` (CI does). The 10k crowd test is
//! always ignored; run it with
//! `cargo test --release -p antsim --test m2 -- --ignored --nocapture`.

use antsim::{
    ANT_RADIUS, CHANNELS_PER_COLONY, Circle, ColonySpec, FoodSpec, Params, SIM_DT, Scenario, Sim, TO_FOOD, TO_HOME,
    ants_as_bytes,
};

fn run(sim: &mut Sim, seconds: f32) {
    for _ in 0..(seconds / SIM_DT).round() as usize {
        sim.step(&|| 0.0);
    }
}

/// One colony at the origin and one pile of `amount` units at (`dist`, 0).
fn one_pile(population: u32, amount: u32, dist: f32) -> Scenario {
    Scenario {
        half: 40.0,
        colonies: vec![ColonySpec { nest: Circle { x: 0.0, y: 0.0, r: 3.0 }, population }],
        food: vec![FoodSpec { x: dist, y: 0.0, amount }],
        params: Params::default(),
        seed: 7,
    }
}

/// No ant on the surface is inside a solid disc or outside the world.
fn assert_outside_solids(sim: &Sim) {
    let wall = sim.scenario().half - ANT_RADIUS;
    let mut discs: Vec<Circle> = (0..sim.scenario().colonies.len()).map(|c| sim.nest(c)).collect();
    discs.extend(sim.food().iter().map(|f| f.circle()).filter(|c| c.r > 0.0));
    for (i, a) in sim.ants().iter().enumerate().filter(|(_, a)| a.on_surface()) {
        assert!(
            a.pos[0].abs() <= wall + 1e-4 && a.pos[1].abs() <= wall + 1e-4,
            "ant {i} outside the world: {:?}",
            a.pos
        );
        for d in &discs {
            let dist = (a.pos[0] - d.x).hypot(a.pos[1] - d.y);
            assert!(dist >= d.r + ANT_RADIUS - 1e-3, "ant {i} inside a solid disc: {dist} < {}", d.r + ANT_RADIUS);
        }
    }
}

#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug: run with --release")]
fn trails_form_and_delivery_rate_rises() {
    let mut sim = Sim::new(Scenario::default_with_population(1000), 1000).unwrap();
    let mut delivered = [0u64; 4];
    for d in delivered.iter_mut().skip(1) {
        run(&mut sim, 60.0);
        *d = sim.delivered_total();
    }
    let per_minute: Vec<u64> = delivered.windows(2).map(|w| w[1] - w[0]).collect();
    println!("1k ants, deliveries per minute: {per_minute:?}");
    assert!(per_minute[0] > 0, "nothing delivered in the first minute");
    assert!(per_minute[1] > per_minute[0] * 3 / 2, "delivery rate did not rise: {per_minute:?}");
    assert!(per_minute[2] >= per_minute[1] * 3 / 4, "delivery rate collapsed: {per_minute:?}");
    // Both trail kinds exist.
    assert!(sim.field().total(TO_FOOD) > 1.0 && sim.field().total(TO_HOME) > 1.0);
    assert_outside_solids(&sim);
}

#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug: run with --release")]
fn food_depletes_and_is_conserved() {
    let mut sim = Sim::new(one_pile(300, 200, 15.0), 300).unwrap();
    let mut emptied_at = None;
    for second in 1..=240 {
        run(&mut sim, 1.0);
        let taken = 200 - sim.food_remaining();
        assert_eq!(
            taken,
            sim.delivered_total() + sim.carrying_count() as u64,
            "food units lost or created at {second} s"
        );
        if sim.food_remaining() == 0 && emptied_at.is_none() {
            emptied_at = Some(second);
        }
        if sim.delivered_total() == 200 {
            break;
        }
    }
    println!("pile of 200 emptied at {emptied_at:?} s, all delivered at {:.0} s", sim.steps() as f32 * SIM_DT);
    assert!(emptied_at.is_some(), "pile not emptied: {} left", sim.food_remaining());
    assert_eq!(sim.food()[0].circle().r, 0.0);
    assert_eq!(sim.delivered_total(), 200, "not every unit reached the nest");
    assert_eq!(sim.carrying_count(), 0);
}

#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug: run with --release")]
fn auto_refill_restores_a_pile() {
    let mut scenario = one_pile(300, 60, 12.0);
    scenario.params.auto_refill = true;
    scenario.params.refill_time = 20.0;
    let mut sim = Sim::new(scenario, 300).unwrap();
    run(&mut sim, 120.0);
    // More was delivered than the pile ever held at once, and it never
    // exceeds its authored amount.
    assert!(sim.delivered_total() > 60, "delivered only {}", sim.delivered_total());
    assert!(sim.food_remaining() <= 60);
}

#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug: run with --release")]
fn deterministic_for_a_seed() {
    let make = |seed: u32| {
        let mut s = Scenario::default_with_population(500);
        s.seed = seed;
        let mut sim = Sim::new(s, 600).unwrap();
        run(&mut sim, 20.0);
        sim
    };
    let (a, b, c) = (make(3), make(3), make(4));
    assert_eq!(ants_as_bytes(a.ants()), ants_as_bytes(b.ants()));
    assert_eq!(a.field().values(), b.field().values());
    assert_eq!(a.delivered_total(), b.delivered_total());
    assert_ne!(ants_as_bytes(a.ants()), ants_as_bytes(c.ants()));
}

/// Crowd stress: every ant walks to the nest centre forever. Returns the
/// statistics at half time and at the end.
fn crowd(ants: u32, seconds: f32) -> (antsim::ContactStats, antsim::ContactStats) {
    let mut sim = Sim::new(Scenario::default_with_population(ants), ants as usize).unwrap();
    sim.crush = true;
    run(&mut sim, seconds / 2.0);
    let mid = sim.contact_stats();
    run(&mut sim, seconds / 2.0);
    let end = sim.contact_stats();
    println!(
        "crowd {ants} ants: at {:.0} s pairs {} deep {} mean {:.2} % max {:.1} %; at {seconds:.0} s pairs {} deep {} mean {:.2} % max {:.1} %",
        seconds / 2.0,
        mid.pairs,
        mid.deep_pairs,
        100.0 * mid.mean_fraction(),
        100.0 * mid.max_fraction(),
        end.pairs,
        end.deep_pairs,
        100.0 * end.mean_fraction(),
        100.0 * end.max_fraction(),
    );
    assert_outside_solids(&sim);
    (mid, end)
}

fn assert_crowd_holds(mid: antsim::ContactStats, end: antsim::ContactStats) {
    assert!(end.mean_fraction() <= 0.05, "mean overlap {:.2} % of the diameter", 100.0 * end.mean_fraction());
    // No growth of overlapping pairs once the crowd has formed.
    assert!(
        end.pairs as f32 <= mid.pairs as f32 * 1.02 + 20.0,
        "overlapping pairs grow: {} -> {}",
        mid.pairs,
        end.pairs
    );
    assert!(end.mean_fraction() <= mid.mean_fraction() * 1.05 + 0.002, "overlap grows");
}

#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug: run with --release")]
fn crowd_2k_holds() {
    let (mid, end) = crowd(2000, 40.0);
    assert_crowd_holds(mid, end);
}

/// The M2 acceptance crowd test (about a minute in release).
#[test]
#[ignore = "heavy: cargo test --release -p antsim --test m2 -- --ignored --nocapture"]
fn crowd_10k_60s_holds() {
    let (mid, end) = crowd(10_000, 60.0);
    assert_crowd_holds(mid, end);
}

#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug: run with --release")]
fn foraging_ants_do_not_overlap() {
    let mut sim = Sim::new(Scenario::default_with_population(2000), 2000).unwrap();
    let mut seen_inside = 0;
    for _ in 0..9 {
        run(&mut sim, 10.0);
        let c = sim.contact_stats();
        seen_inside += sim.inside_count();
        // Ants inside the nest are not on the surface.
        assert_eq!(c.live as usize, sim.live_count() - sim.inside_count());
        assert!(c.mean_fraction() <= 0.02, "mean overlap {:.2} %", 100.0 * c.mean_fraction());
        assert!(c.deep_pairs <= 20, "{} pairs overlap by more than 5 %", c.deep_pairs);
        assert_outside_solids(&sim);
    }
    assert!(seen_inside > 0, "no ant ever went inside the nest");
    assert!(sim.delivered_total() > 500, "foraging stalled: {} delivered", sim.delivered_total());
}

#[test]
fn population_changes_respawn_around_the_nest() {
    let mut sim = Sim::new(one_pile(100, 0, 20.0), 400).unwrap();
    assert_eq!(sim.live_count(), 100);
    run(&mut sim, 0.5);
    assert_eq!(sim.set_population(0, 300), 300);
    let before: Vec<bool> = sim.ants().iter().map(|a| a.alive()).collect();
    sim.step(&|| 0.0);
    assert_eq!(sim.live_count(), 300);
    // The new ants appear in a ring around the (grown) nest.
    let nest = sim.nest(0);
    assert_eq!(nest.r, 3.0f32.max(0.1 * 300f32.sqrt()));
    for (i, a) in sim.ants().iter().enumerate().filter(|(i, a)| a.alive() && !before[*i]) {
        let d = a.pos[0].hypot(a.pos[1]);
        assert!(d >= nest.r && d < nest.r + 12.0, "new ant {i} at distance {d}");
    }
    assert_eq!(sim.set_population(0, 40), 40);
    sim.step(&|| 0.0);
    assert_eq!(sim.live_count(), 40);
    // Growth is limited by the slots.
    assert_eq!(sim.set_population(0, 1000), 400);
    sim.step(&|| 0.0);
    assert_eq!(sim.live_count(), 400);
    assert_outside_solids(&sim);
}

#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug: run with --release")]
fn colonies_are_isolated() {
    let colony = |x: f32, population: u32| ColonySpec { nest: Circle { x, y: 0.0, r: 3.0 }, population };
    let scenario = |second: u32| Scenario {
        half: 50.0,
        colonies: vec![colony(-25.0, 300), colony(25.0, second)],
        food: vec![FoodSpec { x: -25.0, y: 18.0, amount: 2000 }, FoodSpec { x: 25.0, y: -18.0, amount: 2000 }],
        params: Params::default(),
        seed: 11,
    };
    // An empty colony leaves no trace: its channels stay empty.
    let mut sim = Sim::new(scenario(0), 600).unwrap();
    run(&mut sim, 60.0);
    assert!(sim.delivered(0) > 0 && sim.delivered(1) == 0);
    let ch = |colony: usize, kind: usize| colony * CHANNELS_PER_COLONY + kind;
    assert!(sim.field().total(ch(0, TO_HOME)) > 1.0 && sim.field().total(ch(0, TO_FOOD)) > 0.1);
    assert_eq!(sim.field().total(ch(1, TO_HOME)), 0.0);
    assert_eq!(sim.field().total(ch(1, TO_FOOD)), 0.0);

    // Two colonies: both forage, each ant goes inside its own nest only, and
    // ants of different colonies still collide.
    let mut sim = Sim::new(scenario(300), 600).unwrap();
    for _ in 0..90 {
        run(&mut sim, 1.0);
        for a in sim.ants().iter().filter(|a| a.inside()) {
            let nest = sim.nest(a.colony());
            let d = (a.pos[0] - nest.x).hypot(a.pos[1] - nest.y);
            assert!(d < nest.r + 1.0, "ant of colony {} went inside {d} away from its nest", a.colony());
        }
    }
    assert!(sim.delivered(0) > 0 && sim.delivered(1) > 0, "{} / {}", sim.delivered(0), sim.delivered(1));
    assert_eq!(sim.population().population(0), 300);
    assert_eq!(sim.population().population(1), 300);
    let c = sim.contact_stats();
    assert!(c.mean_fraction() <= 0.02 && c.deep_pairs <= 10, "{c:?}");
    assert_outside_solids(&sim);
}
