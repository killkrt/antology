//! WGSL composition: every module body is prefixed with constants generated
//! from Rust (`constants`, single source of truth for flags, table sizes and
//! simulation constants) and the shared declarations (`shaders/common.wgsl`
//! for rendering and simulation, `shaders/sim_common.wgsl` for the
//! simulation; unused declarations cost nothing). Compilation errors are
//! mapped back to the real file and line (`constants:N`, `common.wgsl:N`,
//! `sim_common.wgsl:N` or `<label>.wgsl:N`).
//!
//! If composition needs more than one fixed prefix (per-module includes,
//! conditional parts), switch to a composer such as `naga_oil` (`CLAUDE.md`
//! conventions) instead of growing this.

use std::sync::OnceLock;

use antsim::ant::{COLONY_MASK, COLONY_SHIFT, FLAG_ALIVE, FLAG_CARRYING, FLAG_INSIDE};
use antsim::population::{CONTROL_ALIVE, CONTROL_COLONY_MASK, CONTROL_DEAD};
use antsim::{MAX_COLONIES, MAX_FOOD_PILES, sim, stats};

use crate::backend::{MOUND_COUNT, MOUND_FOOD};

/// Shared parts after the generated constants: (file name, text).
const PARTS: [(&str, &str); 2] = [
    ("common.wgsl", include_str!("shaders/common.wgsl")),
    ("sim_common.wgsl", include_str!("shaders/sim_common.wgsl")),
];

/// Render shader modules: (label, body).
pub const MODULES: [(&str, &str); 3] = [
    ("ground", include_str!("shaders/ground.wgsl")),
    ("mounds", include_str!("shaders/mounds.wgsl")),
    ("ants", include_str!("shaders/ants.wgsl")),
];

/// Simulation compute modules (`backend::gpu`): (label, body).
pub const SIM_MODULES: [(&str, &str); 8] = [
    ("grid", include_str!("shaders/grid.wgsl")),
    ("scan", include_str!("shaders/scan.wgsl")),
    ("spawn", include_str!("shaders/spawn.wgsl")),
    ("behaviour", include_str!("shaders/behaviour.wgsl")),
    ("contacts", include_str!("shaders/contacts.wgsl")),
    ("finish", include_str!("shaders/finish.wgsl")),
    ("field", include_str!("shaders/field.wgsl")),
    ("food", include_str!("shaders/food.wgsl")),
];

/// WGSL constants mirrored from Rust.
fn constants() -> String {
    let u = |name: &str, v: u32| format!("const {name}: u32 = {v}u;\n");
    // `{:?}` prints the shortest decimal that round-trips to the same f32,
    // always with a '.' or an exponent (a valid WGSL float literal).
    let f = |name: &str, v: f32| format!("const {name}: f32 = {v:?};\n");
    let mut s = String::from("// Generated from Rust (shader.rs `constants`).\n");
    s += &u("FLAG_ALIVE", FLAG_ALIVE);
    s += &u("FLAG_CARRYING", FLAG_CARRYING);
    s += &u("FLAG_INSIDE", FLAG_INSIDE);
    s += &u("COLONY_SHIFT", COLONY_SHIFT);
    s += &u("COLONY_MASK", COLONY_MASK);
    s += &u("MAX_COLONIES", MAX_COLONIES as u32);
    s += &u("MAX_FOOD_PILES", MAX_FOOD_PILES as u32);
    s += &u("MAX_PILE_EDITS", crate::backend::gpu::MAX_PILE_EDITS as u32);
    s += &u("MOUND_FOOD", MOUND_FOOD);
    s += &u("MOUND_COUNT", MOUND_COUNT as u32);
    s += &u("CONTROL_ALIVE", CONTROL_ALIVE);
    s += &u("CONTROL_COLONY_MASK", CONTROL_COLONY_MASK);
    s += &u("CONTROL_DEAD", CONTROL_DEAD);
    s += &u("CHANNELS_PER_COLONY", antsim::CHANNELS_PER_COLONY as u32);
    s += &u("TO_HOME", antsim::TO_HOME as u32);
    s += &u("TO_FOOD", antsim::TO_FOOD as u32);
    s += &u("LOOK_STRIDE", sim::LOOK_STRIDE as u32);
    s += &f("ANT_RADIUS", antsim::ANT_RADIUS);
    s += &f("CONTACT_DIST", antsim::CONTACT_DIST);
    s += &f("STRIDE", antsim::STRIDE);
    s += &f("DEPOSIT_SCALE", antsim::DEPOSIT_SCALE);
    s += &f("FOOD_DENSITY", antsim::FOOD_DENSITY);
    s += &f("FOOD_MIN_RADIUS", antsim::FOOD_MIN_RADIUS);
    s += &f("SPEED_SPREAD", antsim::params::SPEED_SPREAD);
    s += &f("REACH", sim::REACH);
    s += &f("NEST_NO_TRAIL", sim::NEST_NO_TRAIL);
    s += &f("NEST_REENTER", sim::NEST_REENTER);
    s += &f("NEST_STAY_MIN", sim::NEST_STAY_MIN);
    s += &f("NEST_STAY_SPREAD", sim::NEST_STAY_SPREAD);
    s += &f("NEST_EXIT_SPREAD", sim::NEST_EXIT_SPREAD);
    s += &f("NEST_EXIT_WIDEN", sim::NEST_EXIT_WIDEN);
    s += &f("NEST_EXIT_CLEAR", sim::NEST_EXIT_CLEAR);
    s += &f("BLOCKED_SPEED", sim::BLOCKED_SPEED);
    s += &f("BLOCKED_DECAY", sim::BLOCKED_DECAY);
    s += &f("OVERLAP_EPS", stats::OVERLAP_EPS);
    s += &f("DEEP_FRACTION", stats::DEEP_FRACTION);
    s
}

