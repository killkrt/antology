//! GPU pass timings through timestamp queries (when the adapter offers
//! `timestamp-query`), read back through a non-blocking pool. Two pairs of
//! slots: the simulation compute pass of the frame (all steps of the frame in
//! one pass, `backend::gpu`) and the scene render pass.
//!
//! Caveats (spike `LESSONS.md` L7 / L9): durations are inflated when the GPU
//! is lightly loaded (Apple DVFS), and Chrome quantises timestamps (100 µs by
//! default). Compare means over many frames; time GPU work headless with
//! back-to-back submissions (`--gpubench`).

use std::cell::Cell;

use crate::readback::ReadbackPool;

const QUERIES: u32 = 4;
const BYTES: u64 = QUERIES as u64 * 8;
const POOL: usize = 4;
/// Sample tag bit: the simulation pass was written in that frame.
const TAG_SIM: u64 = 1;

/// One frame's GPU durations (ms).
#[derive(Clone, Copy, Debug)]
pub struct GpuTimes {
    /// `None` when no simulation step ran that frame (paused).
    pub sim_ms: Option<f64>,
    pub render_ms: f64,
}

pub struct GpuTimer {
    query_set: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    pool: ReadbackPool,
    period_ns: f64,
    sim_written: Cell<bool>,
}

impl GpuTimer {
    /// `None` if the device lacks `TIMESTAMP_QUERY`.
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Option<Self> {
        if !device.features().contains(wgpu::Features::TIMESTAMP_QUERY) {
            return None;
        }
        let query_set = device.create_query_set(&wgpu::QuerySetDescriptor {
            label: Some("pass timestamps"),
            ty: wgpu::QueryType::Timestamp,
            count: QUERIES,
        });
        let resolve = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("timestamp resolve"),
            size: BYTES,
            usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        Some(Self {
            query_set,
            resolve,
            pool: ReadbackPool::new(device, "timestamp readback", BYTES, POOL),
            period_ns: queue.get_timestamp_period() as f64,
            sim_written: Cell::new(false),
        })
    }

    /// Timestamp writes for the frame's simulation compute pass.
    pub fn sim_writes(&self) -> wgpu::ComputePassTimestampWrites<'_> {
        self.sim_written.set(true);
        wgpu::ComputePassTimestampWrites {
            query_set: &self.query_set,
            beginning_of_pass_write_index: Some(0),
            end_of_pass_write_index: Some(1),
        }
    }

    /// Timestamp writes for the scene render pass.
    pub fn render_writes(&self) -> wgpu::RenderPassTimestampWrites<'_> {
        wgpu::RenderPassTimestampWrites {
            query_set: &self.query_set,
            beginning_of_pass_write_index: Some(2),
            end_of_pass_write_index: Some(3),
        }
    }

    /// Resolve this frame's queries (call after the render pass, in the
    /// frame's last encoder) and copy them into a free readback slot.
    pub fn resolve(&self, encoder: &mut wgpu::CommandEncoder) {
        encoder.resolve_query_set(&self.query_set, 0..QUERIES, &self.resolve, 0);
        let tag = if self.sim_written.replace(false) { TAG_SIM } else { 0 };
        self.pool.encode_copy(encoder, &self.resolve, tag);
    }

    pub fn after_submit(&self) {
        self.pool.after_submit();
    }

    /// The newest finished sample, if any.
    pub fn poll(&self) -> Option<GpuTimes> {
        let (tag, bytes) = self.pool.take_latest()?;
        let t = |k: usize| u64::from_le_bytes(bytes[k * 8..k * 8 + 8].try_into().expect("8 bytes"));
        let ms = |a: usize, b: usize| t(b).saturating_sub(t(a)) as f64 * self.period_ns / 1e6;
        Some(GpuTimes { sim_ms: (tag & TAG_SIM != 0).then(|| ms(0, 1)), render_ms: ms(2, 3) })
    }
}
