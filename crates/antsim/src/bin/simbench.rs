//! Headless benchmark of the CPU reference step: per-stage step time and
//! contact (overlap) statistics. Prints one `SIMBENCH` line per
//! (ants, scenario), plus `SIMTRACE` lines every `--every` simulated seconds.
//!
//! Native:  cargo run --release -p antsim --bin simbench -- --ants=1000,10000,50000
//! V8/WASM: cargo build --release -p antsim --bin simbench --target wasm32-wasip1
//!          node tools/run_wasi.mjs target/wasm32-wasip1/release/simbench.wasm --ants=...
//!
//! Options:
//!   --ants=a,b,c          ant counts (default 1000,10000,50000)
//!   --scenario=a,b        default (foraging, default scenario) and / or crush
//!                         (every ant walks to the nest centre forever); default both
//!   --seconds=S           simulated seconds measured (default 10)
//!   --warmup=S            simulated seconds before measuring (default 2)
//!   --every=S             SIMTRACE interval in simulated seconds (0 = off, default 0)
//!   --where=1             print where the blocked ants and the deep overlaps are
//!   --seed=N              scenario seed (default 1)
//!   --half=F --nest=F     world half-size (default max(100, sqrt(ants)): the density
//!                         of 10k ants in the default world), authored nest radius
//!   parameter overrides (`Params` fields): --blend --look (look_strength)
//!     --horizon --range --cmass --iters --stab --omega --deposit --homing
//!     --give-up --retreat --wander --evaporation --trail-decay

use std::time::Instant;

use antsim::{SIM_DT, Scenario, Sim};

fn arg(name: &str) -> Option<String> {
    std::env::args().skip(1).find_map(|a| {
        let (k, v) = a.strip_prefix("--")?.split_once('=')?;
        (k == name).then(|| v.to_string())
    })
}

fn num<T: std::str::FromStr>(name: &str, default: T) -> T {
    arg(name).and_then(|v| v.parse().ok()).unwrap_or(default)
}

fn stat(mut v: Vec<f64>) -> (f64, f64, f64, f64) {
    if v.is_empty() {
        return (0.0, 0.0, 0.0, 0.0);
    }
    v.sort_by(|a, b| a.total_cmp(b));
    let pct = |p: f64| v[(((v.len() - 1) as f64) * p).round() as usize];
    (v.iter().sum::<f64>() / v.len() as f64, pct(0.5), pct(0.95), v[v.len() - 1])
}

