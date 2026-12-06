//! WebGPU device, surface, render targets and per-frame submission (the
//! scene itself is encoded by `render::Renderer`).
//!
//! Colour: the surface is configured with the platform's preferred format and
//! rendered through its sRGB view, so colours match between browsers (canvas
//! formats are never sRGB) and native Metal.

use std::sync::Arc;

use winit::window::Window;

use crate::backend::{GpuCtx, SimBackend};
use crate::render::{Globals, Renderer, Targets};
use crate::timing::{GpuTimer, GpuTimes};

pub struct Gpu {
    pub window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    /// Format of the view the passes render into (sRGB variant of `config.format`).
    view_format: wgpu::TextureFormat,
    targets: Targets,
    renderer: Renderer,
    timer: Option<GpuTimer>,
    /// Latest GPU pass timings that came back.
    pub gpu_times: Option<GpuTimes>,
    /// Adapter summary for the status line.
    pub adapter_line: String,
    /// Selected device limits for the status line.
    pub limits_line: String,
}

impl Gpu {
    pub async fn new(window: Arc<Window>, vsync: bool) -> Result<Self, String> {
        let mut instance_desc = wgpu::InstanceDescriptor::new_without_display_handle_from_env();
        // WebGPU only in browsers (no WebGL fallback is compiled in); Metal natively.
        instance_desc.backends =
            if cfg!(target_arch = "wasm32") { wgpu::Backends::BROWSER_WEBGPU } else { wgpu::Backends::PRIMARY };
        let instance = wgpu::Instance::new(instance_desc);

        let surface = instance.create_surface(window.clone()).map_err(|e| format!("create_surface failed: {e}"))?;
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                force_fallback_adapter: false,
                compatible_surface: Some(&surface),
                apply_limit_buckets: false,
            })
            .await
            .map_err(|e| format!("no WebGPU adapter available: {e}"))?;

        let info = adapter.get_info();
        let features = adapter.features();
        let adapter_limits = adapter.limits();
        log::info!("adapter info: {info:?}");
        log::info!("adapter features: {features:?}");
        log::debug!("adapter limits: {adapter_limits:#?}");

        // Ask for every limit the adapter offers (later milestones need large
        // storage buffers); the values in use are shown in the status line and
        // must be checked, never assumed (`PRODUCT.md` T12).
        let required_features = features & (wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::FLOAT32_BLENDABLE);
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("antology device"),
                required_features,
                required_limits: adapter_limits,
                ..Default::default()
            })
            .await
            .map_err(|e| format!("request_device failed: {e}"))?;
        device.on_uncaptured_error(Arc::new(|e| log::error!("uncaptured wgpu error: {e}")));
        device.set_device_lost_callback(|reason, msg| log::error!("device lost ({reason:?}): {msg}"));

        let adapter_line = format!(
            "{} · {:?} · {:?} · timestamp-query {} · float32-blendable {}",
            if info.name.is_empty() { "<unnamed adapter>" } else { &info.name },
            info.backend,
            info.device_type,
            yes_no(features.contains(wgpu::Features::TIMESTAMP_QUERY)),
            yes_no(features.contains(wgpu::Features::FLOAT32_BLENDABLE)),
        );
        let limits_line = limits_summary(&device.limits());

        let size = window.inner_size();
        let caps = surface.get_capabilities(&adapter);
        let mut config = surface
            .get_default_config(&adapter, size.width.max(1), size.height.max(1))
            .ok_or("surface not supported by the adapter")?;
        let view_format = config.format.add_srgb_suffix();
        if view_format != config.format {
            config.view_formats = vec![view_format];
        }
        config.present_mode = if vsync { wgpu::PresentMode::AutoVsync } else { wgpu::PresentMode::AutoNoVsync };
        log::info!(
            "surface formats {:?}; configured {:?}, rendering through {:?}",
            caps.formats,
            config.format,
            view_format
        );
        surface.configure(&device, &config);

        let targets = Targets::new(&device, config.width, config.height, view_format);
        let renderer = Renderer::new(&device, view_format).await?;
        let timer = GpuTimer::new(&device, &queue);

        Ok(Self {
            window,
            surface,
            device,
            queue,
            config,
            view_format,
            targets,
            renderer,
            timer,
            gpu_times: None,
            adapter_line,
            limits_line,
        })
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        let max = self.device.limits().max_texture_dimension_2d;
        let (w, h) = (width.clamp(1, max), height.clamp(1, max));
        if (w, h) == (self.config.width, self.config.height) {
            return;
        }
        self.config.width = w;
        self.config.height = h;
        self.surface.configure(&self.device, &self.config);
        self.targets = Targets::new(&self.device, w, h, self.view_format);
    }

    pub fn size(&self) -> (u32, u32) {
        (self.config.width, self.config.height)
    }

    pub fn ctx(&self) -> GpuCtx<'_> {
        GpuCtx { device: &self.device, queue: &self.queue, timer: self.timer.as_ref() }
    }

    /// Clones of the device and queue (cheap handles) for async set-up work.
    pub fn handles(&self) -> (wgpu::Device, wgpu::Queue) {
        (self.device.clone(), self.queue.clone())
    }

    /// Once per frame: let finished readbacks run their callbacks (native:
    /// only `poll` does; web: no-op) and pick up the newest GPU timings
    /// (returned when a new sample came back).
    pub fn poll(&mut self) -> Option<GpuTimes> {
        let _ = self.device.poll(wgpu::PollType::Poll);
        let t = self.timer.as_ref().and_then(GpuTimer::poll);
        if t.is_some() {
            self.gpu_times = t;
        }
        t
    }

    /// Bind a simulation backend's buffers for rendering.
    pub fn attach(&mut self, backend: &dyn SimBackend) {
        self.renderer.attach(&self.device, backend.buffers(), &backend.world());
    }

    pub fn aspect(&self) -> f32 {
        self.config.width as f32 / self.config.height as f32
    }

    /// Encode and submit one frame. Returns `false` if the frame was skipped.
    pub fn render(&mut self, globals: &Globals) -> bool {
        let frame = match self.surface.get_current_texture() {
            // Suboptimal: present anyway; the next Resized event reconfigures.
            wgpu::CurrentSurfaceTexture::Success(f) | wgpu::CurrentSurfaceTexture::Suboptimal(f) => f,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.surface.configure(&self.device, &self.config);
                return false;
            }
            wgpu::CurrentSurfaceTexture::Occluded | wgpu::CurrentSurfaceTexture::Timeout => return false,
            wgpu::CurrentSurfaceTexture::Validation => {
                log::warn!("skipping frame: surface validation error");
                return false;
            }
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor { format: Some(self.view_format), ..Default::default() });
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("frame") });
        let timestamps = self.timer.as_ref().map(GpuTimer::render_writes);
        self.renderer.encode(&self.queue, &mut encoder, &self.targets, &view, globals, timestamps);
        if let Some(t) = &self.timer {
            t.resolve(&mut encoder);
        }
        self.queue.submit([encoder.finish()]);
        if let Some(t) = &self.timer {
            t.after_submit();
        }
        self.window.pre_present_notify();
        self.queue.present(frame);
        true
    }
}

fn yes_no(b: bool) -> &'static str {
    if b { "yes" } else { "no" }
}

fn mib(bytes: u64) -> String {
    format!("{} MiB", bytes / (1024 * 1024))
}

/// The limits that later milestones depend on (ant / field buffer sizes,
/// storage buffers per stage, dispatch size, canvas size).
fn limits_summary(l: &wgpu::Limits) -> String {
    format!(
        "limits: storage binding {} · buffer {} · storage buffers/stage {} · workgroups/dim {} · invocations/wg {} · texture 2D {}",
        mib(l.max_storage_buffer_binding_size),
        mib(l.max_buffer_size),
        l.max_storage_buffers_per_shader_stage,
        l.max_compute_workgroups_per_dimension,
        l.max_compute_invocations_per_workgroup,
        l.max_texture_dimension_2d,
    )
}
