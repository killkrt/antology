//! Native (macOS / Metal) side of the platform split. The native build is a
//! developer tool: fast iteration and headless benchmarks (`PRODUCT.md` T8).

use std::future::Future;
use std::sync::OnceLock;
use std::time::Instant;

use winit::event_loop::EventLoop;
use winit::window::{Window, WindowAttributes, WindowLevel};

use super::{Controls, Stats, Status};
use crate::command::Command;

/// The native app has no page to keep a message on: exit after a fatal error.
pub const EXIT_ON_FATAL: bool = true;

pub fn init_logging() {
    env_logger::Builder::from_env(
        env_logger::Env::default().default_filter_or("info,wgpu_core=warn,wgpu_hal=warn,naga=warn"),
    )
    .init();
}

/// Native always has a GPU backend (Metal); failures surface at device creation.
pub fn webgpu_available() -> bool {
    true
}

/// Milliseconds since the first call (monotonic).
pub fn now_ms() -> f64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f64() * 1000.0
}

/// Native: block on the future (device creation is quick and happens once).
pub fn spawn(fut: impl Future<Output = ()> + 'static) {
    pollster::block_on(fut);
}

/// `--ontop` keeps the window above other windows: a window launched from a
/// script can open behind other windows and is then paced differently
/// (`docs/spike/LESSONS.md` L12), which invalidates measurements.
pub fn window_attributes() -> WindowAttributes {
    let attrs =
        WindowAttributes::default().with_title("Antology").with_inner_size(winit::dpi::LogicalSize::new(1280.0, 800.0));
    if query_param("ontop").is_some() { attrs.with_window_level(WindowLevel::AlwaysOnTop) } else { attrs }
}

/// `--name=value` or bare `--name` on the command line.
pub fn query_param(name: &str) -> Option<String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    super::find_param(args.iter().filter_map(|a| a.strip_prefix("--")), name)
}

/// Called once after the window exists (web: give the canvas keyboard focus).
pub fn window_created(_window: &Window) {}

/// Loading / progress message (before the status line exists).
pub fn show_message(text: &str) {
    log::info!("{text}");
}

/// Fatal error (no usable GPU, shader failure, ...).
pub fn show_fatal(detail: &str) {
    log::error!("{detail}");
}

/// Frame rate in the window title; adapter and limits go to the log once.
pub fn show_status(window: &Window, status: &Status) {
    static LOGGED: OnceLock<()> = OnceLock::new();
    LOGGED.get_or_init(|| log::info!("{}\n{}", status.adapter, status.limits));
    window.set_title(&format!("Antology — {} — {}", status.frame, status.sim));
}

/// Natively there is no HTML UI: commands come from the keyboard and the
/// `--cmd=` parameter (handled in `app.rs`).
pub fn ui_ready() {}

pub fn take_commands() -> Vec<Command> {
    Vec::new()
}

/// Natively the controls and statistics are part of the window title
/// (`show_status`).
pub fn show_controls(_controls: &Controls) {}

pub fn show_stats(_stats: &Stats) {}

/// Short notice for the user (e.g. "Food pile limit reached").
pub fn show_toast(text: Option<&str>) {
    static LAST: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
    let mut last = LAST.lock().expect("toast lock");
    if text.map(str::to_string) != *last {
        if let Some(t) = text {
            log::info!("{t}");
        }
        *last = text.map(str::to_string);
    }
}

/// Browser / OS identity for result lines.
pub fn user_agent() -> String {
    format!("native {} {}", std::env::consts::OS, std::env::consts::ARCH)
}

/// Result line of a measurement: printed to stdout. With `--quit` the
/// process exits afterwards (scripted runs). Returns whether to halt.
pub fn report(text: &str) -> bool {
    println!("{text}");
    if query_param("quit").is_some() {
        std::process::exit(0);
    }
    false
}

/// Browsers always vsync; natively `--vsync=0` presents uncapped (headroom checks).
pub fn vsync() -> bool {
    query_param("vsync").is_none_or(|v| v != "0")
}

pub fn run_app<A: winit::application::ApplicationHandler<E>, E: 'static>(event_loop: EventLoop<E>, mut app: A) {
    event_loop.run_app(&mut app).expect("event loop failed");
}
