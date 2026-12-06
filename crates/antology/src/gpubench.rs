//! Headless CPU-vs-GPU diff harness and GPU timing (native, no window; the
//! spike's `--gpubench`, rewritten for the M2 model). Runs `antsim::Sim` and
//! `backend::GpuBackend` from the same scenario for the same step counts.
//!
//! `cargo run --release -p antology -- --gpubench [--ants=1000,10000]
//!  [--scenario=default|crush] [--steps=600] [--checkpoints=60,300,600]
//!  [--cpu=0] [--detail]`
//!
//! Two kinds of comparison (both need the CPU run):
//! - **free-running** (`GPUBENCH-VALIDATE`, after steps 1, 2 and 10): both
//!   backends step on their own from the same scenario;
//! - **re-synced** (`GPUBENCH-STEP`, at step 1, 10 and every checkpoint): the
//!   CPU state is loaded into a second GPU backend (`GpuBackend::load`) and
//!   both run exactly one step. This tests every rule in the state it is in
//!   at that time (trails, deliveries, ants inside the nest, give-ups) with
//!   one step of error only.
//!
//! Why two: the averaged Jacobi correction divides by the number of contacts
//! of an ant, which jumps when a pair crosses the contact distance. A
//! rounding difference (neighbour order, GPU `sin` / `cos` / `exp`) can flip
//! that count and then moves the ant by a whole correction (up to ~1e-2 world
//! units) instead of ~1e-6; such ants make the next step differ for their
//! neighbours, so free-running trajectories diverge within tens of steps (the
//! spike saw the same). A step is therefore judged by how many ants differ
//! by more than rounding (`Tolerance::frac`), not by the maximum alone.
//!
//! Each comparison line: max |position difference| over slots alive on both,
//! the number of slots beyond 1e-4 and beyond 1e-3, slots whose flags differ,
//! pheromone field max |cell difference| and per-channel sums, food
//! delivered / remaining on both, and PASS / FAIL against `Tolerance`.
//!
//! `GPUBENCH` lines at each checkpoint (free-running): the overlap statistic
//! of both (`antsim::measure_contacts`; for the GPU also the `measure`
//! kernel on the same state, which must agree with the CPU function on the
//! GPU ants), population inside / carrying, delivered, food left, field sums;
//! wall ms per step of each backend over the window that ends there (GPU: one
//! submission per step, back to back, waited for at the end of the window,
//! so the GPU clock stays up; `docs/spike/LESSONS.md` L7). Exploratory unless
//! the machine was confirmed idle.
//!
//! **Food edits** (`GPUBENCH-EDIT`, at step 10): the CPU state is loaded into
//! a fresh GPU backend, the same edit sequence (grow, shrink, place in a new
//! slot, clear, trim) is applied to both, both run one step; the piles must
//! match exactly (centre, authored, remaining), the step must pass the
//! re-synced tolerance, and the GPU backend's pile estimate
//! (`SimBackend::piles`) must equal the real piles once the readback is back.
//!
//! `GPUBENCH-RESULT PASS|FAIL`; the process exits with status 1 on FAIL.

use std::time::Instant;

use antsim::{CHANNELS_PER_COLONY, PileEdit, Scenario, Sim, measure_contacts};

use crate::backend::gpu::Snapshot;
use crate::backend::{GpuBackend, GpuCtx, SimBackend};
use crate::platform::query_param;

const VALIDATE: [u32; 3] = [1, 2, 10];

/// Pass thresholds of one comparison.
struct Tolerance {
    /// Ants farther apart than this count as "differing" (beyond rounding).
    near: f32,
    /// At most this fraction of the live ants may differ (or have different
    /// flags): contact-count flips.
    frac: f64,
    /// Field: max |cell difference|.
    cell: f32,
    /// Field: max |sum difference| per channel, relative to the CPU sum.
    sum_rel: f64,
}

/// One deposit quantum (`antsim::DEPOSIT_SCALE`): an ant's deposit can round
/// to the neighbouring quantum (GPU `exp`), so a cell may differ by a few.
const QUANTUM: f32 = 1.0 / antsim::DEPOSIT_SCALE;

const RESYNCED: Tolerance = Tolerance { near: 1e-4, frac: 2e-3, cell: 4.0 * QUANTUM, sum_rel: 1e-5 };

