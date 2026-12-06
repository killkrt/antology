//! Headless picture of the rendered scene (native developer tool, no window):
//! runs a backend (`--backend=cpu|gpu`, default cpu) for `--at=S` simulated
//! seconds, renders one frame offscreen with the real renderer and writes a
//! binary PPM.
//!
//! `cargo run --release -p antology -- --shot=<file.ppm> [--backend=gpu] [--at=60]
//!  [--ants=3000] [--px=1600x1000] [--overlay] [--view=x,z,distance[,yaw,pitch]]
//!  [--cmd="@20 food add 60 60 2;@60 food remove 60 60 5"]`
//!
//! `--cmd`: the `cmd=` list of the app (`command.rs`); only `food` and
//! `trail-life` commands act here (applied at their simulated time, between steps), so food edits
//! and their trails can be checked headless.
//!
//! Write into a scratch directory, never into the repo. Convert with
//! `sips -s format png in.ppm --out out.png`.

use antsim::{SIM_DT, Scenario};

use crate::backend::{CpuBackend, GpuBackend, GpuCtx, SimBackend};
use crate::camera::OrbitCamera;
use crate::command::{Command, parse_list};
use crate::platform::query_param;
use crate::render::{Globals, Renderer, Targets};

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

pub fn run(path: &str) -> Result<(), String> {
    let num = |name: &str, default: f32| query_param(name).and_then(|v| v.parse::<f32>().ok()).unwrap_or(default);
    let at = num("at", 60.0);
    let ants = num("ants", 3000.0) as u32;
    let (w, h) = query_param("px")
        .and_then(|v| v.split_once('x').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?))))
        .unwrap_or((1600u32, 1000u32));
    let overlay = query_param("overlay").is_some();

    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        force_fallback_adapter: false,
        compatible_surface: None,
        apply_limit_buckets: false,
    }))
    .map_err(|e| format!("no adapter: {e}"))?;
    let (device, queue) = pollster::block_on(
        adapter.request_device(&wgpu::DeviceDescriptor { required_limits: adapter.limits(), ..Default::default() }),
    )
    .map_err(|e| format!("request_device failed: {e}"))?;
    let ctx = GpuCtx { device: &device, queue: &queue, timer: None };

    let scenario = Scenario::default_with_population(ants);
    let mut backend: Box<dyn SimBackend> = match query_param("backend").as_deref().unwrap_or("cpu") {
        "cpu" => Box::new(CpuBackend::new(&device, scenario)?),
        "gpu" => Box::new(pollster::block_on(GpuBackend::new(&device, &queue, scenario))?),
        other => return Err(format!("unknown backend '{other}'")),
    };
    let steps = (at / SIM_DT).round() as u32;
    let mut schedule = parse_list(&query_param("cmd").unwrap_or_default())?;
    schedule.retain(|s| matches!(s.cmd, Command::Food { .. } | Command::TrailLife(_)));
    let t0 = std::time::Instant::now();
    let mut done = 0u32;
    while done < steps || !schedule.is_empty() {
        // Food commands due now (the pile estimate needs the newest readback).
        backend.prepare(&ctx, false);
        while let Some(s) = schedule.first().filter(|s| s.at.is_none_or(|t| (t / SIM_DT).round() as u32 <= done)) {
            match s.cmd {
                Command::Food { add, x, y, seconds } => {
                    let rate = if add { crate::tools::ADD_RATE } else { crate::tools::REMOVE_RATE };
                    let problem = crate::tools::apply(backend.as_mut(), add, x, y, (rate * seconds).round() as u32);
                    log::info!("t = {:.1} s: {:?} {}", done as f32 * SIM_DT, s.cmd, problem.unwrap_or(""));
                }
                Command::TrailLife(change) => {
                    let mut params = backend.scenario().params;
                    params.evaporation = 1.0 / change.apply(1.0 / params.evaporation);
                    backend.set_params(params);
                    log::info!("t = {:.1} s: trail life {:.0} s", done as f32 * SIM_DT, 1.0 / params.evaporation);
                }
                _ => {}
            }
            schedule.remove(0);
        }
        if done >= steps {
            break;
        }
        // Chunks of at most one simulated second (bounded command buffers on
        // the GPU), split at the next command.
        let next = schedule.first().and_then(|s| s.at).map_or(steps, |t| ((t / SIM_DT).round() as u32).max(done + 1));
        let n = (next.min(steps) - done).min(60);
        backend.step(&ctx, n);
        device.poll(wgpu::PollType::wait_indefinitely()).map_err(|e| format!("poll: {e}"))?;
        done += n;
    }
    backend.step(&ctx, 0);
    device.poll(wgpu::PollType::wait_indefinitely()).map_err(|e| format!("poll: {e}"))?;
    backend.prepare(&ctx, overlay);
    log::info!("{steps} steps in {:.1} s; {:?}", t0.elapsed().as_secs_f64(), backend.stats());

    let mut renderer = pollster::block_on(Renderer::new(&device, FORMAT))?;
    renderer.attach(&device, backend.buffers(), &backend.world());
    let targets = Targets::new(&device, w, h, FORMAT);
    let out = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("shot"),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let view = out.create_view(&wgpu::TextureViewDescriptor::default());

    let world = backend.world();
    let aspect = w as f32 / h as f32;
    let mut camera = OrbitCamera::framing(world.half * 0.8, aspect);
    if let Some(v) = query_param("view") {
        let p: Vec<f32> = v.split(',').filter_map(|s| s.parse().ok()).collect();
        if p.len() >= 3 {
            camera.target = glam::Vec3::new(p[0], 0.0, p[1]);
            camera.distance = p[2];
        }
        if p.len() >= 5 {
            camera.yaw = p[3];
            camera.pitch = p[4];
        }
    }
    let globals = Globals::new(camera.view_proj(aspect, world.half), at, &world, 10.0, if overlay { 2.0 } else { 0.0 });

    let row = (w * 4).div_ceil(256) * 256;
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("shot readback"),
        size: (row * h) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    renderer.encode(&queue, &mut encoder, &targets, &view, &globals, None);
    encoder.copy_texture_to_buffer(
        out.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(h) },
        },
        out.size(),
    );
    queue.submit([encoder.finish()]);
    readback.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("map failed"));
    device.poll(wgpu::PollType::wait_indefinitely()).map_err(|e| format!("poll: {e}"))?;
    let data = readback.slice(..).get_mapped_range().map_err(|e| format!("map: {e:?}"))?;
    let mut ppm = format!("P6\n{w} {h}\n255\n").into_bytes();
    for y in 0..h {
        let line = &data[(y * row) as usize..(y * row + w * 4) as usize];
        for px in line.as_chunks::<4>().0 {
            ppm.extend_from_slice(&px[..3]);
        }
    }
    std::fs::write(path, ppm).map_err(|e| format!("write {path}: {e}"))?;
    log::info!("wrote {path} ({w}x{h})");
    Ok(())
}
