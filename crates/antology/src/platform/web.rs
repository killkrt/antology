//! Web (wasm32, WebGPU) side of the platform split. Page elements used
//! (`index.html`): `<canvas id="app">`, `#status` (status overlay),
//! `#nogpu` + `#nogpu-detail` (friendly "no WebGPU" message).

use std::future::Future;

use wasm_bindgen::JsCast;
use winit::event_loop::EventLoop;
use winit::platform::web::{EventLoopExtWebSys, WindowAttributesExtWebSys};
use winit::window::{Window, WindowAttributes};

use super::Status;

/// The page stays and shows the message.
pub const EXIT_ON_FATAL: bool = false;

pub fn init_logging() {
    console_error_panic_hook::set_once();
    console_log::init_with_level(log::Level::Info).expect("console_log");
}

/// `navigator.gpu` exists. When it does not, `index.html` has already shown
/// the "no WebGPU" message and the app must not start.
pub fn webgpu_available() -> bool {
    web_sys::window().and_then(|w| js_sys::Reflect::has(&w.navigator(), &"gpu".into()).ok()).unwrap_or(false)
}

/// `performance.now()` (coarsened to ~1 ms by browsers, `docs/spike/LESSONS.md` L9).
pub fn now_ms() -> f64 {
    web_sys::window().and_then(|w| w.performance()).map(|p| p.now()).unwrap_or(0.0)
}

pub fn spawn(fut: impl Future<Output = ()> + 'static) {
    wasm_bindgen_futures::spawn_local(fut);
}

fn document() -> web_sys::Document {
    web_sys::window().and_then(|w| w.document()).expect("no document")
}

fn element(id: &str) -> Option<web_sys::Element> {
    document().get_element_by_id(id)
}

pub fn window_attributes() -> WindowAttributes {
    let canvas = element("app")
        .expect("missing <canvas id=\"app\">")
        .dyn_into::<web_sys::HtmlCanvasElement>()
        .expect("#app is not a canvas");
    WindowAttributes::default().with_canvas(Some(canvas))
}

/// `?name=value` or bare `?name` in the page URL.
pub fn query_param(name: &str) -> Option<String> {
    let search = web_sys::window()?.location().search().ok()?;
    super::find_param(search.trim_start_matches('?').split('&'), name)
}

/// Called once after the window exists: give the canvas keyboard focus so
/// keys work without a first click.
pub fn window_created(window: &Window) {
    use winit::platform::web::WindowExtWebSys;
    if let Some(canvas) = window.canvas() {
        let _ = canvas.focus();
    }
}

/// Loading / progress message in the status overlay.
pub fn show_message(text: &str) {
    if let Some(el) = element("status") {
        el.set_text_content(Some(text));
    }
}

/// Fatal error: show the friendly "no WebGPU" block with the technical detail
/// (e.g. `navigator.gpu` exists but no adapter is available).
pub fn show_fatal(detail: &str) {
    log::error!("{detail}");
    if let Some(el) = element("status") {
        let _ = el.set_attribute("hidden", "");
    }
    if let Some(el) = element("nogpu-detail") {
        el.set_text_content(Some(detail));
    }
    if let Some(el) = element("nogpu") {
        let _ = el.remove_attribute("hidden");
    }
}

/// Status overlay: frame line, adapter, limits.
pub fn show_status(_window: &Window, status: &Status) {
    show_message(&format!("{}\n{}\n{}\n{}", status.frame, status.sim, status.adapter, status.limits));
}

/// Browser identity for result lines (adapter strings are not identifying,
/// `docs/spike/LESSONS.md` L10).
pub fn user_agent() -> String {
    web_sys::window().and_then(|w| w.navigator().user_agent().ok()).unwrap_or_default()
}

/// `?report=PORT`: send a result line to `http://localhost:PORT/` with
/// `navigator.sendBeacon` (unattended browser batches collect it with
/// `tools/result_listener.py`). Returns whether a report was sent (the app
/// then halts: a finished measurement tab must not keep simulating).
pub fn report(text: &str) -> bool {
    let Some(port) = query_param("report").and_then(|p| p.parse::<u16>().ok()) else { return false };
    if let Some(w) = web_sys::window() {
        let _ = w.navigator().send_beacon_with_opt_str(&format!("http://localhost:{port}/"), Some(text));
    }
    true
}

/// Browsers always present with vsync.
pub fn vsync() -> bool {
    true
}

pub fn run_app<A: winit::application::ApplicationHandler<E> + 'static, E: 'static>(event_loop: EventLoop<E>, app: A) {
    event_loop.spawn_app(app);
}
