//! M5 tests of the CPU reference model: food edits (`antsim::food`,
//! `Sim::edit_pile`). Long runs are ignored in debug builds: run
//! `cargo test --release` (CI does).

use antsim::{Circle, ColonySpec, FoodSpec, Params, PileEdit, SIM_DT, Scenario, Sim, TO_FOOD};

fn run(sim: &mut Sim, seconds: f32) {
    for _ in 0..(seconds / SIM_DT).round() as usize {
        sim.step(&|| 0.0);
    }
}

fn scenario(population: u32, food: Vec<FoodSpec>) -> Scenario {
    Scenario {
        half: 40.0,
        colonies: vec![ColonySpec { nest: Circle { x: 0.0, y: 0.0, r: 3.0 }, population }],
        food,
        params: Params::default(),
        seed: 11,
    }
}

/// Sum of the to-food channel over the cells within `r` of (x, y).
fn to_food_near(sim: &Sim, x: f32, y: f32, r: f32) -> f32 {
    let f = sim.field();
    let l = f.layout;
    let plane = &f.values()[TO_FOOD * l.cells()..(TO_FOOD + 1) * l.cells()];
    let mut sum = 0.0;
    for cy in 0..l.h {
        for cx in 0..l.w {
            let (px, py) = ((cx as f32 + 0.5) * l.cell - l.half, (cy as f32 + 0.5) * l.cell - l.half);
            if (px - x).hypot(py - y) <= r {
                sum += plane[(cy * l.w + cx) as usize];
            }
        }
    }
    sum
}

#[test]
fn slots_grow_trim_and_mirror_the_scenario() {
    let mut sim = Sim::new(scenario(10, vec![FoodSpec { x: 10.0, y: 0.0, amount: 100 }]), 10).unwrap();
    sim.edit_pile(3, PileEdit::Place { x: -10.0, y: 5.0, amount: 50 });
    assert_eq!(sim.food().len(), 4);
    assert_eq!(sim.scenario().food.len(), 4);
    assert!(sim.food()[1].is_free() && sim.food()[2].is_free());
    assert_eq!(sim.scenario().food[3], FoodSpec { x: -10.0, y: 5.0, amount: 50 });
    sim.edit_pile(3, PileEdit::Grow { x: -9.0, y: 5.0, amount: 25 });
    assert_eq!(sim.scenario().food[3], FoodSpec { x: -9.0, y: 5.0, amount: 75 });
    assert_eq!(sim.food()[3].remaining, 75);
    // Clearing the last slot drops the free slots before it too.
    sim.edit_pile(3, PileEdit::Clear);
    assert_eq!(sim.food().len(), 1);
    assert_eq!(sim.scenario().food.len(), 1);
    sim.scenario().validate().unwrap();
    run(&mut sim, 0.5);
}

#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug: run with --release")]
fn dropped_food_is_found_and_removed_food_trail_fades() {
    // No food at start; drop a pile with the brush (several small grows, as
    // the app does), then remove it gradually.
    let mut sim = Sim::new(scenario(500, vec![]), 500).unwrap();
    run(&mut sim, 5.0);
    let (x, y) = (18.0, 10.0);
    sim.edit_pile(0, PileEdit::Place { x, y, amount: 50 });
    for _ in 0..60 {
        sim.edit_pile(0, PileEdit::Grow { x, y, amount: 50 });
    }
    assert_eq!(sim.food()[0].remaining, 3050);
    run(&mut sim, 60.0);
    let delivered = sim.delivered_total();
    let trail = to_food_near(&sim, x * 0.5, y * 0.5, 4.0);
    println!("dropped pile: delivered {delivered}, to-food trail half way {trail:.3}");
    assert!(delivered > 50, "dropped food not collected: {delivered}");
    assert!(trail > 0.5, "no to-food trail towards the dropped pile: {trail}");

    // Remove it the way the brush does: shrink in steps until empty.
    while sim.food().first().is_some_and(|f| f.remaining > 0) {
        sim.edit_pile(0, PileEdit::Shrink { amount: 200 });
    }
    sim.edit_pile(0, PileEdit::Clear);
    assert!(sim.food().is_empty());
    let (removed_at, carrying) = (sim.delivered_total(), sim.carrying_count() as u64);
    run(&mut sim, 60.0);
    let faded = to_food_near(&sim, x * 0.5, y * 0.5, 4.0);
    let late = sim.delivered_total() - removed_at;
    println!("after removal: trail {faded:.3}, deliveries {late} (carrying at removal {carrying})");
    // Only the ants already carrying can still deliver.
    assert!(late <= carrying, "deliveries without food: {late} > {carrying}");
    assert!(faded < trail * 0.2, "trail did not fade: {trail} -> {faded}");
}