/// Free-running: once an ant differs by more than rounding it may deposit
/// into the neighbouring cell (one deposit is up to `deposit * dt` = 0.017),
/// so from step 10 the field is judged by its sums only.
fn free_running(step: u32) -> Tolerance {
    match step {
        1 => Tolerance { near: 1e-4, frac: 2e-3, cell: 4.0 * QUANTUM, sum_rel: 1e-5 },
        2 => Tolerance { near: 1e-4, frac: 1e-2, cell: 8.0 * QUANTUM, sum_rel: 1e-4 },
        _ => Tolerance { near: 1e-3, frac: 5e-2, cell: f32::INFINITY, sum_rel: 1e-3 },
    }
}

fn list(name: &str, default: &str) -> Vec<u32> {
    query_param(name).unwrap_or_else(|| default.into()).split(',').filter_map(|s| s.trim().parse().ok()).collect()
}

fn field_sums(field: &[f32], cells: usize, channels: usize) -> Vec<f64> {
    (0..channels).map(|ch| field[ch * cells..(ch + 1) * cells].iter().map(|&v| v as f64).sum()).collect()
}

fn fmt_sums(v: &[f64]) -> String {
    v.iter().map(|s| format!("{s:.4}")).collect::<Vec<_>>().join("/")
}

/// Compare the CPU and GPU states; returns (line, pass).
fn compare(kind: &str, cpu: &Sim, gpu: &Snapshot, step: u32, tol: &Tolerance) -> (String, bool) {
    let (mut max_pos, mut beyond4, mut beyond3, mut flags, mut live) = (0.0f32, 0usize, 0usize, 0usize, 0usize);
    let mut worst: Vec<(f32, usize)> = Vec::new();
    for (i, (a, b)) in cpu.ants().iter().zip(&gpu.ants).enumerate() {
        live += (a.alive() || b.alive()) as usize;
        flags += (a.flags != b.flags) as usize;
        if a.alive() && b.alive() {
            let d = (a.pos[0] - b.pos[0]).abs().max((a.pos[1] - b.pos[1]).abs());
            max_pos = max_pos.max(d);
            beyond4 += (d > 1e-4) as usize;
            beyond3 += (d > 1e-3) as usize;
            if d > tol.near {
                worst.push((d, i));
            }
        }
    }
    let layout = cpu.field().layout;
    let channels = cpu.scenario().colonies.len() * CHANNELS_PER_COLONY;
    let n = layout.cells() * channels;
    let cf = &cpu.field().values()[..n];
    let max_cell = cf.iter().zip(&gpu.field[..n]).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
    let piles = cpu.food().len();
    let differing = worst.len().max(flags);
    let (gs, cs) =
        (field_sums(&gpu.field, layout.cells(), channels), field_sums(cpu.field().values(), layout.cells(), channels));
    let sum_rel = gs.iter().zip(&cs).map(|(g, c)| (g - c).abs() / c.abs().max(1.0)).fold(0.0f64, f64::max);
    let pass = differing as f64 <= tol.frac * live as f64 && max_cell <= tol.cell && sum_rel <= tol.sum_rel;
    let line = format!(
        "{kind} step={step} | max |pos gpu - cpu| {max_pos:.2e} | > 1e-4: {beyond4} | > 1e-3: {beyond3} | flags differ {flags} | of {live} live (allowed {:.0} beyond {:.0e}) | field max |cell| {max_cell:.2e} (<= {:.1e}) sums gpu {} cpu {} (rel {sum_rel:.1e} <= {:.0e}) | delivered gpu {} cpu {} | food gpu {} cpu {} | {}",
        tol.frac * live as f64,
        tol.near,
        tol.cell,
        fmt_sums(&gs),
        fmt_sums(&cs),
        tol.sum_rel,
        gpu.state.delivered_total(),
        cpu.delivered_total(),
        gpu.state.food_remaining(piles),
        cpu.food_remaining(),
        if pass { "PASS" } else { "FAIL" },
    );
    if query_param("detail").is_some() {
        worst.sort_by(|a, b| b.0.total_cmp(&a.0));
        for &(d, i) in worst.iter().take(4) {
            println!("  slot {i} |dpos| {d:.3e}\n    cpu {:?}\n    gpu {:?}", cpu.ants()[i], gpu.ants[i]);
        }
    }
    (line, pass)
}

/// The edit sequence of `GPUBENCH-EDIT` (default scenario: 4 piles).
fn edit_sequence(c: &Sim) -> Vec<(usize, PileEdit)> {
    let f = c.food();
    vec![
        (0, PileEdit::Grow { x: f[0].x + 1.0, y: f[0].y, amount: 500 }),
        (1, PileEdit::Shrink { amount: 300 }),
        (6, PileEdit::Place { x: -60.0, y: 40.0, amount: 1500 }),
        (2, PileEdit::Shrink { amount: 1_000_000 }),
        (2, PileEdit::Clear),
        (9, PileEdit::Place { x: 50.0, y: -50.0, amount: 800 }),
        (9, PileEdit::Clear),
        (6, PileEdit::Grow { x: -59.0, y: 40.5, amount: 70 }),
    ]
}

