//! Scene renderer: ground (+ pheromone overlay), mounds (nests, food piles)
//! and instanced ants, in one 4x MSAA render pass. Bind group 0 = `Globals`
//! (shared by every pipeline); bind group 1 = the one backend storage buffer
//! each pipeline reads (field, mound table, ants).

use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

use crate::backend::{MOUND_COUNT, SceneBuffers, WorldInfo};
use crate::{mesh, shader};

pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
pub const SAMPLE_COUNT: u32 = 4;
const CLEAR: wgpu::Color = wgpu::Color { r: 0.06, g: 0.07, b: 0.05, a: 1.0 };

/// Colony colours (linear rgb). Distinguishable for colour-blind users by
/// lightness as well as hue (PRODUCT §6): dark red-brown, light amber, mid
/// blue, pale cream. Final palette in the M15 art pass.
pub const COLONY_COLORS: [[f32; 4]; antsim::MAX_COLONIES] =
    [[0.13, 0.035, 0.02, 1.0], [0.80, 0.42, 0.04, 1.0], [0.06, 0.16, 0.55, 1.0], [0.85, 0.82, 0.70, 1.0]];
/// Food piles and carried pellets (linear rgb).
pub const FOOD_COLOR: [f32; 4] = [0.36, 0.48, 0.07, 1.0];

/// Mirrors `Globals` in `shaders/common.wgsl` (size checked by the `shader` tests).
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Globals {
    pub view_proj: [[f32; 4]; 4],
    pub light_dir: [f32; 4],
    /// x: time s, y: half world size, z: ground grid spacing, w: unused.
    pub world: [f32; 4],
    /// x: field width (cells), y: field height, z: cell size, w: overlay gain (0 = off).
    pub field: [f32; 4],
    /// x: colonies.
    pub counts: [u32; 4],
    pub colony_color: [[f32; 4]; antsim::MAX_COLONIES],
    pub food_color: [f32; 4],
    /// Tool brush ring on the ground: x, z (world), radius, mode (0 none,
    /// `BRUSH_ADD`, `BRUSH_REMOVE`).
    pub brush: [f32; 4],
}

const _: () = assert!(size_of::<Globals>() == 224);

/// `Globals::brush` modes.
pub const BRUSH_ADD: f32 = 1.0;
pub const BRUSH_REMOVE: f32 = 2.0;

impl Globals {
    pub fn new(view_proj: glam::Mat4, time_s: f32, world: &WorldInfo, grid_spacing: f32, overlay_gain: f32) -> Self {
        let light = glam::Vec3::new(0.4, 1.0, 0.3).normalize();
        Self {
            view_proj: view_proj.to_cols_array_2d(),
            light_dir: [light.x, light.y, light.z, 0.0],
            world: [time_s, world.half, grid_spacing, 0.0],
            field: [world.field.w as f32, world.field.h as f32, world.field.cell, overlay_gain],
            counts: [world.colonies, 0, 0, 0],
            colony_color: COLONY_COLORS,
            food_color: FOOD_COLOR,
            brush: [0.0; 4],
        }
    }
}

/// Bind groups that depend on a backend's buffers.
struct Attached {
    ground: wgpu::BindGroup,
    mounds: wgpu::BindGroup,
    ants: wgpu::BindGroup,
    capacity: u32,
}

pub struct Renderer {
    globals_buf: wgpu::Buffer,
    globals_bg: wgpu::BindGroup,
    storage_bgl: wgpu::BindGroupLayout,
    ground: wgpu::RenderPipeline,
    mounds: wgpu::RenderPipeline,
    ants: wgpu::RenderPipeline,
    ant_vb: wgpu::Buffer,
    ant_ib: wgpu::Buffer,
    ant_indices: u32,
    mound_vb: wgpu::Buffer,
    mound_ib: wgpu::Buffer,
    mound_indices: u32,
    attached: Option<Attached>,
}

impl Renderer {
    pub async fn new(device: &wgpu::Device, color_format: wgpu::TextureFormat) -> Result<Self, String> {
        let [ground_sm, mounds_sm, ants_sm] = {
            let mut modules = Vec::new();
            for (label, body) in shader::MODULES {
                modules.push(shader::create_module(device, label, body).await?);
            }
            modules.try_into().map_err(|_| "shader module count".to_string())?
        };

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
        let storage_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("scene storage bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: None,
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
            label: Some("scene layout"),
            bind_group_layouts: &[Some(&globals_bgl), Some(&storage_bgl)],
            immediate_size: 0,
        });