fn main() {
    let ants: Vec<u32> = arg("ants")
        .unwrap_or_else(|| "1000,10000,50000".into())
        .split(',')
        .filter_map(|s| s.trim().parse().ok())
        .collect();
    let scenarios: Vec<String> =
        arg("scenario").unwrap_or_else(|| "default,crush".into()).split(',').map(|s| s.trim().to_string()).collect();
    let steps = ((num("seconds", 10.0f32) / SIM_DT).round() as usize).max(1);
    let warmup = (num("warmup", 2.0f32) / SIM_DT).round() as usize;
    let every = (num("every", 0.0f32) / SIM_DT).round() as usize;
    let origin = Instant::now();
    let clock = move || origin.elapsed().as_secs_f64() * 1000.0;
    let target = if cfg!(target_arch = "wasm32") { "wasm32" } else { "native" };

    for &n in &ants {
        for sc in &scenarios {
            // Keep the default density (10k ants in the default world) for
            // larger counts unless --half says otherwise.
            let half = num("half", antsim::scenario::DEFAULT_HALF.max((n as f32).sqrt()));
            let mut scenario = Scenario::default_sized(n, half);
            scenario.seed = num("seed", scenario.seed);
            scenario.colonies[0].nest.r = num("nest", scenario.colonies[0].nest.r);
            let p = &mut scenario.params;
            p.iterations = num("iters", p.iterations);
            p.omega = num("omega", p.omega);
            p.stability_iterations = num("stab", p.stability_iterations);
            p.blend = num("blend", p.blend);
            p.give_up_after = num("give-up", p.give_up_after);
            p.retreat_time = num("retreat", p.retreat_time);
            p.deposit = num("deposit", p.deposit);
            p.homing = num("homing", p.homing);
            p.look_strength = num("look", p.look_strength);
            p.look_horizon = num("horizon", p.look_horizon);
            p.look_range = num("range", p.look_range);
            p.carrier_mass = num("cmass", p.carrier_mass);
            p.wander = num("wander", p.wander);
            p.evaporation = num("evaporation", p.evaporation);
            p.trail_decay = num("trail-decay", p.trail_decay);
            let params = *p;
            let mut sim = match Sim::new(scenario, n as usize) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("ants={n} scenario={sc}: {e}");
                    continue;
                }
            };
            match sc.as_str() {
                "default" => {}
                "crush" => sim.crush = true,
                other => {
                    eprintln!("unknown scenario {other}");
                    continue;
                }
            }
            for _ in 0..warmup {
                sim.step(&clock);
            }
            let mut st: [Vec<f64>; 8] = Default::default();
            for k in 1..=steps {
                sim.step(&clock);
                let t = sim.times;
                for (v, x) in
                    st.iter_mut().zip([t.spawn, t.behaviour, t.grid, t.contacts, t.finish, t.field, t.food, t.total()])
                {
                    v.push(x);
                }
                if every > 0 && k % every == 0 {
                    let c = sim.contact_stats();
                    let nest = sim.nest(0);
                    let (mut dc, mut nc, mut ds, mut ns) = (0.0f64, 0u32, 0.0f64, 0u32);
                    let (mut blocked, mut align) = (0u32, 0.0f64);
                    for a in sim.ants().iter().filter(|a| a.on_surface()) {
                        let d = (a.pos[0] - nest.x).hypot(a.pos[1] - nest.y) as f64;
                        blocked += (a.blocked > 0.0) as u32;
                        if a.carrying() {
                            let to = (nest.y - a.pos[1]).atan2(nest.x - a.pos[0]);
                            align += (to - a.heading).cos() as f64;
                            (dc, nc) = (dc + d, nc + 1);
                        } else {
                            (ds, ns) = (ds + d, ns + 1);
                        }
                    }
                    println!(
                        "SIMTRACE {target} ants={n} scenario={sc} t={:.1}s delivered={} carrying={} inside={} food_left={} nest dist carrying={:.1} searching={:.1} blocked={} carrying heading->nest cos={:.2} | pairs={} deep={} overlap mean={:.4} ({:.2}% diam) max={:.3}",
                        sim.steps() as f32 * SIM_DT,
                        sim.delivered_total(),
                        sim.carrying_count(),
                        sim.inside_count(),
                        sim.food_remaining(),
                        dc / nc.max(1) as f64,
                        ds / ns.max(1) as f64,
                        blocked,
                        align / nc.max(1) as f64,
                        c.pairs,
                        c.deep_pairs,
                        c.mean_overlap,
                        100.0 * c.mean_fraction(),
                        c.max_overlap,
                    );
                }
            }
            if arg("where").is_some() {
                // Diagnostic: where are the blocked ants?
                let mut h = [[0u32; 2]; 3];
                for a in sim.ants().iter().filter(|a| a.on_surface() && a.blocked > 0.0) {
                    let near = |x: f32, y: f32, r: f32| (a.pos[0] - x).hypot(a.pos[1] - y) < r + 6.0;
                    let nest = sim.nest(0);
                    let k = if near(nest.x, nest.y, nest.r) {
                        0
                    } else if sim.food().iter().any(|f| near(f.x, f.y, f.circle().r)) {
                        1
                    } else {
                        2
                    };
                    h[k][a.carrying() as usize] += 1;
                }
                let ants = sim.ants();
                let mut g = antsim::Grid::new(sim.scenario().half, ants.len(), antsim::CONTACT_DIST);
                g.build(ants);
                let nest = sim.nest(0);
                let deep_d = antsim::CONTACT_DIST * 0.95;
                // [both searching, mixed, both carrying] x distance band (<6, <15, <30, rest)
                let mut by = [[0u32; 4]; 3];
                let mut speeds = [0u32; 3];
                for (i, a) in ants.iter().enumerate().filter(|(_, a)| a.on_surface()) {
                    g.for_each_near(a.pos[0], a.pos[1], |j| {
                        let b = &ants[j];
                        let (dx, dy) = (b.pos[0] - a.pos[0], b.pos[1] - a.pos[1]);
                        if j > i && dx * dx + dy * dy < deep_d * deep_d {
                            let k = a.carrying() as usize + b.carrying() as usize;
                            let r = (a.pos[0] - nest.x).hypot(a.pos[1] - nest.y);
                            let band = if r < 6.0 {
                                0
                            } else if r < 15.0 {
                                1
                            } else if r < 30.0 {
                                2
                            } else {
                                3
                            };
                            by[k][band] += 1;
                            speeds[(a.blocked > 0.0) as usize + (b.blocked > 0.0) as usize] += 1;
                        }
                    });
                }
                println!(
                    "WHERE deep pairs by state [ss, sc, cc] x nest dist [<6,<15,<30,rest]: {by:?}; blocked members [0,1,2]: {speeds:?}"
                );
                let (mut cnt, mut outc, mut tim, mut blk, mut fresh) = (0u32, 0.0f64, 0.0f64, 0u32, 0u32);
                for a in ants.iter().filter(|a| a.on_surface() && !a.carrying()) {
                    let (dx, dy) = (a.pos[0] - nest.x, a.pos[1] - nest.y);
                    let r = dx.hypot(dy);
                    if r < 15.0 && r > 1e-3 {
                        cnt += 1;
                        outc += ((dx * a.heading.cos() + dy * a.heading.sin()) / r) as f64;
                        tim += a.timer as f64;
                        blk += (a.blocked > 0.0) as u32;
                        fresh += (a.timer < 5.0) as u32;
                    }
                }
                println!(
                    "WHERE searchers within 15 of nest: {cnt}, mean cos(heading, outward) {:.2}, mean timer {:.1}s, timer<5s {fresh}, blocked {blk}",
                    outc / cnt.max(1) as f64,
                    tim / cnt.max(1) as f64
                );
                println!("WHERE blocked [searching, carrying]: nest {:?} food {:?} elsewhere {:?}", h[0], h[1], h[2]);
            }
            let c = sim.contact_stats();
            let m = |v: &Vec<f64>| format!("{:.3}", stat(v.clone()).0);
            let (mean, p50, p95, max) = stat(st[7].clone());
            println!(
                "SIMBENCH {target} ants={n} scenario={sc} half={} iters={} omega={} blend={} look={} steps={steps} warmup={warmup} | mean ms: spawn {} behaviour {} grid {} contacts {} finish {} field {} food {} | total mean {mean:.3} p50 {p50:.3} p95 {p95:.3} max {max:.3} | end: pairs {} deep {} overlap mean {:.4} ({:.2}% diam) max {:.3} | delivered {} carrying {} food_left {}",
                sim.scenario().half,
                params.iterations,
                params.omega,
                params.blend,
                params.look_strength,
                m(&st[0]),
                m(&st[1]),
                m(&st[2]),
                m(&st[3]),
                m(&st[4]),
                m(&st[5]),
                m(&st[6]),
                c.pairs,
                c.deep_pairs,
                c.mean_overlap,
                100.0 * c.mean_fraction(),
                c.max_overlap,
                sim.delivered_total(),
                sim.carrying_count(),
                sim.food_remaining(),
            );
        }
    }
}
