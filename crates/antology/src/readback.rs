//! Non-blocking GPU → CPU readback pool (spike `gpu_sim.rs` / `gpu_timer.rs`
//! pattern). Browsers take 12–18 ms to map a buffer (spike `LESSONS.md` L24),
//! so nothing in the frame loop waits for one: each frame may copy a small
//! buffer into a free slot (`encode_copy`), the slot is mapped after the
//! submission (`after_submit`), and the newest finished copy is picked up a
//! few frames later (`take_latest`). If every slot is still in flight the copy
//! is skipped.
//!
//! Native: map callbacks only run inside `device.poll`; the app polls
//! (non-blocking) once per frame. Web: they run on their own.

use std::cell::Cell;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

const IDLE: u8 = 0;
const COPY_ENCODED: u8 = 1;
const IN_FLIGHT: u8 = 2;
const MAPPED: u8 = 3;

struct Slot {
    buf: wgpu::Buffer,
    state: Arc<AtomicU8>,
    /// Caller's tag of the data in the slot (e.g. the step number).
    tag: Cell<u64>,
}

pub struct ReadbackPool {
    slots: Vec<Slot>,
    size: u64,
}

impl ReadbackPool {
    pub fn new(device: &wgpu::Device, label: &str, size: u64, count: usize) -> Self {
        let slots = (0..count)
            .map(|_| Slot {
                buf: device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some(label),
                    size,
                    usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }),
                state: Arc::new(AtomicU8::new(IDLE)),
                tag: Cell::new(0),
            })
            .collect();
        Self { slots, size }
    }

    /// Copy `size` bytes of `src` (from offset 0) into a free slot. Returns
    /// `false` (and encodes nothing) if every slot is busy.
    pub fn encode_copy(&self, encoder: &mut wgpu::CommandEncoder, src: &wgpu::Buffer, tag: u64) -> bool {
        let Some(s) = self.slots.iter().find(|s| s.state.load(Ordering::Acquire) == IDLE) else { return false };
        encoder.copy_buffer_to_buffer(src, 0, &s.buf, 0, self.size);
        s.tag.set(tag);
        s.state.store(COPY_ENCODED, Ordering::Release);
        true
    }

    /// Start mapping the slots whose copy was just submitted.
    pub fn after_submit(&self) {
        for s in &self.slots {
            if s.state.load(Ordering::Acquire) == COPY_ENCODED {
                s.state.store(IN_FLIGHT, Ordering::Release);
                let state = s.state.clone();
                s.buf.map_async(wgpu::MapMode::Read, .., move |r| {
                    state.store(if r.is_ok() { MAPPED } else { IDLE }, Ordering::Release);
                });
            }
        }
    }

    /// The newest mapped copy (tag, bytes), if any; every mapped slot is
    /// released.
    pub fn take_latest(&self) -> Option<(u64, Vec<u8>)> {
        let mut best: Option<(u64, Vec<u8>)> = None;
        for s in &self.slots {
            if s.state.load(Ordering::Acquire) != MAPPED {
                continue;
            }
            let tag = s.tag.get();
            if best.as_ref().is_none_or(|(t, _)| tag >= *t)
                && let Ok(view) = s.buf.get_mapped_range(..)
            {
                best = Some((tag, view.to_vec()));
            }
            s.buf.unmap();
            s.state.store(IDLE, Ordering::Release);
        }
        best
    }
}