/// Food edits on both backends from the same state, then one step.
fn edit_check(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    scenario: &Scenario,
    c: &Sim,
    step: u32,
) -> Result<(String, bool), String> {
    let ctx = GpuCtx { device, queue, timer: None };
    let wait = || device.poll(wgpu::PollType::wait_indefinitely()).map(|_| ()).map_err(|e| format!("poll: {e}"));
    let mut g = pollster::block_on(GpuBackend::new(device, queue, scenario.clone()))?;
    g.load(queue, c);
    let mut c1 = c.clone();
    let edits = edit_sequence(c);
    for &(k, e) in &edits {
        c1.edit_pile(k, e);
    }
    g.edit_piles(&edits);
    // Before the step: the estimate already includes the queued edits.
    let mut pass = g.piles() == c1.food() && g.scenario().food == c1.scenario().food;
    c1.step(&|| 0.0);
    g.step(&ctx, 1);
    wait()?;
    g.prepare(&ctx, false);
    let snap = g.snapshot(device, queue);
    let n = c1.food().len();
    let gpu_piles: Vec<_> = snap.state.piles[..n]
        .iter()
        .map(|p| antsim::sim::FoodPile { x: p.center[0], y: p.center[1], authored: p.authored, remaining: p.remaining })
        .collect();
    let piles_equal = gpu_piles == c1.food();
    let trailing_clear = snap.state.piles[n..].iter().all(|p| p.authored == 0 && p.remaining == 0);
    let estimate = g.piles() == c1.food();
    pass &= piles_equal && trailing_clear && estimate;
    let (line, step_pass) = compare("GPUBENCH-EDIT", &c1, &snap, step + 1, &RESYNCED);
    Ok((
        format!(
            "{line} | piles equal {piles_equal} | slots after {n} clear {trailing_clear} | estimate equal {estimate}"
        ),
        pass && step_pass,
    ))
}

fn contact_line(c: &antsim::ContactStats) -> String {
    format!(
        "live {} pairs {} deep {} mean {:.3} % max {:.2} %",
        c.live,
        c.pairs,
        c.deep_pairs,
        100.0 * c.mean_fraction(),
        100.0 * c.max_fraction()
    )
}

