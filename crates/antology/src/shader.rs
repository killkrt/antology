//! WGSL composition: shared declarations (`shaders/common.wgsl`) are
//! prepended to every module body. Compilation errors are mapped back to the
//! real file and line (`common.wgsl:N` or `<label>.wgsl:N`).
//!
//! If composition grows beyond one shared prefix, switch to a composer such as
//! `naga_oil` (`CLAUDE.md` conventions) instead of growing this.

const COMMON: &str = include_str!("shaders/common.wgsl");

/// Number of lines the shared prefix occupies in a composed source.
fn prefix_lines() -> u32 {
    COMMON.trim_end().lines().count() as u32
}

/// Shared prefix + module body.
pub fn compose(body: &str) -> String {
    format!("{}\n{body}", COMMON.trim_end())
}

/// Map a 1-based line of a composed source to `file:line`.
pub fn locate(label: &str, line: u32) -> String {
    let prefix = prefix_lines();
    if line <= prefix { format!("common.wgsl:{line}") } else { format!("{label}.wgsl:{}", line - prefix) }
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
        assert_eq!(locate("ground", 1), "common.wgsl:1");
        assert_eq!(locate("ground", p), format!("common.wgsl:{p}"));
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
}
