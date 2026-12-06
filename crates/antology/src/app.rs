//! Application: window, GPU start-up, simulation backend, frame loop, camera
//! input, status line.
//!
//! One colony on the default scenario, simulated by the GPU backend (M4,
//! default) or the CPU backend (`backend=cpu`), rendered as instanced ants,
//! mounds and the optional pheromone overlay. `measure=S` runs a fixed-length
//! measurement (`measure.rs`); with `report=PORT` the result line goes to a
//! local listener and the app halts (unattended browser batches, T11);
//! natively `quit` exits after it.
//! Controls until the M5 UI (keyboard shortcuts are developer-level):
//! - mouse (F1 desktop): wheel = zoom, right-drag = orbit, left-drag (the
//!   navigate tool, the only tool so far), middle-drag or Shift+drag = pan;
//! - touch: one finger orbits, two fingers pan / pinch / twist (M13 reworks it);
//! - keys: WASD / arrows pan, Q / E rotate, R / F tilt, + / - zoom, C reset
//!   view, P pheromone overlay, Space pause, 1-4 speed 1x / 2x / 4x / 8x.
//!
//! M5 introduces the platform-neutral command type and the real UI (`PRODUCT.md` T8).

use std::collections::HashSet;
use std::sync::Arc;

use antsim::{SIM_DT, Scenario};
use winit::application::ApplicationHandler;
use winit::event::{ElementState, KeyEvent, MouseButton, MouseScrollDelta, Touch, TouchPhase, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoopProxy};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};

use crate::backend::{CpuBackend, GpuBackend, SimBackend};
use crate::camera::OrbitCamera;
use crate::frame_stats::{DROPPED_MS, FrameStats};
use crate::gpu::Gpu;
use crate::measure::Measurement;
use crate::platform;
use crate::render::Globals;
use crate::timing::GpuTimes;

/// Default ant count of the GPU backend: the desktop guarantee (PRODUCT §2).
/// Override with `ants=N`.
const DEFAULT_ANTS_GPU: u32 = 10_000;
/// Default ant count of the CPU backend: low enough to hold 60 fps in Chrome
/// (M3: 4.6 ms per step at 3k in Chrome).
const DEFAULT_ANTS_CPU: u32 = 3000;
const MAX_ANTS: u32 = 200_000;
const GRID_SPACING: f32 = 10.0;
/// The initial view frames this fraction of the world (all default food piles
/// stay in view; ants are bigger on screen than with the whole world framed).
const FRAME_FRACTION: f32 = 0.8;
/// Pheromone overlay display gain: shown opacity = 1 - exp(-value * gain).
const OVERLAY_GAIN: f32 = 2.0;
/// Time speeds selectable with keys 1-4 (F2).
const SPEEDS: [u32; 4] = [1, 2, 4, 8];
/// At most this many steps per frame per unit of speed: a slow frame catches
/// up a little, a long stall is dropped instead of replayed.
const CATCH_UP: u32 = 2;
const STATUS_REFRESH_MS: f64 = 500.0;
const STATS_WINDOW_MS: f64 = 2000.0;
/// A gap longer than this between frames is a pause (hidden tab, occluded
/// window), not a slow frame: it is not counted in the statistics and the
/// simulation does not try to catch up.
const PAUSE_GAP_MS: f64 = 1000.0;
/// Keyboard camera rates: pan in camera distances per second, rotation and
/// tilt in rad / s, zoom in wheel steps per second.
const KEY_PAN: f32 = 0.8;
const KEY_TURN: f32 = 1.5;
const KEY_ZOOM: f32 = 8.0;

pub enum UserEvent {
    GpuReady(Result<Box<Gpu>, String>),
    BackendReady(Result<Box<dyn SimBackend>, String>),
}

#[derive(Clone, Copy, PartialEq)]
enum Drag {
    None,
    Orbit,
    Pan,
}

struct Input {
    drag: Drag,
    cursor: Option<(f64, f64)>,
    /// Active touch points (id, physical position); at most two are tracked.
    touches: Vec<(u64, (f64, f64))>,
    /// Held keys that move the camera continuously.
    held: HashSet<KeyCode>,
}