/// The composed prefix and where each part starts.
struct Prefix {
    text: String,
    /// (name, first line, last line) of each part, 1-based, inclusive.
    parts: Vec<(&'static str, u32, u32)>,
}

fn prefix() -> &'static Prefix {
    static PREFIX: OnceLock<Prefix> = OnceLock::new();
    PREFIX.get_or_init(|| {
        let mut text = constants();
        let mut parts = vec![("constants", 1, text.lines().count() as u32)];
        for (name, body) in PARTS {
            let first = text.lines().count() as u32 + 1;
            text += body.trim_end();
            text.push('\n');
            parts.push((name, first, text.lines().count() as u32));
        }
        text.pop();
        Prefix { text, parts }
    })
}

/// Number of lines the shared prefix occupies in a composed source.
fn prefix_lines() -> u32 {
    prefix().text.lines().count() as u32
}

/// Shared prefix + module body.
pub fn compose(body: &str) -> String {
    format!("{}\n{body}", prefix().text)
}

/// Map a 1-based line of a composed source to `file:line`.
pub fn locate(label: &str, line: u32) -> String {
    for &(name, first, last) in &prefix().parts {
        if (first..=last).contains(&line) {
            return format!("{name}:{}", line - first + 1);
        }
    }
    format!("{label}.wgsl:{}", line - prefix_lines())
}

/// Create a shader module and fail with readable messages on any error.
/// Uses an error scope plus `get_compilation_info` because wgpu's default
/// handler hides shader errors (`docs/spike/LESSONS.md`).
pub async fn create_module(device: &wgpu::Device, label: &str, body: &str) -> Result<wgpu::ShaderModule, String> {
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(compose(body).into()),
    });
    let scope_error = scope.pop().await;
    let info = module.get_compilation_info().await;
    let mut errors: Vec<String> = info
        .messages
        .iter()
        .filter(|m| m.message_type == wgpu::CompilationMessageType::Error)
        .map(|m| match &m.location {
            Some(loc) => format!("{}: {}", locate(label, loc.line_number), m.message),
            None => format!("{label}.wgsl: {}", m.message),
        })
        .collect();
    if errors.is_empty()
        && let Some(e) = scope_error
    {
        errors.push(format!("{label}.wgsl: {e}"));
    }
    if errors.is_empty() { Ok(module) } else { Err(format!("shader error\n{}", errors.join("\n"))) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locate_maps_prefix_and_body_lines() {
        let p = prefix_lines();
        let parts = &prefix().parts;
        let (_, common_first, _) = parts[1];
        let (_, sim_first, sim_last) = parts[2];
        assert_eq!(locate("ground", 1), "constants:1");
        assert_eq!(locate("ground", common_first), "common.wgsl:1");
        assert_eq!(locate("ground", sim_first), "sim_common.wgsl:1");
        assert_eq!(sim_last, p);
        assert_eq!(locate("ground", p + 1), "ground.wgsl:1");
        let src = compose("");
        let lines: Vec<&str> = src.lines().collect();
        assert!(lines[common_first as usize - 1].starts_with("// Shared declarations"));
        assert!(lines[sim_first as usize - 1].starts_with("// Shared declarations of the GPU simulation"));
    }

    #[test]
    fn body_line_lands_where_locate_says() {
        let src = compose("first\nsecond");
        let p = prefix_lines() as usize;
        let lines: Vec<&str> = src.lines().collect();
        assert_eq!(lines[p], "first"); // 0-based index p = 1-based line p+1
        assert_eq!(locate("x", p as u32 + 2), "x.wgsl:2");
        assert_eq!(lines[p + 1], "second");
    }

    fn parse(label: &str, body: &str) -> naga::Module {
        let src = compose(body);
        naga::front::wgsl::parse_str(&src).unwrap_or_else(|e| panic!("{label}: {}", e.emit_to_string(&src)))
    }

    /// Every module parses and validates (catches shader errors without a GPU, in CI).
    #[test]
    fn all_modules_validate() {
        for (label, body) in MODULES.into_iter().chain(SIM_MODULES) {
            let module = parse(label, body);
            naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty())
                .validate(&module)
                .unwrap_or_else(|e| panic!("{label}: {e:?}"));
        }
    }

    /// WGSL struct sizes match their Rust mirrors.
    #[test]
    fn shared_struct_sizes_match_rust() {
        let module = parse("empty", "");
        let mut layouter = naga::proc::Layouter::default();
        layouter.update(module.to_ctx()).unwrap();
        let size = |name: &str| {
            let (handle, _) = module
                .types
                .iter()
                .find(|(_, t)| t.name.as_deref() == Some(name))
                .unwrap_or_else(|| panic!("no struct {name}"));
            layouter[handle].size as usize
        };
        assert_eq!(size("Globals"), size_of::<crate::render::Globals>());
        assert_eq!(size("Ant"), size_of::<antsim::Ant>());
        assert_eq!(size("Mound"), size_of::<crate::backend::Mound>());
        assert_eq!(size("SimParams"), size_of::<crate::backend::gpu::SimParams>());
        assert_eq!(size("GridParams"), size_of::<crate::backend::gpu::GridParams>());
        assert_eq!(size("Pile"), size_of::<crate::backend::gpu::Pile>());
        assert_eq!(size("SimState"), size_of::<crate::backend::gpu::SimState>());
        assert_eq!(size("PileEdit"), size_of::<crate::backend::gpu::PileEditGpu>());
        assert_eq!(size("PileEdits"), size_of::<crate::backend::gpu::PileEdits>());
    }
}
