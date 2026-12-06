//! The platform-neutral command type (`PRODUCT.md` T8). Every user action
//! that is not a pointer gesture goes through `Command`: the web UI buttons
//! (`data-cmd` attributes in `index.html`, parsed with `Command::parse`), the
//! keyboard (`app.rs`), and the `cmd=` parameter (native CLI and web URL).
//!
//! Text form (one command; `cmd=` takes several separated by `;`, each
//! optionally prefixed with `@S` = run at simulated second S):
//! - `tool navigate|food-add|food-remove`
//! - `pause` (toggle), `pause on|off`
//! - `speed 1|2|4|8` (also resumes)
//! - `overlay` (toggle), `overlay on|off`
//! - `view reset`
//! - `trail-life shorter|longer|S`: trail lifetime (time constant of the
//!   evaporation, `1 / Params::evaporation`), one step of `TRAIL_LIFE` or S
//!   seconds (F11 "trail evaporation", brought forward from M7 on the owner's
//!   request)
//! - `food add|remove X Y [SECONDS]`: apply the food brush at world point
//!   (X, Y) for SECONDS (default 1) of brush time at once

/// Time speeds (F2).
pub const SPEEDS: [u32; 4] = [1, 2, 4, 8];
/// Trail lifetimes (s) offered by the shorter / longer buttons; the default
/// evaporation 0.05 / s is 20 s.
pub const TRAIL_LIFE: [f32; 6] = [5.0, 10.0, 20.0, 40.0, 80.0, 160.0];
/// Accepted range of `trail-life S`.
pub const TRAIL_LIFE_RANGE: (f32, f32) = (1.0, 600.0);

/// Change of the trail lifetime.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TrailLife {
    Shorter,
    Longer,
    Seconds(f32),
}

