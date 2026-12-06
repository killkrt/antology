//! Application: window, GPU start-up, simulation backend, frame loop, camera
//! and tool input, commands, UI updates.
//!
//! One colony on the default scenario, simulated by the GPU backend (M4,
//! default) or the CPU backend (`backend=cpu`), rendered as instanced ants,
//! mounds and the optional pheromone overlay. `measure=S` runs a fixed-length
//! measurement (`measure.rs`); with `report=PORT` the result line goes to a
//! local listener and the app halts (unattended browser batches, T11);
//! natively `quit` exits after it.
//!
//! Every non-pointer action is a `Command` (`command.rs`, T8): web UI
//! buttons (`platform::take_commands`), keys, and the `cmd=` parameter
//! (`;`-separated, `@S` = at simulated second S). Controls:
//! - mouse (F1 desktop): wheel = zoom, right-drag = orbit, middle-drag or
//!   Shift+left-drag = pan; left button = the active tool (navigate: pan;
//!   food tools: hold to add / remove food under the cursor, `tools.rs`);
//! - touch: one finger = the food tool when one is active, else orbit; two
//!   fingers pan / pinch / twist (M13 reworks touch);
//! - keys: WASD / arrows pan, Q / E rotate, R / F tilt, + / - zoom, C reset
//!   view, P pheromone overlay, Space pause, 1-4 speed 1x / 2x / 4x / 8x,
//!   V navigate tool, B add-food tool, X remove-food tool, [ / ] shorter /
//!   longer trail life (evaporation, F11 brought forward).
//!
//! The UI (web: HTML overlay of `index.html`; native: window title) shows
//! the tool bar, time controls with the speed reached, overlay toggle and
//! statistics (F2, F3, F7, F8); the old status lines are the developer
//! overlay (`?dev`).

use std::collections::HashSet;
use std::sync::Arc;

use antsim::{SIM_DT, Scenario};
use glam::Vec2;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, KeyEvent, MouseButton, MouseScrollDelta, Touch, TouchPhase, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoopProxy};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};

use crate::backend::{CpuBackend, GpuBackend, SimBackend};
use crate::camera::OrbitCamera;
use crate::command::{Command, SPEEDS, Scheduled, Tool, TrailLife};
use crate::frame_stats::{DROPPED_MS, FrameStats};
use crate::gpu::Gpu;
use crate::measure::Measurement;
use crate::platform;
use crate::render::{BRUSH_ADD, BRUSH_REMOVE, Globals};
use crate::timing::GpuTimes;
use crate::tools::{self, Brush};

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
/// How long a notice (`platform::show_toast`) stays.
const TOAST_MS: f64 = 2000.0;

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
    shift: bool,
    /// The active food tool is applied this frame (left button / one finger held).
    painting: bool,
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
    tool: Tool,
    brush: Brush,
    /// `cmd=` commands not yet run (sorted by time).
    schedule: Vec<Scheduled>,
    toast_until: f64,
    ui_started: bool,
}

