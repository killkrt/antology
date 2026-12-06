//! Orbit / pan / zoom camera around a target on the ground plane (ported
//! from the spike `camera.rs`). World axes: x and z on the ground, y up;
//! world units = ant lengths.

use glam::camera::rh::{proj::directx, view};
use glam::{Mat4, Vec3};

const FOV_Y_DEG: f32 = 45.0;

pub struct OrbitCamera {
    pub target: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
}

impl OrbitCamera {
    pub fn framing(half_world: f32, aspect: f32) -> Self {
        let mut c = Self { target: Vec3::ZERO, yaw: 0.0, pitch: 0.0, distance: 1.0 };
        c.frame(half_world, aspect);
        c
    }

    /// Default view direction, at the smallest distance that keeps the four
    /// world corners inside the view (with a margin). Bisection: corners move
    /// towards the screen centre monotonically as the distance grows.
    pub fn frame(&mut self, half_world: f32, aspect: f32) {
        const MARGIN_NDC: f32 = 0.95;
        self.target = Vec3::ZERO;
        self.yaw = -0.6;
        self.pitch = 0.9;
        let (mut lo, mut hi) = (half_world * 0.1, half_world * 50.0);
        for _ in 0..40 {
            self.distance = 0.5 * (lo + hi);
            if self.corners_within(half_world, aspect, MARGIN_NDC) {
                hi = self.distance;
            } else {
                lo = self.distance;
            }
        }
        self.distance = hi;
    }

    fn corners_within(&self, half_world: f32, aspect: f32, limit: f32) -> bool {
        let vp = self.view_proj(aspect, half_world);
        [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].iter().all(|&(sx, sz)| {
            let clip = vp * glam::Vec4::new(sx * half_world, 0.0, sz * half_world, 1.0);
            clip.w > 0.0 && (clip.x / clip.w).abs() <= limit && (clip.y / clip.w).abs() <= limit
        })
    }

    fn eye(&self) -> Vec3 {
        let dir = Vec3::new(self.pitch.cos() * self.yaw.cos(), self.pitch.sin(), self.pitch.cos() * self.yaw.sin());
        self.target + dir * self.distance
    }

    pub fn view_proj(&self, aspect: f32, half_world: f32) -> Mat4 {
        let view = view::look_at_mat4(self.eye(), self.target, Vec3::Y);
        let near = (self.distance * 0.01).max(0.02);
        let far = self.distance * 3.0 + half_world * 4.0;
        // WebGPU clip space: y up, depth in [0, 1] (the DirectX convention, LESSONS L4).
        directx::perspective(FOV_Y_DEG.to_radians(), aspect, near, far) * view
    }

    /// Drag in pixels.
    pub fn orbit(&mut self, dx: f32, dy: f32) {
        self.yaw += dx * 0.005;
        self.pitch = (self.pitch + dy * 0.005).clamp(0.05, 1.55);
    }

    /// Drag in pixels; `viewport_h` converts pixels to world units at the target.
    pub fn pan(&mut self, dx: f32, dy: f32, viewport_h: f32) {
        let world_per_px = 2.0 * self.distance * (FOV_Y_DEG.to_radians() * 0.5).tan() / viewport_h.max(1.0);
        let forward = Vec3::new(-self.yaw.cos(), 0.0, -self.yaw.sin());
        let right = forward.cross(Vec3::Y);
        self.target += (-right * dx + forward * dy) * world_per_px;
    }

    /// Keyboard / continuous pan: `right` and `forward` in fractions of the
    /// camera distance (screen-aligned on the ground plane).
    pub fn move_by(&mut self, right: f32, forward: f32) {
        let f = Vec3::new(-self.yaw.cos(), 0.0, -self.yaw.sin());
        let r = f.cross(Vec3::Y);
        self.target += (r * right + f * forward) * self.distance;
    }

    /// Keep the target over the world (with a margin) so the scene cannot be
    /// lost off-screen.
    pub fn clamp_target(&mut self, half_world: f32) {
        let lim = half_world * 1.1;
        self.target.x = self.target.x.clamp(-lim, lim);
        self.target.z = self.target.z.clamp(-lim, lim);
        self.target.y = 0.0;
    }

    /// Positive `steps` zooms in.
    pub fn zoom(&mut self, steps: f32) {
        self.zoom_by((steps * 0.15).exp());
    }

    /// Multiplicative zoom (pinch): `ratio > 1` zooms in.
    pub fn zoom_by(&mut self, ratio: f32) {
        self.distance = (self.distance / ratio.max(1e-3)).clamp(0.5, 20_000.0);
    }

    /// Rotate around the vertical axis by `radians` of on-screen twist
    /// (positive = clockwise on screen, the scene follows the fingers).
    pub fn twist(&mut self, radians: f32) {
        self.yaw -= radians;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_projects_to_screen_centre_with_valid_depth() {
        let cam = OrbitCamera::framing(100.0, 1.6);
        let clip = cam.view_proj(1.6, 100.0) * glam::Vec4::new(0.0, 0.0, 0.0, 1.0);
        let ndc = clip.truncate() / clip.w;
        assert!(ndc.x.abs() < 1e-5 && ndc.y.abs() < 1e-5);
        assert!(ndc.z > 0.0 && ndc.z < 1.0);
    }

    #[test]
    fn framing_keeps_world_corners_in_view() {
        for aspect in [0.5, 1.0, 1.6, 2.4] {
            let cam = OrbitCamera::framing(100.0, aspect);
            assert!(cam.corners_within(100.0, aspect, 0.951));
            assert!(!cam.corners_within(100.0, aspect, 0.94), "fit is tight");
            let vp = cam.view_proj(aspect, 100.0);
            for (x, z) in [(-100.0, -100.0), (100.0, -100.0), (100.0, 100.0), (-100.0, 100.0)] {
                let clip = vp * glam::Vec4::new(x, 0.0, z, 1.0);
                let ndc = clip.truncate() / clip.w;
                assert!(ndc.x.abs() <= 1.0 && ndc.y.abs() <= 1.0 && (0.0..=1.0).contains(&ndc.z), "{x},{z} -> {ndc}");
            }
        }
    }
}