impl TrailLife {
    /// The new lifetime from the current one: the next level of
    /// `TRAIL_LIFE` below / above (current values between levels snap).
    pub fn apply(self, current: f32) -> f32 {
        match self {
            TrailLife::Shorter => {
                TRAIL_LIFE.iter().rev().copied().find(|&l| l < current * 0.99).unwrap_or(TRAIL_LIFE[0])
            }
            TrailLife::Longer => {
                TRAIL_LIFE.iter().copied().find(|&l| l > current * 1.01).unwrap_or(TRAIL_LIFE[TRAIL_LIFE.len() - 1])
            }
            TrailLife::Seconds(s) => s.clamp(TRAIL_LIFE_RANGE.0, TRAIL_LIFE_RANGE.1),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tool {
    /// Left-drag pans the camera.
    #[default]
    Navigate,
    /// Food brush: holding the button grows food under the cursor.
    FoodAdd,
    /// Food eraser: holding the button shrinks the piles under the cursor.
    FoodRemove,
}

impl Tool {
    pub const ALL: [Tool; 3] = [Tool::Navigate, Tool::FoodAdd, Tool::FoodRemove];

    pub fn name(self) -> &'static str {
        match self {
            Tool::Navigate => "navigate",
            Tool::FoodAdd => "food-add",
            Tool::FoodRemove => "food-remove",
        }
    }

    pub fn from_name(s: &str) -> Option<Tool> {
        Tool::ALL.into_iter().find(|t| t.name() == s)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    Tool(Tool),
    /// `None` = toggle.
    Pause(Option<bool>),
    Speed(u32),
    /// `None` = toggle.
    Overlay(Option<bool>),
    ResetView,
    TrailLife(TrailLife),
    /// Food brush at a world point for `seconds` of brush time (CLI).
    Food {
        add: bool,
        x: f32,
        y: f32,
        seconds: f32,
    },
}

fn on_off(word: Option<&str>) -> Result<Option<bool>, String> {
    match word {
        None => Ok(None),
        Some("on") => Ok(Some(true)),
        Some("off") => Ok(Some(false)),
        Some(w) => Err(format!("expected on / off, got '{w}'")),
    }
}

impl Command {
    pub fn parse(text: &str) -> Result<Command, String> {
        let words: Vec<&str> = text.split_whitespace().collect();
        let num = |i: usize| -> Result<f32, String> {
            let w = words.get(i).ok_or_else(|| format!("'{text}': missing number"))?;
            w.parse::<f32>().ok().filter(|v| v.is_finite()).ok_or_else(|| format!("'{text}': bad number '{w}'"))
        };
        let cmd = match words.as_slice() {
            ["tool", name] => Command::Tool(Tool::from_name(name).ok_or_else(|| format!("unknown tool '{name}'"))?),
            ["pause", rest @ ..] if rest.len() <= 1 => Command::Pause(on_off(rest.first().copied())?),
            ["overlay", rest @ ..] if rest.len() <= 1 => Command::Overlay(on_off(rest.first().copied())?),
            ["speed", s] => {
                let v = s.parse::<u32>().ok().filter(|v| SPEEDS.contains(v));
                Command::Speed(v.ok_or_else(|| format!("speed must be one of {SPEEDS:?}, got '{s}'"))?)
            }
            ["view", "reset"] => Command::ResetView,
            ["trail-life", "shorter"] => Command::TrailLife(TrailLife::Shorter),
            ["trail-life", "longer"] => Command::TrailLife(TrailLife::Longer),
            ["trail-life", _] => Command::TrailLife(TrailLife::Seconds(num(1)?.max(0.0))),
            ["food", mode @ ("add" | "remove"), rest @ ..] if (2..=3).contains(&rest.len()) => Command::Food {
                add: *mode == "add",
                x: num(2)?,
                y: num(3)?,
                seconds: if rest.len() == 3 { num(4)?.max(0.0) } else { 1.0 },
            },
            _ => return Err(format!("unknown command '{text}'")),
        };
        Ok(cmd)
    }
}

/// A command of the `cmd=` list, optionally at a simulated time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scheduled {
    /// Simulated seconds; `None` = as soon as the simulation exists.
    pub at: Option<f32>,
    pub cmd: Command,
}

/// Parse a `cmd=` list: `;`-separated commands, each optionally `@S cmd`.
pub fn parse_list(text: &str) -> Result<Vec<Scheduled>, String> {
    let mut out = Vec::new();
    for item in text.split(';').map(str::trim).filter(|s| !s.is_empty()) {
        let (at, rest) = match item.strip_prefix('@') {
            Some(r) => {
                let (t, cmd) = r.split_once(char::is_whitespace).ok_or_else(|| format!("'{item}': missing command"))?;
                (Some(t.parse::<f32>().map_err(|_| format!("'{item}': bad time '{t}'"))?), cmd)
            }
            None => (None, item),
        };
        out.push(Scheduled { at, cmd: Command::parse(rest)? });
    }
    // Stable: commands with the same time keep their order.
    out.sort_by(|a, b| a.at.unwrap_or(f32::NEG_INFINITY).total_cmp(&b.at.unwrap_or(f32::NEG_INFINITY)));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_every_form() {
        assert_eq!(Command::parse("tool food-add"), Ok(Command::Tool(Tool::FoodAdd)));
        assert_eq!(Command::parse("pause"), Ok(Command::Pause(None)));
        assert_eq!(Command::parse("pause off"), Ok(Command::Pause(Some(false))));
        assert_eq!(Command::parse("speed 4"), Ok(Command::Speed(4)));
        assert_eq!(Command::parse("overlay on"), Ok(Command::Overlay(Some(true))));
        assert_eq!(Command::parse(" view  reset "), Ok(Command::ResetView));
        assert_eq!(Command::parse("trail-life longer"), Ok(Command::TrailLife(TrailLife::Longer)));
        assert_eq!(Command::parse("trail-life 30"), Ok(Command::TrailLife(TrailLife::Seconds(30.0))));
        assert_eq!(Command::parse("food add 1.5 -2"), Ok(Command::Food { add: true, x: 1.5, y: -2.0, seconds: 1.0 }));
        assert_eq!(
            Command::parse("food remove 3 4 2.5"),
            Ok(Command::Food { add: false, x: 3.0, y: 4.0, seconds: 2.5 })
        );
        for bad in [
            "trail-life",
            "trail-life x",
            "",
            "speed 3",
            "tool rock",
            "pause maybe",
            "food add 1",
            "food add x 2",
            "view",
        ] {
            assert!(Command::parse(bad).is_err(), "{bad}");
        }
        for t in Tool::ALL {
            assert_eq!(Command::parse(&format!("tool {}", t.name())), Ok(Command::Tool(t)));
        }
    }

    #[test]
    fn trail_life_steps() {
        assert_eq!(TrailLife::Longer.apply(20.0), 40.0);
        assert_eq!(TrailLife::Shorter.apply(20.0), 10.0);
        assert_eq!(TrailLife::Shorter.apply(5.0), 5.0);
        assert_eq!(TrailLife::Longer.apply(160.0), 160.0);
        assert_eq!(TrailLife::Longer.apply(30.0), 40.0);
        assert_eq!(TrailLife::Shorter.apply(30.0), 20.0);
        assert_eq!(TrailLife::Seconds(5000.0).apply(20.0), 600.0);
        // The default evaporation is one of the levels.
        let default = 1.0 / antsim::Params::default().evaporation;
        assert!(TRAIL_LIFE.iter().any(|&l| (l - default).abs() < 1e-3), "{default}");
    }

    #[test]
    fn list_with_times_is_sorted_and_stable() {
        let l = parse_list("@30 food add 1 2; speed 4; @10 overlay; @30 pause").unwrap();
        let at: Vec<Option<f32>> = l.iter().map(|s| s.at).collect();
        assert_eq!(at, [None, Some(10.0), Some(30.0), Some(30.0)]);
        assert_eq!(l[2].cmd, Command::Food { add: true, x: 1.0, y: 2.0, seconds: 1.0 });
        assert_eq!(l[3].cmd, Command::Pause(None));
        assert!(parse_list("@x speed 2").is_err());
        assert!(parse_list("@5").is_err());
    }
}
