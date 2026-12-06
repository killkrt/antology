//! WGSL composition: every module body is prefixed with constants generated
//! from Rust (`constants`, single source of truth for flags and table sizes)
//! and the shared declarations (`shaders/common.wgsl`). Compilation errors are
//! mapped back to the real file and line (`constants:N`, `common.wgsl:N` or
//! `<label>.wgsl:N`).
//!
//! If composition grows beyond one shared prefix, switch to a composer such as
//! `naga_oil` (`CLAUDE.md` conventions) instead of growing this.

use std::sync::OnceLock;

use antsim::ant::{COLONY_MASK, COLONY_SHIFT, FLAG_ALIVE, FLAG_CARRYING, FLAG_INSIDE};
use antsim::{MAX_COLONIES, MAX_FOOD_PILES};

use crate::backend::{MOUND_COUNT, MOUND_FOOD};

const COMMON: &str = include_str!("shaders/common.wgsl");

/// Every shader module of the app: (label, body). The `shader` tests validate
/// all of them with naga.
pub const MODULES: [(&str, &str); 3] = [
    ("ground", include_str!("shaders/ground.wgsl")),
    ("mounds", include_str!("shaders/mounds.wgsl")),
    ("ants", include_str!("shaders/ants.wgsl")),
];

/// WGSL constants mirrored from Rust.
fn constants() -> String {
    let u = |name: &str, v: u32| format!("const {name}: u32 = {v}u;\n");
    let mut s = String::from("// Generated from Rust (shader.rs `constants`).\n");
    s += &u("FLAG_ALIVE", FLAG_ALIVE);
    s += &u("FLAG_CARRYING", FLAG_CARRYING);
    s += &u("FLAG_INSIDE", FLAG_INSIDE);
    s += &u("COLONY_SHIFT", COLONY_SHIFT);
    s += &u("COLONY_MASK", COLONY_MASK);
    s += &u("MAX_COLONIES", MAX_COLONIES as u32);
    s += &u("MAX_FOOD_PILES", MAX_FOOD_PILES as u32);
    s += &u("MOUND_FOOD", MOUND_FOOD);
    s += &u("MOUND_COUNT", MOUND_COUNT as u32);
    s
}

/// (constants line count, full prefix).
fn prefix() -> &'static (u32, String) {
    static PREFIX: OnceLock<(u32, String)> = OnceLock::new();
    PREFIX.get_or_init(|| {
        let c = constants();
        (c.lines().count() as u32, format!("{c}{}", COMMON.trim_end()))
    })
}

/// Number of lines the shared prefix occupies in a composed source.
fn prefix_lines() -> u32 {
    prefix().1.lines().count() as u32
}

/// Shared prefix + module body.
pub fn compose(body: &str) -> String {
    format!("{}\n{body}", prefix().1)
}

/// Map a 1-based line of a composed source to `file:line`.
pub fn locate(label: &str, line: u32) -> String {
    let consts = prefix().0;
    let total = prefix_lines();
    if line <= consts {
        format!("constants:{line}")
    } else if line <= total {
        format!("common.wgsl:{}", line - consts)
    } else {
        format!("{label}.wgsl:{}", line - total)
    }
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
        let c = prefix().0;
        assert_eq!(locate("ground", 1), "constants:1");
        assert_eq!(locate("ground", c + 1), "common.wgsl:1");
        assert_eq!(locate("ground", p), format!("common.wgsl:{}", p - c));
        assert_eq!(locate("ground", p + 1), "ground.wgsl:1");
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
        for (label, body) in MODULES {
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
    }
}