        let pipeline = |label: &str, module: &wgpu::ShaderModule, buffers: &[Option<wgpu::VertexBufferLayout>]| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module,
                    entry_point: Some("vs_main"),
                    compilation_options: Default::default(),
                    buffers,
                },
                // No culling: the leg prisms are open and the meshes are tiny.
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::Less),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState { count: SAMPLE_COUNT, ..Default::default() },
                fragment: Some(wgpu::FragmentState {
                    module,
                    entry_point: Some("fs_main"),
                    compilation_options: Default::default(),
                    targets: &[Some(color_format.into())],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let ground = pipeline("ground pipeline", &ground_sm, &[]);
        let mounds = pipeline(
            "mounds pipeline",
            &mounds_sm,
            &[Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<mesh::MoundVertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &mesh::MOUND_ATTRS,
            })],
        );
        let ants = pipeline(
            "ants pipeline",
            &ants_sm,
            &[Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<mesh::AntVertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &mesh::ANT_ATTRS,
            })],
        );

        let buffer = |label: &str, contents: &[u8], usage: wgpu::BufferUsages| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(label), contents, usage })
        };
        let ant_mesh = mesh::ant();
        let mound_mesh = mesh::mound();
        log::info!("ant mesh: {} vertices, {} triangles", ant_mesh.vertices.len(), ant_mesh.indices.len() / 3);
        Ok(Self {
            globals_buf,
            globals_bg,
            storage_bgl,
            ground,
            mounds,
            ants,
            ant_vb: buffer("ant vertices", bytemuck::cast_slice(&ant_mesh.vertices), wgpu::BufferUsages::VERTEX),
            ant_ib: buffer("ant indices", bytemuck::cast_slice(&ant_mesh.indices), wgpu::BufferUsages::INDEX),
            ant_indices: ant_mesh.indices.len() as u32,
            mound_vb: buffer("mound vertices", bytemuck::cast_slice(&mound_mesh.vertices), wgpu::BufferUsages::VERTEX),
            mound_ib: buffer("mound indices", bytemuck::cast_slice(&mound_mesh.indices), wgpu::BufferUsages::INDEX),
            mound_indices: mound_mesh.indices.len() as u32,
            attached: None,
        })
    }

    /// Bind a backend's buffers (call again when the backend changes).
    pub fn attach(&mut self, device: &wgpu::Device, buffers: SceneBuffers, world: &WorldInfo) {
        let bg = |label: &str, buf: &wgpu::Buffer| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout: &self.storage_bgl,
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: buf.as_entire_binding() }],
            })
        };
        self.attached = Some(Attached {
            ground: bg("field bg", buffers.field),
            mounds: bg("mounds bg", buffers.mounds),
            ants: bg("ants bg", buffers.ants),
            capacity: world.capacity,
        });
    }

    /// Encode the scene pass into `encoder`.
    pub fn encode(
        &self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        targets: &Targets,
        resolve: &wgpu::TextureView,
        globals: &Globals,
        timestamp_writes: Option<wgpu::RenderPassTimestampWrites<'_>>,
    ) {
        queue.write_buffer(&self.globals_buf, 0, bytemuck::bytes_of(globals));
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("scene pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &targets.color,
                depth_slice: None,
                resolve_target: Some(resolve),
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(CLEAR), store: wgpu::StoreOp::Discard },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &targets.depth,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                stencil_ops: None,
            }),
            timestamp_writes,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        let Some(att) = &self.attached else { return };
        pass.set_bind_group(0, &self.globals_bg, &[]);

        pass.set_pipeline(&self.ground);
        pass.set_bind_group(1, &att.ground, &[]);
        pass.draw(0..6, 0..1);

        pass.set_pipeline(&self.mounds);
        pass.set_bind_group(1, &att.mounds, &[]);
        pass.set_vertex_buffer(0, self.mound_vb.slice(..));
        pass.set_index_buffer(self.mound_ib.slice(..), wgpu::IndexFormat::Uint16);
        pass.draw_indexed(0..self.mound_indices, 0, 0..MOUND_COUNT as u32);

        pass.set_pipeline(&self.ants);
        pass.set_bind_group(1, &att.ants, &[]);
        pass.set_vertex_buffer(0, self.ant_vb.slice(..));
        pass.set_index_buffer(self.ant_ib.slice(..), wgpu::IndexFormat::Uint16);
        pass.draw_indexed(0..self.ant_indices, 0, 0..att.capacity);
    }
}

/// Multisampled colour and depth targets (resolved into the surface view).
pub struct Targets {
    color: wgpu::TextureView,
    depth: wgpu::TextureView,
}

impl Targets {
    pub fn new(device: &wgpu::Device, width: u32, height: u32, color_format: wgpu::TextureFormat) -> Self {
        let tex = |label: &str, format: wgpu::TextureFormat| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: SAMPLE_COUNT,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                    view_formats: &[],
                    texture_binding_view_dimension: None,
                })
                .create_view(&wgpu::TextureViewDescriptor::default())
        };
        Self { color: tex("msaa colour", color_format), depth: tex("msaa depth", DEPTH_FORMAT) }
    }
}
