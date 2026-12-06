//! Headless picture of the CPU reference model, for tuning behaviour before
//! there is a renderer (M3). Writes binary PPM images.
//!
//!   cargo run --release -p antsim --example snapshot -- --ants=10000 --at=30,60 --out=/tmp/shot
//!
//! Options: --ants=N  --at=s1,s2,..  (simulated seconds)  --out=PREFIX (writes PREFIX_<s>s.ppm)
//!          --px=N (image side, default 800)  --view=cx,cy,half (world window, default whole world)
//!          --crush (stress mode)  --deposit=F
//! Colours: grey = searching, orange = carrying, red = blocked; blue = to-home
//! trail, green = to-food trail; white circles = nest and food piles.

use antsim::{SIM_DT, Scenario, Sim, TO_FOOD, TO_HOME};

fn arg(name: &str) -> Option<String> {
    std::env::args().skip(1).find_map(|a| {
        let a = a.strip_prefix("--")?;
        match a.split_once('=') {
            Some((k, v)) => (k == name).then(|| v.to_string()),
            None => (a == name).then(String::new),
        }
    })
}

fn main() {
    let n: u32 = arg("ants").and_then(|v| v.parse().ok()).unwrap_or(10_000);
    let at: Vec<f32> =
        arg("at").unwrap_or_else(|| "30".into()).split(',').filter_map(|s| s.trim().parse().ok()).collect();
    let out = arg("out").unwrap_or_else(|| "snapshot".into());
    let px: usize = arg("px").and_then(|v| v.parse().ok()).unwrap_or(800);
    let mut scenario = Scenario::default_with_population(n);
    if let Some(d) = arg("deposit").and_then(|v| v.parse().ok()) {
        scenario.params.deposit = d;
    }
    let num = |k: &str| arg(k).and_then(|v| v.parse::<f32>().ok());
    if let Some(v) = num("nest") {
        scenario.colonies[0].nest.r = v;
    }
    if let Some(v) = num("range") {
        scenario.params.look_range = v;
    }
    if let Some(v) = num("horizon") {
        scenario.params.look_horizon = v;
    }
    if let Some(v) = num("look") {
        scenario.params.look_strength = v;
    }
    if let Some(v) = num("blend") {
        scenario.params.blend = v;
    }
    if let Some(v) = num("cmass") {
        scenario.params.carrier_mass = v;
    }
    let half = scenario.half;
    let view: Vec<f32> = arg("view")
        .map(|v| v.split(',').filter_map(|s| s.trim().parse().ok()).collect())
        .unwrap_or_else(|| vec![0.0, 0.0, half]);
    let (cx, cy, vh) = (view[0], view[1], view[2]);
    let mut sim = Sim::new(scenario, n as usize).expect("scenario");
    sim.crush = arg("crush").is_some();
    let to_px = |x: f32, y: f32| -> Option<(usize, usize)> {
        let u = ((x - cx) / vh * 0.5 + 0.5) * px as f32;
        let v = (0.5 - (y - cy) / vh * 0.5) * px as f32;
        (u >= 0.0 && v >= 0.0 && (u as usize) < px && (v as usize) < px).then_some((u as usize, v as usize))
    };
    for &t in &at {
        while (sim.steps() as f32 * SIM_DT) < t {
            sim.step(&|| 0.0);
        }
        let mut img = vec![[20u8, 18, 16]; px * px];
        // Trails of colony 0.
        let f = sim.field();
        let cap = sim.params().field_cap;
        for (k, p) in img.iter_mut().enumerate() {
            let (u, v) = ((k % px) as f32 + 0.5, (k / px) as f32 + 0.5);
            let x = cx + (u / px as f32 * 2.0 - 1.0) * vh;
            let y = cy + (1.0 - v / px as f32 * 2.0) * vh;
            if x.abs() > half || y.abs() > half {
                *p = [0, 0, 0];
                continue;
            }
            let home = (f.sample(TO_HOME, x, y) / cap).sqrt().min(1.0);
            let food = (f.sample(TO_FOOD, x, y) / cap).sqrt().min(1.0);
            *p = [20, (18.0 + 200.0 * food) as u8, (16.0 + 160.0 * home) as u8];
        }
        let mut circle = |c: antsim::Circle| {
            for k in 0..720 {
                let a = k as f32 / 720.0 * std::f32::consts::TAU;
                if let Some((u, v)) = to_px(c.x + c.r * a.cos(), c.y + c.r * a.sin()) {
                    img[v * px + u] = [255, 255, 255];
                }
            }
        };
        circle(sim.nest(0));
        for p in sim.food() {
            circle(p.circle());
        }
        let dot = (px as f32 / (2.0 * vh) * antsim::ANT_RADIUS).max(0.5);
        // Ants overlapping a colliding neighbour by more than 5 % of the diameter.
        let ants = sim.ants();
        let mut grid = antsim::Grid::new(half, ants.len(), antsim::CONTACT_DIST);
        grid.build(ants);
        let deep_d = antsim::CONTACT_DIST * (1.0 - antsim::stats::DEEP_FRACTION);
        let deep: Vec<bool> = ants
            .iter()
            .enumerate()
            .map(|(i, a)| {
                let mut d = false;
                if a.on_surface() {
                    grid.for_each_near(a.pos[0], a.pos[1], |j| {
                        let (dx, dy) = (ants[j].pos[0] - a.pos[0], ants[j].pos[1] - a.pos[1]);
                        d |= j != i && dx * dx + dy * dy < deep_d * deep_d;
                    });
                }
                d
            })
            .collect();
        for (i, a) in ants.iter().enumerate().filter(|(_, a)| a.on_surface()) {
            let col = if deep[i] && arg("deep").is_some() {
                [255, 0, 255]
            } else if a.blocked > 0.0 {
                [230, 40, 40]
            } else if a.carrying() {
                [255, 170, 30]
            } else {
                [200, 200, 200]
            };
            let r = dot.ceil() as i32;
            if let Some((u, v)) = to_px(a.pos[0], a.pos[1]) {
                for dy in -r..=r {
                    for dx in -r..=r {
                        if ((dx * dx + dy * dy) as f32) <= dot * dot + 0.5 {
                            let (uu, vv) = (u as i32 + dx, v as i32 + dy);
                            if uu >= 0 && vv >= 0 && (uu as usize) < px && (vv as usize) < px {
                                img[vv as usize * px + uu as usize] = col;
                            }
                        }
                    }
                }
            }
        }
        // Heading ticks when zoomed in.
        if dot > 3.0 {
            for a in ants.iter().filter(|a| a.on_surface()) {
                for k in 0..(dot * 2.0) as i32 {
                    let f = k as f32 / (px as f32 / (2.0 * vh));
                    if let Some((u, v)) = to_px(a.pos[0] + a.heading.cos() * f, a.pos[1] + a.heading.sin() * f) {
                        img[v * px + u] = [0, 0, 0];
                    }
                }
            }
        }
        let path = format!("{out}_{t}s.ppm");
        let mut bytes = format!("P6\n{px} {px}\n255\n").into_bytes();
        bytes.extend(img.iter().flatten());
        std::fs::write(&path, bytes).expect("write");
        println!(
            "{path}: t={t}s delivered={} carrying={} food_left={}",
            sim.delivered_total(),
            sim.carrying_count(),
            sim.food_remaining()
        );
    }
}
