//! Simulation backend seam. A backend owns the simulation state and the GPU
//! buffers the renderer reads (ants, mound table, pheromone field); the
//! renderer binds those buffers once (`render::Renderer::attach`) and never
//! reads simulation state on the CPU.
//!
//! - `cpu` (M3, kept afterwards as `backend=cpu`): `antsim::Sim` on the CPU,
//!   buffers uploaded with `queue.write_buffer` every frame. Debug backend and
//!   reference; holds 60 fps only at a few thousand ants.
//! - `gpu` (M4, default): the same rules in WGSL compute shaders writing the
//!   same buffers (same layouts) — nothing on the CPU needs this frame's
//!   results; statistics come back through a non-blocking readback pool.

mod cpu;
pub mod gpu;

pub use cpu::CpuBackend;
pub use gpu::GpuBackend;

use bytemuck::{Pod, Zeroable};

/// One entry of the mound table (nests and food piles), mirrored by `Mound`
/// in `shaders/common.wgsl` (size checked by the `shader` tests).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct Mound {
    pub center: [f32; 2],
    /// 0 = not drawn.
    pub radius: f32,
    /// Colony index for a nest, `MOUND_FOOD` for a food pile.
    pub kind: u32,
}

const _: () = assert!(size_of::<Mound>() == 16);

/// `Mound::kind` of a food pile.
pub const MOUND_FOOD: u32 = 0xff;
/// Mound table length: nests of colonies `0..MAX_COLONIES`, then
/// `MAX_FOOD_PILES` food piles (fixed, so the GPU backend can write it).
pub const MOUND_COUNT: usize = antsim::MAX_COLONIES + antsim::MAX_FOOD_PILES;

/// Device and queue for backend work.
pub struct GpuCtx<'a> {
    pub device: &'a wgpu::Device,
    pub queue: &'a wgpu::Queue,
    /// GPU timestamp timer (if the adapter offers `timestamp-query`).
    pub timer: Option<&'a crate::timing::GpuTimer>,
}

/// The buffers the renderer reads. Stable for the backend's lifetime.
pub struct SceneBuffers<'a> {
    /// `array<Ant>` with `capacity` slots (`antsim::Ant` layout).
    pub ants: &'a wgpu::Buffer,
    /// `array<Mound>` with `MOUND_COUNT` entries.
    pub mounds: &'a wgpu::Buffer,
    /// `array<f32>`, `antsim::Field` layout (all `CHANNELS` planes).
    pub field: &'a wgpu::Buffer,
}

/// Static description of the simulated world (changes only with a new scenario).
#[derive(Clone, Copy, Debug)]
pub struct WorldInfo {
    pub half: f32,
    pub capacity: u32,
    pub colonies: u32,
    pub field: antsim::FieldLayout,
}

/// Counters for the status line (cheap; may lag behind on the GPU backend).
#[derive(Clone, Copy, Debug, Default)]
pub struct SimStats {
    pub population: u32,
    pub on_surface: u32,
    pub carrying: u32,
    pub delivered: u64,
    pub food_remaining: u64,
    pub steps: u32,
    /// Last overlap measurement (`request_overlap`), same statistic as
    /// `antsim::measure_contacts`.
    pub overlap: Option<antsim::ContactStats>,
}

pub trait SimBackend {
    fn name(&self) -> &'static str;
    fn world(&self) -> WorldInfo;
    /// The authored scenario as edited so far (T1: owned by the CPU).
    fn scenario(&self) -> &antsim::Scenario;
    /// Food pile slots (`antsim::food`): authored amounts and centres exact,
    /// remaining amounts as recent as the backend knows them (GPU: newest
    /// readback plus the edits issued after it).
    fn piles(&self) -> Vec<antsim::sim::FoodPile>;
    /// Apply food edits in order, before the next step (GPU: queued for the
    /// next submission, applied even while paused).
    fn edit_piles(&mut self, edits: &[(usize, antsim::PileEdit)]);
    /// Change the behaviour parameters (live, from the next step).
    fn set_params(&mut self, params: antsim::Params);
    fn buffers(&self) -> SceneBuffers<'_>;
    /// Advance `steps` fixed steps of `antsim::SIM_DT`.
    fn step(&mut self, gpu: &GpuCtx, steps: u32);
    /// Make the buffers ready for this frame's render (CPU: upload).
    /// `field` = the pheromone overlay is shown this frame.
    fn prepare(&mut self, gpu: &GpuCtx, field: bool);
    fn stats(&self) -> SimStats;
    /// Measure the overlap statistic after the next step (it shows up in
    /// `stats().overlap` once it is back).
    fn request_overlap(&mut self) {}
    /// CPU time of the last step in ms (CPU backend), for the status line.
    fn last_step_ms(&self) -> Option<f64> {
        None
    }
}

/// Create a storage buffer the renderer reads and the backend writes.
pub(crate) fn storage_buffer(device: &wgpu::Device, label: &str, size: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        // Bindings of `array<T>` need at least one element (spike LESSONS).
        size: size.max(16),
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}