/// Fixed-step clock: real time × speed is turned into whole `SIM_DT` steps.
struct SimClock {
    paused: bool,
    speed: u32,
    /// Simulated time owed (s), in [-SIM_DT / 2, SIM_DT / 2) after each frame.
    debt: f64,
    /// Steps and real time since the last status refresh (speed reached).
    window_steps: u64,
    window_ms: f64,
    reached: Option<f64>,
}

impl SimClock {
    /// Steps to run for a frame that follows the previous one by `interval_ms`.
    /// Rounding (not flooring) keeps exactly one step per frame at 60 Hz
    /// despite timer jitter.
    fn steps(&mut self, interval_ms: f64) -> u32 {
        self.window_ms += interval_ms;
        if self.paused {
            self.debt = 0.0;
            return 0;
        }
        self.debt += interval_ms / 1000.0 * self.speed as f64;
        let mut n = (self.debt / SIM_DT as f64).round().max(0.0) as u32;
        self.debt -= n as f64 * SIM_DT as f64;
        let cap = CATCH_UP * self.speed;
        if n > cap {
            n = cap;
            self.debt = 0.0;
        }
        self.window_steps += n as u64;
        n
    }

    fn refresh_reached(&mut self) {
        self.reached =
            (self.window_ms > 0.0).then(|| self.window_steps as f64 * SIM_DT as f64 / (self.window_ms / 1000.0));
        self.window_steps = 0;
        self.window_ms = 0.0;
    }
}

pub struct App {
    /// Taken on the first resume (start-up runs once).
    proxy: Option<EventLoopProxy<UserEvent>>,
    /// For later async work (backend creation).
    events: Option<EventLoopProxy<UserEvent>>,
    gpu: Option<Gpu>,
    backend: Option<Box<dyn SimBackend>>,
    camera: OrbitCamera,
    input: Input,
    clock: SimClock,
    overlay: bool,
    stats: FrameStats,
    start_ms: f64,
    last_frame_ms: Option<f64>,
    last_status_ms: f64,
    measurement: Option<Measurement>,
    /// Set after a reported measurement: no more frames.
    halted: bool,
}

