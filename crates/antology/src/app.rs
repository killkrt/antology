//! Application: window, GPU start-up, frame loop, camera input, status line.
//!
//! M1 scope: a cleared frame with the ground plane, an orbit camera (mouse and
//! touch, ported from the spike) and the status line (fps, adapter, limits).
//! M5 introduces the platform-neutral command type and the real UI (`PRODUCT.md` T8).

use std::sync::Arc;

use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, Touch, TouchPhase, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoopProxy};
use winit::keyboard::ModifiersState;
use winit::window::{Window, WindowId};

use crate::camera::OrbitCamera;
use crate::frame_stats::{DROPPED_MS, FrameStats};
use crate::gpu::{Globals, Gpu};
use crate::platform;

/// Half size of the world square in world units (ant lengths). Placeholder
/// until scenarios choose the world size (`PRODUCT.md`, M2 / M11).
const HALF_WORLD: f32 = 100.0;
const GRID_SPACING: f32 = 10.0;
const STATUS_REFRESH_MS: f64 = 500.0;
const STATS_WINDOW_MS: f64 = 2000.0;
/// A gap longer than this between frames is a pause (hidden tab, occluded
/// window), not a slow frame: it is not counted in the statistics.
const PAUSE_GAP_MS: f64 = 1000.0;

pub enum UserEvent {
    GpuReady(Result<Gpu, String>),
}

#[derive(Default)]
struct Input {
    orbiting: bool,
    panning: bool,
    cursor: Option<(f64, f64)>,
    modifiers: ModifiersState,
    /// Active touch points (id, physical position); at most two are tracked.
    touches: Vec<(u64, (f64, f64))>,
}

pub struct App {
    proxy: Option<EventLoopProxy<UserEvent>>,
    gpu: Option<Gpu>,
    camera: OrbitCamera,
    input: Input,
    stats: FrameStats,
    start_ms: f64,
    last_frame_ms: Option<f64>,
    last_status_ms: f64,
}

impl App {
    pub fn new(proxy: EventLoopProxy<UserEvent>) -> Self {
        Self {
            proxy: Some(proxy),
            gpu: None,
            camera: OrbitCamera::framing(HALF_WORLD, 1.6),
            input: Input::default(),
            stats: FrameStats::new(STATS_WINDOW_MS),
            start_ms: platform::now_ms(),
            last_frame_ms: None,
            last_status_ms: f64::NEG_INFINITY,
        }
    }

    fn redraw(&mut self) {
        let Some(gpu) = self.gpu.as_mut() else { return };
        let now = platform::now_ms();
        if self.last_frame_ms.is_some_and(|last| now - last > PAUSE_GAP_MS) {
            self.stats.break_sequence();
        }
        self.last_frame_ms = Some(now);

        let light = glam::Vec3::new(0.4, 1.0, 0.3).normalize();
        let globals = Globals {
            view_proj: self.camera.view_proj(gpu.aspect(), HALF_WORLD).to_cols_array_2d(),
            light_dir: [light.x, light.y, light.z, 0.0],
            world: [((now - self.start_ms) / 1000.0) as f32, HALF_WORLD, GRID_SPACING, 0.0],
        };
        if gpu.render(&globals) {
            self.stats.frame(now);
        }

        if now - self.last_status_ms >= STATUS_REFRESH_MS {
            self.last_status_ms = now;
            let (w, h) = gpu.size();
            let frame = match (self.stats.fps(), self.stats.mean_ms()) {
                (Some(fps), Some(mean)) => format!(
                    "{fps:.1} fps · {mean:.1} ms · {:.1} % > {DROPPED_MS} ms · {w}×{h} px",
                    self.stats.dropped_fraction() * 100.0
                ),
                _ => format!("– fps · {w}×{h} px"),
            };
            platform::show_status(
                &gpu.window,
                &platform::Status { frame: &frame, adapter: &gpu.adapter_line, limits: &gpu.limits_line },
            );
        }
        gpu.window.request_redraw();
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

impl ApplicationHandler<UserEvent> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        // Initialise once; `proxy` is consumed on the first resume.
        let Some(proxy) = self.proxy.take() else { return };
        let window: Arc<Window> =
            Arc::new(event_loop.create_window(platform::window_attributes()).expect("create_window failed"));
        platform::show_message("initialising WebGPU…");
        log::info!("{}", platform::user_agent());
        let vsync = platform::vsync();
        platform::spawn(async move {
            let result = Gpu::new(window, vsync).await;
            let _ = proxy.send_event(UserEvent::GpuReady(result));
        });
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: UserEvent) {
        match event {
            UserEvent::GpuReady(Ok(mut gpu)) => {
                log::info!("GPU ready: {}", gpu.adapter_line);
                // The size may have changed while the device was being created.
                let size = gpu.window.inner_size();
                gpu.resize(size.width, size.height);
                self.camera.frame(HALF_WORLD, gpu.aspect());
                gpu.window.request_redraw();
                self.gpu = Some(gpu);
            }
            UserEvent::GpuReady(Err(e)) => {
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
            WindowEvent::ModifiersChanged(m) => self.input.modifiers = m.state(),
            WindowEvent::MouseInput { state, button, .. } => {
                let down = state == ElementState::Pressed;
                match button {
                    MouseButton::Left if down && self.input.modifiers.shift_key() => self.input.panning = true,
                    MouseButton::Left => {
                        self.input.orbiting = down;
                        if !down {
                            self.input.panning = false;
                        }
                    }
                    MouseButton::Right | MouseButton::Middle => self.input.panning = down,
                    _ => {}
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let (x, y) = (position.x, position.y);
                if let Some((px, py)) = self.input.cursor {
                    let (dx, dy) = ((x - px) as f32, (y - py) as f32);
                    if self.input.panning {
                        let (_, h) = self.viewport();
                        self.camera.pan(dx, dy, h);
                    } else if self.input.orbiting {
                        self.camera.orbit(dx, dy);
                    }
                }
                self.input.cursor = Some((x, y));
            }
            WindowEvent::CursorLeft { .. } => {
                self.input.cursor = None;
                self.input.orbiting = false;
                self.input.panning = false;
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
