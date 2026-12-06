//! WebGPU device, surface, pipelines and per-frame encoding.
//!
//! M1: one render pass that clears the frame and draws the ground plane.
//! Colour: the surface is configured with the platform's preferred format and
//! rendered through its sRGB view, so colours match between browsers (canvas
//! formats are never sRGB) and native Metal.

use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use winit::window::Window;

use crate::shader;

pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const CLEAR: wgpu::Color = wgpu::Color { r: 0.06, g: 0.07, b: 0.05, a: 1.0 };

/// Mirrors `Globals` in `shaders/common.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Globals {
    pub view_proj: [[f32; 4]; 4],
    pub light_dir: [f32; 4],
    /// x: time s, y: half world size, z: ground grid spacing, w: unused.
    pub world: [f32; 4],
}

const _: () = assert!(size_of::<Globals>() == 96, "keep Globals in sync with common.wgsl");

pub struct Gpu {
    pub window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    /// Format of the view the passes render into (sRGB variant of `config.format`).
    view_format: wgpu::TextureFormat,
    depth_view: wgpu::TextureView,
    ground_pipeline: wgpu::RenderPipeline,
    globals_buf: wgpu::Buffer,
    globals_bg: wgpu::BindGroup,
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
        let depth_view = create_depth(&device, &config);

        let ground_sm = shader::create_module(&device, "ground", include_str!("shaders/ground.wgsl")).await?;

        let globals_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("globals bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: wgpu::BufferSize::new(size_of::<Globals>() as u64),
                },
                count: None,
            }],
        });
        let globals_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("globals"),
            size: size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let globals_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("globals bg"),
            layout: &globals_bgl,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: globals_buf.as_entire_binding() }],
        });

        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ground layout"),
            bind_group_layouts: &[Some(&globals_bgl)],
            immediate_size: 0,
        });
        let ground_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ground pipeline"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &ground_sm,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &ground_sm,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(view_format.into())],
            }),
            multiview_mask: None,
            cache: None,
        });

        Ok(Self {
            window,
            surface,
            device,
            queue,
            config,
            view_format,
            depth_view,
            ground_pipeline,
            globals_buf,
            globals_bg,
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
        self.depth_view = create_depth(&self.device, &self.config);
    }

    pub fn size(&self) -> (u32, u32) {
        (self.config.width, self.config.height)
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
        self.queue.write_buffer(&self.globals_buf, 0, bytemuck::bytes_of(globals));

        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor { format: Some(self.view_format), ..Default::default() });
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("frame") });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("main pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(CLEAR), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_view,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.ground_pipeline);
            pass.set_bind_group(0, &self.globals_bg, &[]);
            pass.draw(0..6, 0..1);
        }
        self.queue.submit([encoder.finish()]);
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

fn create_depth(device: &wgpu::Device, config: &wgpu::SurfaceConfiguration) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("depth"),
            size: wgpu::Extent3d { width: config.width, height: config.height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
        .create_view(&wgpu::TextureViewDescriptor::default())
}