impl App {
    pub fn new(proxy: EventLoopProxy<UserEvent>) -> Self {
        let measurement = platform::query_param("measure")
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|&s| s > 0.0)
            .map(|s| Measurement::new(s, platform::now_ms()));
        Self {
            events: Some(proxy.clone()),
            proxy: Some(proxy),
            gpu: None,
            backend: None,
            camera: OrbitCamera::framing(antsim::scenario::DEFAULT_HALF * FRAME_FRACTION, 1.6),
            input: Input { drag: Drag::None, cursor: None, touches: Vec::new(), held: HashSet::new() },
            clock: SimClock { paused: false, speed: 1, debt: 0.0, window_steps: 0, window_ms: 0.0, reached: None },
            overlay: false,
            stats: FrameStats::new(STATS_WINDOW_MS),
            start_ms: platform::now_ms(),
            last_frame_ms: None,
            last_status_ms: f64::NEG_INFINITY,
            measurement,
            halted: false,
        }
    }

    fn half_world(&self) -> f32 {
        self.backend.as_ref().map_or(antsim::scenario::DEFAULT_HALF, |b| b.world().half)
    }

    fn reset_view(&mut self) {
        let aspect = self.gpu.as_ref().map_or(1.6, |g| g.aspect());
        self.camera.frame(self.half_world() * FRAME_FRACTION, aspect);
    }

    /// Create the simulation backend (`backend=gpu|cpu`, `ants=N`); the GPU
    /// backend is built asynchronously and arrives as `BackendReady`.
    fn start_simulation(&mut self) -> Result<(), String> {
        let gpu = self.gpu.as_ref().ok_or("no GPU")?;
        let backend_name = platform::query_param("backend").unwrap_or_else(|| "gpu".into());
        let default_ants = if backend_name == "cpu" { DEFAULT_ANTS_CPU } else { DEFAULT_ANTS_GPU };
        let ants = platform::query_param("ants").and_then(|v| v.parse::<u32>().ok()).unwrap_or(default_ants);
        let scenario = Scenario::default_with_population(ants.clamp(1, MAX_ANTS));
        match backend_name.as_str() {
            "cpu" => {
                let backend = CpuBackend::new(gpu.ctx().device, scenario)?;
                self.backend_ready(Box::new(backend));
            }
            "gpu" => {
                let (device, queue) = gpu.handles();
                let proxy = self.events.clone().ok_or("no event proxy")?;
                platform::spawn(async move {
                    let result =
                        GpuBackend::new(&device, &queue, scenario).await.map(|b| Box::new(b) as Box<dyn SimBackend>);
                    let _ = proxy.send_event(UserEvent::BackendReady(result));
                });
            }
            other => return Err(format!("unknown backend '{other}' (available: gpu, cpu)")),
        }
        Ok(())
    }

    fn backend_ready(&mut self, backend: Box<dyn SimBackend>) {
        if let Some(gpu) = self.gpu.as_mut() {
            gpu.attach(backend.as_ref());
        }
        log::info!("simulation: backend {}, world {:?}", backend.name(), backend.world());
        self.backend = Some(backend);
        self.reset_view();
    }

    fn redraw(&mut self) {
        if self.halted {
            return;
        }
        let now = platform::now_ms();
        let (interval, measured_interval) = match self.last_frame_ms {
            Some(last) if now - last > PAUSE_GAP_MS => {
                self.stats.break_sequence();
                (SIM_DT as f64 * 1000.0, None)
            }
            Some(last) => (now - last, Some(now - last)),
            None => (SIM_DT as f64 * 1000.0, None),
        };
        self.last_frame_ms = Some(now);
        self.keyboard_camera((interval / 1000.0).min(0.1) as f32);
        let steps = self.clock.steps(interval);
        let half = self.half_world();
        self.camera.clamp_target(half);

        let Some(gpu) = self.gpu.as_mut() else { return };
        let gpu_sample = gpu.poll();
        let Some(backend) = self.backend.as_mut() else {
            gpu.window.request_redraw();
            return;
        };
        let refresh = now - self.last_status_ms >= STATUS_REFRESH_MS;
        if refresh {
            backend.request_overlap();
        }
        let ctx = gpu.ctx();
        backend.step(&ctx, steps);
        backend.prepare(&ctx, self.overlay);
        let world = backend.world();
        let globals = Globals::new(
            self.camera.view_proj(gpu.aspect(), half),
            ((now - self.start_ms) / 1000.0) as f32,
            &world,
            GRID_SPACING,
            if self.overlay { OVERLAY_GAIN } else { 0.0 },
        );
        let presented = gpu.render(&globals);
        if presented {
            self.stats.frame(now);
        }
        let done =
            presented && self.measurement.as_mut().is_some_and(|m| m.frame(now, measured_interval, gpu_sample, steps));

        if refresh || done {
            self.last_status_ms = now;
            self.clock.refresh_reached();
            let (w, h) = gpu.size();
            let frame = match (self.stats.fps(), self.stats.mean_ms()) {
                (Some(fps), Some(mean)) => format!(
                    "{fps:.1} fps · {mean:.1} ms · {:.1} % > {DROPPED_MS} ms · {w}×{h} px",
                    self.stats.dropped_fraction() * 100.0
                ),
                _ => format!("– fps · {w}×{h} px"),
            };
            let mut sim = sim_line(backend.as_ref(), &self.clock, self.overlay, gpu.gpu_times);
            if let Some(m) = &self.measurement {
                sim += &format!(" · measuring {:.0} %", m.progress() * 100.0);
            }
            platform::show_status(
                &gpu.window,
                &platform::Status { frame: &frame, sim: &sim, adapter: &gpu.adapter_line, limits: &gpu.limits_line },
            );
        }
        if done {
            self.finish_measurement();
            if self.halted {
                return;
            }
        }
        if let Some(gpu) = self.gpu.as_ref() {
            gpu.window.request_redraw();
        }
    }

    /// Build the `MEASURE` line, log / report it; halt when reporting.
    fn finish_measurement(&mut self) {
        let (Some(m), Some(gpu), Some(backend)) = (self.measurement.take(), self.gpu.as_ref(), self.backend.as_ref())
        else {
            return;
        };
        let (w, h) = gpu.size();
        let s = backend.stats();
        let world = backend.world();
        let c = &self.camera;
        let overlap = s.overlap.map_or("n/a".into(), |o| format!("{:.2}%", 100.0 * o.mean_fraction()));
        let line = format!(
            "MEASURE backend={} ants={} {} sim_t={:.1}s delivered={} overlap={overlap} [canvas {w}x{h} px] [view target=({:.1},{:.1}) distance={:.1} yaw={:.2} pitch={:.2} world_half={}] [{}] [{}]",
            backend.name(),
            world.capacity,
            m.summary(),
            s.steps as f64 * SIM_DT as f64,
            s.delivered,
            c.target.x,
            c.target.z,
            c.distance,
            c.yaw,
            c.pitch,
            world.half,
            gpu.adapter_line,
            platform::user_agent(),
        );
        log::info!("{line}");
        if platform::report(&line) {
            self.halted = true;
            platform::show_message(&format!("halted after reporting:\n{line}"));
        }
    }

    /// Continuous camera motion from held keys.
    fn keyboard_camera(&mut self, dt: f32) {
        let held = |codes: &[KeyCode]| codes.iter().any(|c| self.input.held.contains(c));
        let axis = |pos: &[KeyCode], neg: &[KeyCode]| held(pos) as i32 as f32 - held(neg) as i32 as f32;
        let right = axis(&[KeyCode::KeyD, KeyCode::ArrowRight], &[KeyCode::KeyA, KeyCode::ArrowLeft]);
        let forward = axis(&[KeyCode::KeyW, KeyCode::ArrowUp], &[KeyCode::KeyS, KeyCode::ArrowDown]);
        let turn = axis(&[KeyCode::KeyE], &[KeyCode::KeyQ]);
        let tilt = axis(&[KeyCode::KeyR], &[KeyCode::KeyF]);
        let zoom = axis(&[KeyCode::Equal, KeyCode::NumpadAdd], &[KeyCode::Minus, KeyCode::NumpadSubtract]);
        if right != 0.0 || forward != 0.0 {
            self.camera.move_by(right * KEY_PAN * dt, forward * KEY_PAN * dt);
        }
        if turn != 0.0 || tilt != 0.0 {
            // `orbit` takes pixels at 0.005 rad / px.
            self.camera.orbit(turn * KEY_TURN * dt / 0.005, tilt * KEY_TURN * dt / 0.005);
        }
        if zoom != 0.0 {
            self.camera.zoom(zoom * KEY_ZOOM * dt);
        }
    }

    fn key(&mut self, event: KeyEvent) {
        let PhysicalKey::Code(code) = event.physical_key else { return };
        let down = event.state == ElementState::Pressed;
        if !down {
            self.input.held.remove(&code);
            return;
        }
        self.input.held.insert(code);
        if event.repeat {
            return;
        }
        match code {
            KeyCode::KeyP => self.overlay = !self.overlay,
            KeyCode::Space => self.clock.paused = !self.clock.paused,
            KeyCode::Digit1 | KeyCode::Digit2 | KeyCode::Digit3 | KeyCode::Digit4 => {
                let i = [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4]
                    .iter()
                    .position(|&c| c == code)
                    .unwrap_or(0);
                self.clock.speed = SPEEDS[i];
                self.clock.paused = false;
            }
            KeyCode::KeyC => self.reset_view(),
            _ => {}
        }
    }

    fn viewport(&self) -> (f32, f32) {
        self.gpu.as_ref().map_or((1.0, 1.0), |g| (g.window.scale_factor() as f32, g.size().1 as f32))
    }

    /// Touch gestures (winit reports touch pointers only as `Touch`): one
    /// finger orbits, two fingers pan (midpoint), pinch (distance ratio) and
    /// twist (angle) at the same time. Reworked in M13.
    fn touch(&mut self, t: Touch) {
        let p = (t.location.x, t.location.y);
        let (scale, viewport_h) = self.viewport();
        let touches = &mut self.input.touches;
        match t.phase {
            TouchPhase::Started => {
                if touches.len() < 2 {
                    touches.push((t.id, p));
                }
            }
            TouchPhase::Ended | TouchPhase::Cancelled => touches.retain(|&(id, _)| id != t.id),
            TouchPhase::Moved => {
                let Some(i) = touches.iter().position(|&(id, _)| id == t.id) else { return };
                let before: Vec<(f64, f64)> = touches.iter().map(|&(_, q)| q).collect();
                touches[i].1 = p;
                let after: Vec<(f64, f64)> = touches.iter().map(|&(_, q)| q).collect();
                match after.len() {
                    1 => {
                        // Physical pixels, normalised to the feel of a mouse drag on a 2x display.
                        let k = 2.0 / scale.max(0.5);
                        let (dx, dy) = ((after[0].0 - before[0].0) as f32, (after[0].1 - before[0].1) as f32);
                        self.camera.orbit(dx * k, dy * k);
                    }
                    2 => {
                        let mid = |v: &[(f64, f64)]| ((v[0].0 + v[1].0) * 0.5, (v[0].1 + v[1].1) * 0.5);
                        let span = |v: &[(f64, f64)]| (v[1].0 - v[0].0, v[1].1 - v[0].1);
                        let (m0, m1) = (mid(&before), mid(&after));
                        self.camera.pan((m1.0 - m0.0) as f32, (m1.1 - m0.1) as f32, viewport_h);
                        let (s0, s1) = (span(&before), span(&after));
                        let (d0, d1) = (s0.0.hypot(s0.1), s1.0.hypot(s1.1));
                        if d0 > 1.0 && d1 > 1.0 {
                            self.camera.zoom_by((d1 / d0) as f32);
                            let mut da = s1.1.atan2(s1.0) - s0.1.atan2(s0.0);
                            if da > std::f64::consts::PI {
                                da -= std::f64::consts::TAU;
                            } else if da < -std::f64::consts::PI {
                                da += std::f64::consts::TAU;
                            }
                            self.camera.twist(da as f32);
                        }
                    }
                    _ => {}
                }
            }
        }
    }
}

