//! Every native / web difference lives in this module (`CLAUDE.md`
//! conventions): clock, async spawn, logging, window / canvas creation,
//! parameters, UI output (web: the HTML / CSS overlay of `index.html`;
//! native: window title and log), commands from the UI, status and error
//! output, event-loop start. The rest of the app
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

use crate::command::Tool;

/// Developer overlay lines (web: `#status`, shown with `?dev`; native:
/// window title + log).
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

/// State of the UI controls (tool, time, overlay). Web: pressed buttons
/// (`data-state` in `index.html`); native: part of the window title.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    pub tool: Tool,
    pub paused: bool,
    pub speed: u32,
    /// Speed actually reached (F2), rounded to 0.1; shown when below `speed`.
    pub reached: Option<f32>,
    pub overlay: bool,
    /// Trail lifetime in seconds (`1 / evaporation`).
    pub trail_life: f32,
}

// Used by the web UI (and the tests); the native UI is the window title.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
impl Controls {
    /// The `data-state` values that are "on" (web buttons).
    pub fn active_states(&self) -> [String; 3] {
        [
            format!("tool {}", self.tool.name()),
            if self.paused { "paused".into() } else { format!("speed {}", self.speed) },
            if self.overlay { "overlay".into() } else { String::new() },
        ]
    }

    /// "20 s" (trail lifetime label).
    pub fn trail_life_text(&self) -> String {
        format!("{:.0} s", self.trail_life)
    }

    /// "reached 5.2×" when the requested speed is not reached, else empty.
    pub fn reached_text(&self) -> String {
        match self.reached {
            Some(r) if !self.paused && r < self.speed as f32 - 0.15 => format!("reached {r:.1}×"),
            _ => String::new(),
        }
    }
}

/// Statistics panel (F8): (key, text) pairs; web: `data-stat="key"`.
pub type Stats = [(&'static str, String); 5];

/// Integer with thousands separators: 12345 -> "12,345".
pub fn fmt_count(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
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
    use super::*;

    #[test]
    fn counts_and_controls() {
        assert_eq!(fmt_count(0), "0");
        assert_eq!(fmt_count(999), "999");
        assert_eq!(fmt_count(1000), "1,000");
        assert_eq!(fmt_count(1234567), "1,234,567");
        let mut c = Controls {
            tool: Tool::FoodAdd,
            paused: false,
            speed: 8,
            reached: Some(5.23),
            overlay: true,
            trail_life: 20.0,
        };
        assert_eq!(c.trail_life_text(), "20 s");
        assert_eq!(c.active_states(), ["tool food-add".to_string(), "speed 8".into(), "overlay".into()]);
        assert_eq!(c.reached_text(), "reached 5.2×");
        c.reached = Some(7.95);
        assert_eq!(c.reached_text(), "");
        c.paused = true;
        assert_eq!(c.active_states()[1], "paused");
    }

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