impl App {
    pub fn new(proxy: EventLoopProxy<UserEvent>) -> Self {
        let measurement = platform::query_param("measure")
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|&s| s > 0.0)
            .map(|s| Measurement::new(s, platform::now_ms()));
        let schedule = match platform::query_param("cmd").map(|t| crate::command::parse_list(&t)) {
            Some(Ok(list)) => list,
            Some(Err(e)) => {
                log::error!("cmd: {e}");
                Vec::new()
            }
            None => Vec::new(),
        };
        Self {
            events: Some(proxy.clone()),
            proxy: Some(proxy),
            gpu: None,
            backend: None,
            camera: OrbitCamera::framing(antsim::scenario::DEFAULT_HALF * FRAME_FRACTION, 1.6),
            input: Input {
                drag: Drag::None,
                cursor: None,
                touches: Vec::new(),
                held: HashSet::new(),
                shift: false,
                painting: false,
            },
            clock: SimClock { paused: false, speed: 1, debt: 0.0, window_steps: 0, window_ms: 0.0, reached: None },
            overlay: false,
            stats: FrameStats::new(STATS_WINDOW_MS),
            start_ms: platform::now_ms(),
            last_frame_ms: None,
            last_status_ms: f64::NEG_INFINITY,
            measurement,
            halted: false,
            tool: Tool::Navigate,
            brush: Brush::default(),
            schedule,
            toast_until: f64::NEG_INFINITY,
            ui_started: false,
        }
    }

    fn toast(&mut self, text: &str) {
        platform::show_toast(Some(text));
        self.toast_until = platform::now_ms() + TOAST_MS;
    }

    /// Run one command (UI, keyboard, `cmd=`).
    fn apply(&mut self, cmd: Command) {
        match cmd {
            Command::Tool(t) => {
                self.tool = t;
                self.input.painting = false;
            }
            Command::Pause(v) => self.clock.paused = v.unwrap_or(!self.clock.paused),
            Command::Speed(s) => {
                self.clock.speed = s;
                self.clock.paused = false;
            }
            Command::Overlay(v) => self.overlay = v.unwrap_or(!self.overlay),
            Command::ResetView => self.reset_view(),
            Command::TrailLife(change) => {
                if let Some(backend) = self.backend.as_mut() {
                    let mut params = backend.scenario().params;
                    params.evaporation = 1.0 / change.apply(1.0 / params.evaporation);
                    backend.set_params(params);
                }
            }
            Command::Food { add, x, y, seconds } => {
                let rate = if add { tools::ADD_RATE } else { tools::REMOVE_RATE };
                self.food_brush(add, x, y, (rate * seconds).round() as u32);
            }
        }
    }

    /// Apply the food brush at simulation point (x, y) with `amount` units.
    fn food_brush(&mut self, add: bool, x: f32, y: f32, amount: u32) {
        let Some(backend) = self.backend.as_mut() else { return };
        if let Some(problem) = tools::apply(backend.as_mut(), add, x, y, amount) {
            self.toast(problem);
        }
    }

    /// Ground point (simulation x, y) under the cursor.
    fn cursor_ground(&self) -> Option<Vec2> {
        let gpu = self.gpu.as_ref()?;
        let (x, y) = self.input.cursor?;
        let (w, h) = gpu.size();
        let ndc = Vec2::new((2.0 * x / w.max(1) as f64 - 1.0) as f32, (1.0 - 2.0 * y / h.max(1) as f64) as f32);
        self.camera.ground_point(gpu.aspect(), self.half_world(), ndc)
    }

    /// UI commands, due `cmd=` commands and the held food tool, before the
    /// frame's steps. Returns the brush ring to draw.
    fn frame_input(&mut self, interval_ms: f64) -> [f32; 4] {
        for cmd in platform::take_commands() {
            self.apply(cmd);
        }
        if let Some(backend) = self.backend.as_ref() {
            let t = backend.stats().steps as f32 * SIM_DT;
            let due = self.schedule.iter().take_while(|s| s.at.is_none_or(|at| at <= t)).count();
            for s in self.schedule.drain(..due).collect::<Vec<_>>() {
                log::info!("cmd at t = {t:.2} s: {:?}", s.cmd);
                self.apply(s.cmd);
            }
        }
        let add = match self.tool {
            Tool::Navigate => return [0.0; 4],
            Tool::FoodAdd => true,
            Tool::FoodRemove => false,
        };
        let Some(p) = self.cursor_ground() else { return [0.0; 4] };
        if self.input.painting {
            let rate = if add { tools::ADD_RATE } else { tools::REMOVE_RATE };
            let amount = self.brush.amount(rate, (interval_ms / 1000.0).min(0.1) as f32);
            self.food_brush(add, p.x, p.y, amount);
        }
        if add { [p.x, p.y, tools::ADD_RING, BRUSH_ADD] } else { [p.x, p.y, tools::ERASE_RADIUS, BRUSH_REMOVE] }
    }

    /// Controls every frame (the web side writes the DOM only on change),
    /// statistics on `refresh`.
    fn update_ui(&mut self, now: f64, refresh: bool) {
        if now > self.toast_until {
            platform::show_toast(None);
        }
        let controls = platform::Controls {
            tool: self.tool,
            paused: self.clock.paused,
            speed: self.clock.speed,
            reached: self.clock.reached.map(|r| (r * 10.0).round() as f32 / 10.0),
            overlay: self.overlay,
            trail_life: self.backend.as_ref().map_or(0.0, |b| 1.0 / b.scenario().params.evaporation),
        };
        platform::show_controls(&controls);
        if let (true, Some(backend)) = (refresh, self.backend.as_ref()) {
            let s = backend.stats();
            let secs = (s.steps as f64 * SIM_DT as f64) as u64;
            let stats: platform::Stats = [
                ("ants", platform::fmt_count(s.population as u64)),
                ("collected", platform::fmt_count(s.delivered)),
                ("food", platform::fmt_count(s.food_remaining)),
                ("fps", self.stats.fps().map_or("–".into(), |f| format!("{f:.0}"))),
                ("time", format!("{}:{:02}", secs / 60, secs % 60)),
            ];
            platform::show_stats(&stats);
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
        if !std::mem::replace(&mut self.ui_started, true) {
            platform::ui_ready();
        }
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
        let brush = self.frame_input(interval);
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
        let mut globals = Globals::new(
            self.camera.view_proj(gpu.aspect(), half),
            ((now - self.start_ms) / 1000.0) as f32,
            &world,
            GRID_SPACING,
            if self.overlay { OVERLAY_GAIN } else { 0.0 },
        );
        globals.brush = brush;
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
            let mut sim = sim_line(backend.as_ref(), &self.clock, self.overlay, self.tool, gpu.gpu_times);
            if let Some(m) = &self.measurement {
                sim += &format!(" · measuring {:.0} %", m.progress() * 100.0);
            }
            platform::show_status(
                &gpu.window,
                &platform::Status { frame: &frame, sim: &sim, adapter: &gpu.adapter_line, limits: &gpu.limits_line },
            );
        }
        self.update_ui(now, refresh || done);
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
        let cmd = match code {
            KeyCode::KeyP => Command::Overlay(None),
            KeyCode::Space => Command::Pause(None),
            KeyCode::Digit1 => Command::Speed(SPEEDS[0]),
            KeyCode::Digit2 => Command::Speed(SPEEDS[1]),
            KeyCode::Digit3 => Command::Speed(SPEEDS[2]),
            KeyCode::Digit4 => Command::Speed(SPEEDS[3]),
            KeyCode::KeyC => Command::ResetView,
            KeyCode::KeyV => Command::Tool(Tool::Navigate),
            KeyCode::KeyB => Command::Tool(Tool::FoodAdd),
            KeyCode::KeyX => Command::Tool(Tool::FoodRemove),
            KeyCode::BracketLeft => Command::TrailLife(TrailLife::Shorter),
            KeyCode::BracketRight => Command::TrailLife(TrailLife::Longer),
            _ => return,
        };
        self.apply(cmd);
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
        let tool_active = self.tool != Tool::Navigate;
        let touches = &mut self.input.touches;
        match t.phase {
            TouchPhase::Started => {
                if touches.len() < 2 {
                    touches.push((t.id, p));
                }
                // One finger = the active food tool; a second finger turns it into a gesture.
                self.input.painting = tool_active && touches.len() == 1;
                if self.input.painting {
                    self.input.cursor = Some(p);
                    self.brush.reset();
                }
            }
            TouchPhase::Ended | TouchPhase::Cancelled => {
                touches.retain(|&(id, _)| id != t.id);
                if self.input.painting {
                    self.input.painting = false;
                    self.input.cursor = None;
                }
            }
            TouchPhase::Moved => {
                let Some(i) = touches.iter().position(|&(id, _)| id == t.id) else { return };
                if self.input.painting {
                    self.input.cursor = Some(p);
                    return;
                }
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
fn sim_line(backend: &dyn SimBackend, clock: &SimClock, overlay: bool, tool: Tool, gpu: Option<GpuTimes>) -> String {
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
        "{} · t {:.0} s · ants {} ({} on surface, {} carrying) · delivered {} · food left {} ({} piles){step} · {speed} · overlay {} · trail life {:.0} s · tool {}",
        backend.name(),
        s.steps as f64 * SIM_DT as f64,
        s.population,
        s.on_surface,
        s.carrying,
        s.delivered,
        s.food_remaining,
        backend.scenario().food.iter().filter(|f| f.amount > 0).count(),
        if overlay { "on" } else { "off" },
        1.0 / backend.scenario().params.evaporation,
        tool.name(),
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
            WindowEvent::Focused(false) => {
                self.input.held.clear();
                self.input.painting = false;
            }
            WindowEvent::ModifiersChanged(m) => self.input.shift = m.state().shift_key(),
            WindowEvent::MouseInput { state, button, .. } => {
                if state == ElementState::Released {
                    self.input.drag = Drag::None;
                    if button == MouseButton::Left {
                        self.input.painting = false;
                    }
                    return;
                }
                // F1 desktop: right = orbit; middle and Shift+left = pan; left =
                // the active tool (navigate: pan; food tools: hold to paint).
                self.input.drag = match button {
                    MouseButton::Right => Drag::Orbit,
                    MouseButton::Middle => Drag::Pan,
                    MouseButton::Left if self.input.shift || self.tool == Tool::Navigate => Drag::Pan,
                    MouseButton::Left => {
                        self.input.painting = true;
                        self.brush.reset();
                        Drag::None
                    }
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
                self.input.painting = false;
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