/// Status line of the simulation.
fn sim_line(backend: &dyn SimBackend, clock: &SimClock, overlay: bool, gpu: Option<GpuTimes>) -> String {
    let s = backend.stats();
    let mut step = backend.last_step_ms().map_or(String::new(), |ms| format!(" · step {ms:.2} ms"));
    if let Some(g) = gpu {
        if let Some(sim) = g.sim_ms {
            step += &format!(" · gpu sim {sim:.2} ms");
        }
        step += &format!(" · gpu render {:.2} ms", g.render_ms);
    }
    if let Some(o) = s.overlap {
        step += &format!(" · overlap {:.2} %", 100.0 * o.mean_fraction());
    }
    let speed = if clock.paused {
        "paused".to_string()
    } else {
        let reached = clock.reached.map_or(String::new(), |r| format!(" (reached {r:.1}×)"));
        format!("{}×{reached}", clock.speed)
    };
    format!(
        "{} · t {:.0} s · ants {} ({} on surface, {} carrying) · delivered {} · food left {}{step} · {speed} · overlay {}",
        backend.name(),
        s.steps as f64 * SIM_DT as f64,
        s.population,
        s.on_surface,
        s.carrying,
        s.delivered,
        s.food_remaining,
        if overlay { "on" } else { "off" },
    )
}

