//! Web (wasm32, WebGPU) side of the platform split. Page elements used
//! (`index.html`): `<canvas id="app">`, `#status` (loading message, then the
//! developer overlay with `?dev`), `#nogpu` + `#nogpu-detail` (friendly "no
//! WebGPU" message), and the UI overlay `#ui`:
//! - `[data-cmd]` buttons: their text is a `Command` (`command.rs`); a click
//!   queues it for `take_commands` and gives the canvas the keyboard focus
//!   back;
//! - `[data-state]` buttons: `aria-pressed` follows `Controls::active_states`;
//! - `[data-show]` blocks: visible while their value is an active state
//!   (the trail legend);
//! - `[data-stat]` cells: statistics text; `#reached`: speed reached;
//!   `#trail-life`: trail lifetime; `#toast`.

use std::cell::RefCell;
use std::future::Future;

use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use winit::event_loop::EventLoop;
use winit::platform::web::{EventLoopExtWebSys, WindowAttributesExtWebSys};
use winit::window::{Window, WindowAttributes};

use super::{Controls, Stats, Status};
use crate::command::Command;

thread_local! {
    static QUEUE: RefCell<Vec<Command>> = const { RefCell::new(Vec::new()) };
    static SHOWN: RefCell<Shown> = RefCell::new(Shown::default());
}

/// What the DOM shows now (DOM writes only on change).
#[derive(Default)]
struct Shown {
    controls: Option<Controls>,
    stats: Vec<String>,
    toast: Option<String>,
}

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

/// `?name=value` or bare `?name` in the page URL (value URL-decoded, `+` = space).
pub fn query_param(name: &str) -> Option<String> {
    let search = web_sys::window()?.location().search().ok()?;
    let raw = super::find_param(search.trim_start_matches('?').split('&'), name)?;
    let plus = raw.replace('+', " ");
    Some(js_sys::decode_uri_component(&plus).map(String::from).unwrap_or(plus))
}

fn focus_canvas() {
    if let Some(c) = element("app").and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok()) {
        let _ = c.focus();
    }
}

fn all(selector: &str) -> Vec<web_sys::Element> {
    let Ok(list) = document().query_selector_all(selector) else { return Vec::new() };
    (0..list.length()).filter_map(|i| list.item(i)?.dyn_into::<web_sys::Element>().ok()).collect()
}

/// Wire the UI buttons and show the overlay (called once the simulation
/// runs). The loading / status block stays only with `?dev`.
pub fn ui_ready() {
    for el in all("[data-cmd]") {
        let text = el.get_attribute("data-cmd").unwrap_or_default();
        let cmd = match Command::parse(&text) {
            Ok(c) => c,
            Err(e) => {
                log::error!("index.html: bad data-cmd: {e}");
                continue;
            }
        };
        let click = Closure::<dyn FnMut()>::new(move || {
            QUEUE.with(|q| q.borrow_mut().push(cmd));
            focus_canvas();
        });
        let _ = el.add_event_listener_with_callback("click", click.as_ref().unchecked_ref());
        click.forget();
    }
    if let Some(ui) = element("ui") {
        let _ = ui.remove_attribute("hidden");
    }
    if query_param("dev").is_none()
        && let Some(st) = element("status")
    {
        let _ = st.set_attribute("hidden", "");
    }
}

/// Commands queued by the UI since the last call.
pub fn take_commands() -> Vec<Command> {
    QUEUE.with(|q| std::mem::take(&mut *q.borrow_mut()))
}

pub fn show_controls(controls: &Controls) {
    let changed = SHOWN.with(|s| {
        let mut s = s.borrow_mut();
        let changed = s.controls.as_ref() != Some(controls);
        s.controls = Some(*controls);
        changed
    });
    if !changed {
        return;
    }
    let active = controls.active_states();
    for el in all("[data-state]") {
        let on = el.get_attribute("data-state").is_some_and(|v| active.contains(&v));
        let _ = el.set_attribute("aria-pressed", if on { "true" } else { "false" });
    }
    for el in all("[data-show]") {
        let _ = if el.get_attribute("data-show").is_some_and(|v| active.contains(&v)) {
            el.remove_attribute("hidden")
        } else {
            el.set_attribute("hidden", "")
        };
    }
    if let Some(el) = element("reached") {
        el.set_text_content(Some(&controls.reached_text()));
    }
    if let Some(el) = element("trail-life") {
        el.set_text_content(Some(&controls.trail_life_text()));
    }
}

pub fn show_stats(stats: &Stats) {
    SHOWN.with(|s| {
        let mut s = s.borrow_mut();
        s.stats.resize(stats.len(), String::new());
        for (i, (key, text)) in stats.iter().enumerate() {
            if s.stats[i] != *text {
                for el in all(&format!("[data-stat=\"{key}\"]")) {
                    el.set_text_content(Some(text));
                }
                s.stats[i] = text.clone();
            }
        }
    });
}

/// Short notice for the user (e.g. "Food pile limit reached"); `None` hides it.
pub fn show_toast(text: Option<&str>) {
    let changed = SHOWN.with(|s| {
        let mut s = s.borrow_mut();
        let changed = s.toast.as_deref() != text;
        s.toast = text.map(str::to_string);
        changed
    });
    if !changed {
        return;
    }
    if let Some(el) = element("toast") {
        match text {
            Some(t) => {
                el.set_text_content(Some(t));
                let _ = el.remove_attribute("hidden");
            }
            None => {
                let _ = el.set_attribute("hidden", "");
            }
        }
    }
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

/// Developer overlay (`?dev`): frame line, simulation line, adapter, limits.
pub fn show_status(_window: &Window, status: &Status) {
    if query_param("dev").is_some() {
        show_message(&format!("{}\n{}\n{}\n{}", status.frame, status.sim, status.adapter, status.limits));
    }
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
