//! Antology: browser ant-colony observation sandbox (Rust → WebAssembly,
//! WebGPU). Product: `docs/PRODUCT.md`; milestones: `docs/MILESTONES.md`.
//!
//! Parameters (web `?name=value`, native `--name=value`):
//! - `ontop`    native only: keep the window above other windows (scripted runs)
//! - `vsync=0`  native only: present without vsync (browsers always vsync)
//! - `ants=N`   population of the default scenario (default 10000 on the GPU
//!   backend, 3000 on the CPU backend)
//! - `backend=gpu|cpu` simulation backend (default `gpu`)
//! - `measure=S` fixed-length measurement after a 3 s warm-up; prints / logs
//!   one `MEASURE` line (`measure.rs`)
//! - `report=PORT` web only: send the `MEASURE` line to a local listener and
//!   halt (`tools/result_listener.py`, `tools/browser_batch.sh`)
//! - `quit`     native only: exit after the measurement
//! - `shot=FILE` native only: headless offscreen picture, no window (`shot.rs`)
//! - `gpubench` native only: headless CPU-vs-GPU diff and GPU timing (`gpubench.rs`)
//! - `cmd=LIST` commands to run (`command.rs`): `;`-separated, each
//!   optionally `@S cmd` = at simulated second S, e.g.
//!   `cmd=speed 4;@30 food add 50 -40 2;@90 food remove 50 -40 3`
//! - `dev`      web only: show the developer overlay (frame / sim / adapter / limits)

mod app;
mod backend;
mod camera;
mod command;
mod frame_stats;
mod gpu;
#[cfg(not(target_arch = "wasm32"))]
mod gpubench;
mod measure;
mod mesh;
mod platform;
mod readback;
mod render;
mod shader;
#[cfg(not(target_arch = "wasm32"))]
mod shot;
mod timing;
mod tools;

use winit::event_loop::EventLoop;

fn main() {
    platform::init_logging();
    #[cfg(not(target_arch = "wasm32"))]
    if platform::query_param("gpubench").is_some() {
        if let Err(e) = gpubench::run() {
            log::error!("{e}");
            std::process::exit(1);
        }
        return;
    }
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
