//! Antology: browser ant-colony observation sandbox (Rust → WebAssembly,
//! WebGPU). Product: `docs/PRODUCT.md`; milestones: `docs/MILESTONES.md`.
//!
//! Parameters (web `?name=value`, native `--name=value`):
//! - `ontop`    native only: keep the window above other windows (scripted runs)
//! - `vsync=0`  native only: present without vsync (browsers always vsync)
//! - `ants=N`   population of the default scenario (default 3000)
//! - `backend=cpu` simulation backend (only `cpu` until M4)
//! - `shot=FILE` native only: headless offscreen picture, no window (`shot.rs`)

mod app;
mod backend;
mod camera;
mod frame_stats;
mod gpu;
mod mesh;
mod platform;
mod render;
mod shader;
#[cfg(not(target_arch = "wasm32"))]
mod shot;

use winit::event_loop::EventLoop;

fn main() {
    platform::init_logging();
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(path) = platform::query_param("shot") {
        if let Err(e) = shot::run(&path) {
            log::error!("{e}");
            std::process::exit(1);
        }
        return;
    }
    // No WebGPU: `index.html` already shows the friendly message; do not start.
    if !platform::webgpu_available() {
        log::error!("navigator.gpu is missing: WebGPU unavailable, app not started");
        return;
    }
    let event_loop = EventLoop::<app::UserEvent>::with_user_event().build().expect("event loop");
    let app = app::App::new(event_loop.create_proxy());
    platform::run_app(event_loop, app);
}