pub fn run() -> Result<(), String> {
    let ants = list("ants", "1000,10000");
    let scenario_name = query_param("scenario").unwrap_or_else(|| "default".into());
    let crush = match scenario_name.as_str() {
        "default" => false,
        "crush" => true,
        other => return Err(format!("unknown scenario '{other}' (default, crush)")),
    };
    let steps = query_param("steps").and_then(|v| v.parse().ok()).unwrap_or(600u32).max(1);
    let mut checkpoints = list("checkpoints", "60,300,600");
    checkpoints.retain(|&c| c <= steps);
    if !checkpoints.contains(&steps) {
        checkpoints.push(steps);
    }
    let with_cpu = query_param("cpu").is_none_or(|v| v != "0");

    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        force_fallback_adapter: false,
        compatible_surface: None,
        apply_limit_buckets: false,
    }))
    .map_err(|e| format!("no adapter: {e}"))?;
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("gpubench"),
        required_limits: adapter.limits(),
        ..Default::default()
    }))
    .map_err(|e| format!("request_device failed: {e}"))?;
    device.on_uncaptured_error(std::sync::Arc::new(|e| panic!("uncaptured wgpu error: {e}")));
    println!(
        "GPUBENCH adapter {:?} | scenario {scenario_name} | steps {steps} | cpu {with_cpu}",
        adapter.get_info().name
    );
    let ctx = GpuCtx { device: &device, queue: &queue, timer: None };
    let wait = || device.poll(wgpu::PollType::wait_indefinitely()).map(|_| ()).map_err(|e| format!("poll: {e}"));

    let mut all_pass = true;
    for &n in &ants {
        let scenario = Scenario::default_with_population(n);
        let base_scenario = scenario.clone();
        let (half, piles) = (scenario.half, scenario.food.len());
        let mut cpu = if with_cpu { Some(Sim::new(scenario.clone(), n as usize)?) } else { None };
        if let Some(c) = cpu.as_mut() {
            c.crush = crush;
        }
        let mut gpu = pollster::block_on(GpuBackend::new(&device, &queue, scenario.clone()))?;
        gpu.set_crush(crush);
        let mut probe =
            if with_cpu { Some(pollster::block_on(GpuBackend::new(&device, &queue, scenario))?) } else { None };
        if let Some(p) = probe.as_mut() {
            p.set_crush(crush);
        }
        let resync: Vec<u32> = [1, 10].into_iter().chain(checkpoints.iter().copied()).collect();
        let mut marks: Vec<u32> =
            checkpoints.iter().copied().chain(VALIDATE.into_iter().chain([1, 10]).filter(|&v| v <= steps)).collect();
        marks.sort_unstable();
        marks.dedup();
        let tag = format!("ants={n} scenario={scenario_name}");
        let mut done = 0u32;
        for &m in &marks {
            let k = m - done;
            let t0 = Instant::now();
            for _ in 0..k {
                gpu.step(&ctx, 1);
            }
            wait()?;
            let gpu_ms = t0.elapsed().as_secs_f64() * 1000.0 / k as f64;
            let cpu_ms = cpu.as_mut().map(|c| {
                let t1 = Instant::now();
                for _ in 0..k {
                    c.step(&|| 0.0);
                }
                t1.elapsed().as_secs_f64() * 1000.0 / k as f64
            });
            done = m;
            if let Some(c) = cpu.as_ref() {
                if VALIDATE.contains(&m) {
                    let (line, pass) =
                        compare("GPUBENCH-VALIDATE", c, &gpu.snapshot(&device, &queue), m, &free_running(m));
                    all_pass &= pass;
                    println!("{line} | {tag}");
                }
                if resync.contains(&m)
                    && let Some(p) = probe.as_mut()
                {
                    let mut c1 = c.clone();
                    p.load(&queue, c);
                    c1.step(&|| 0.0);
                    p.step(&ctx, 1);
                    wait()?;
                    let (line, pass) = compare("GPUBENCH-STEP", &c1, &p.snapshot(&device, &queue), m + 1, &RESYNCED);
                    all_pass &= pass;
                    println!("{line} | {tag}");
                }
                if m == 10 && !crush {
                    let (line, pass) = edit_check(&device, &queue, &base_scenario, c, m)?;
                    all_pass &= pass;
                    println!("{line} | {tag}");
                }
            }
            if checkpoints.contains(&m) {
                gpu.request_overlap();
                gpu.step(&ctx, 0);
                wait()?;
                let snap = gpu.snapshot(&device, &queue);
                let kernel = snap.state.overlap().ok_or("no GPU overlap measurement")?;
                let recount = measure_contacts(&snap.ants, half);
                // The kernel and the CPU function must agree on the same state.
                let same = kernel.live == recount.live
                    && kernel.pairs == recount.pairs
                    && kernel.deep_pairs == recount.deep_pairs
                    && (kernel.mean_overlap - recount.mean_overlap).abs() <= 1e-4;
                all_pass &= same;
                let inside = snap.ants.iter().filter(|a| a.alive() && a.inside()).count();
                let carrying = snap.ants.iter().filter(|a| a.alive() && a.carrying()).count();
                let channels = gpu.world().colonies as usize * CHANNELS_PER_COLONY;
                let cells = gpu.world().field.cells();
                let mut line = format!(
                    "GPUBENCH {tag} step={m} t={:.1}s | gpu: {} | measure kernel {} | inside {inside} carrying {carrying} delivered {} food {} field {} | gpu {gpu_ms:.3} ms/step",
                    m as f64 / 60.0,
                    contact_line(&recount),
                    if same { "matches" } else { "DIFFERS" },
                    snap.state.delivered_total(),
                    snap.state.food_remaining(piles),
                    fmt_sums(&field_sums(&snap.field, cells, channels)),
                );
                if let (Some(c), Some(ms)) = (cpu.as_ref(), cpu_ms) {
                    line += &format!(
                        " || cpu: {} | inside {} carrying {} delivered {} food {} field {} | cpu {ms:.3} ms/step",
                        contact_line(&c.contact_stats()),
                        c.inside_count(),
                        c.carrying_count(),
                        c.delivered_total(),
                        c.food_remaining(),
                        fmt_sums(&field_sums(c.field().values(), cells, channels)),
                    );
                }
                println!("{line}");
            }
        }
    }
    println!("GPUBENCH-RESULT {}", if all_pass { "PASS" } else { "FAIL" });
    if !all_pass {
        std::process::exit(1);
    }
    Ok(())
}
