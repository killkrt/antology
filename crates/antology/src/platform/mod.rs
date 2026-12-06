//! Every native / web difference lives in this module (`CLAUDE.md`
//! conventions): clock, async spawn, logging, window / canvas creation,
//! parameters, status and error output, event-loop start. The rest of the app
//! calls only the functions re-exported here; `native.rs` and `web.rs` expose
//! the same set of items with the same signatures.
//!
//! Parameters: web `?name=value` (bare `?name` = "1"), native `--name=value`
//! (bare `--name` = "1").

#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(not(target_arch = "wasm32"))]
pub use native::*;

#[cfg(target_arch = "wasm32")]
mod web;
#[cfg(target_arch = "wasm32")]
pub use web::*;

/// Lines shown by the status display (web: `#status` overlay, native: window
/// title + log). M5 replaces it with the real UI.
pub struct Status<'a> {
    /// Frame rate line, e.g. "60.0 fps · 16.7 ms · 0.0 % > 25 ms · 2560×1600 px".
    pub frame: &'a str,
    /// Simulation line (backend, ants, food, step time, speed, overlay).
    pub sim: &'a str,
    /// Adapter summary (name, backend, device type, relevant features).
    pub adapter: &'a str,
    /// Selected device limits.
    pub limits: &'a str,
}

/// Parse a `name=value` / bare `name` parameter list (shared by both targets).
fn find_param<'a>(items: impl Iterator<Item = &'a str>, name: &str) -> Option<String> {
    items.into_iter().find_map(|kv| match kv.split_once('=') {
        Some((k, v)) if k == name => Some(v.to_string()),
        None if kv == name => Some("1".to_string()),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::find_param;

    #[test]
    fn params() {
        let items = ["ants=10000", "ontop", "vsync=0"];
        assert_eq!(find_param(items.iter().copied(), "ants").as_deref(), Some("10000"));
        assert_eq!(find_param(items.iter().copied(), "ontop").as_deref(), Some("1"));
        assert_eq!(find_param(items.iter().copied(), "vsync").as_deref(), Some("0"));
        assert_eq!(find_param(items.iter().copied(), "missing"), None);
        assert_eq!(find_param(items.iter().copied(), "ant"), None);
    }
}