impl ApplicationHandler<UserEvent> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        // Initialise once; `proxy` is consumed on the first resume.
        let Some(proxy) = self.proxy.take() else { return };
        let window: Arc<Window> =
            Arc::new(event_loop.create_window(platform::window_attributes()).expect("create_window failed"));
        platform::window_created(&window);
        platform::show_message("initialising WebGPU…");
        log::info!("{}", platform::user_agent());
        let vsync = platform::vsync();
        platform::spawn(async move {
            let result = Gpu::new(window, vsync).await.map(Box::new);
            let _ = proxy.send_event(UserEvent::GpuReady(result));
        });
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: UserEvent) {
        let result = match event {
            UserEvent::GpuReady(Ok(mut gpu)) => {
                log::info!("GPU ready: {}", gpu.adapter_line);
                // The size may have changed while the device was being created.
                let size = gpu.window.inner_size();
                gpu.resize(size.width, size.height);
                gpu.window.request_redraw();
                self.gpu = Some(*gpu);
                self.start_simulation()
            }
            UserEvent::GpuReady(Err(e)) => Err(e),
            UserEvent::BackendReady(Ok(backend)) => {
                self.backend_ready(backend);
                Ok(())
            }
            UserEvent::BackendReady(Err(e)) => Err(e),
        };
        match result {
            Ok(()) => {}
            Err(e) => {
                platform::show_fatal(&e);
                if platform::EXIT_ON_FATAL {
                    event_loop.exit();
                }
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if let Some(gpu) = self.gpu.as_mut() {
                    gpu.resize(size.width, size.height);
                }
            }
            WindowEvent::RedrawRequested => self.redraw(),
            WindowEvent::KeyboardInput { event, .. } => self.key(event),
            WindowEvent::Focused(false) => self.input.held.clear(),
            WindowEvent::MouseInput { state, button, .. } => {
                if state == ElementState::Released {
                    self.input.drag = Drag::None;
                    return;
                }
                // F1 desktop: right = orbit; left (navigate tool) and middle = pan.
                // Shift+left = pan matters once tools own the left button (M5).
                self.input.drag = match button {
                    MouseButton::Right => Drag::Orbit,
                    MouseButton::Left | MouseButton::Middle => Drag::Pan,
                    _ => self.input.drag,
                };
            }
            WindowEvent::CursorMoved { position, .. } => {
                let (x, y) = (position.x, position.y);
                if let Some((px, py)) = self.input.cursor {
                    let (dx, dy) = ((x - px) as f32, (y - py) as f32);
                    match self.input.drag {
                        Drag::Pan => {
                            let (_, h) = self.viewport();
                            self.camera.pan(dx, dy, h);
                        }
                        Drag::Orbit => self.camera.orbit(dx, dy),
                        Drag::None => {}
                    }
                }
                self.input.cursor = Some((x, y));
            }
            WindowEvent::CursorLeft { .. } => {
                self.input.cursor = None;
                self.input.drag = Drag::None;
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let steps = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => (p.y / 50.0) as f32,
                };
                self.camera.zoom(steps);
            }
            WindowEvent::Touch(t) => self.touch(t),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clock(speed: u32) -> SimClock {
        SimClock { paused: false, speed, debt: 0.0, window_steps: 0, window_ms: 0.0, reached: None }
    }

    #[test]
    fn one_step_per_frame_at_60_hz_with_jitter() {
        let mut c = clock(1);
        for i in 0..600 {
            let jitter = if i % 2 == 0 { 3.0 } else { -3.0 };
            assert_eq!(c.steps(1000.0 / 60.0 + jitter), 1, "frame {i}");
        }
    }

    #[test]
    fn steps_follow_real_time_at_other_rates() {
        for (hz, speed) in [(120.0, 1), (30.0, 1), (60.0, 4), (144.0, 2)] {
            let mut c = clock(speed);
            let frames = (hz * 10.0) as usize;
            let total: u32 = (0..frames).map(|_| c.steps(1000.0 / hz)).sum();
            let expected = 600 * speed;
            assert!(total.abs_diff(expected) <= 1, "{hz} Hz {speed}x: {total} vs {expected}");
        }
    }

    #[test]
    fn stalls_are_dropped_and_pause_stops() {
        let mut c = clock(1);
        assert_eq!(c.steps(500.0), CATCH_UP);
        assert_eq!(c.steps(1000.0 / 60.0), 1);
        c.paused = true;
        assert_eq!(c.steps(1000.0 / 60.0), 0);
    }
}
