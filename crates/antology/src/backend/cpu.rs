//! CPU backend: `antsim::Sim` steps on the CPU, its state is uploaded to the
//! renderer's buffers every frame (ants, mounds; the field only while the
//! overlay is shown, and only the channels of existing colonies).

use antsim::field::field_as_bytes;
use antsim::{CHANNELS_PER_COLONY, Scenario, Sim, ants_as_bytes};

use super::{GpuCtx, MOUND_COUNT, MOUND_FOOD, Mound, SceneBuffers, SimBackend, SimStats, WorldInfo, storage_buffer};
use crate::platform;

pub struct CpuBackend {
    sim: Sim,
    ants: wgpu::Buffer,
    mounds: wgpu::Buffer,
    field: wgpu::Buffer,
    last_step_ms: Option<f64>,
    overlap_requested: bool,
    overlap: Option<antsim::ContactStats>,
}

impl CpuBackend {
    pub fn new(device: &wgpu::Device, scenario: Scenario) -> Result<Self, String> {
        let capacity = scenario.total_population().max(1) as usize;
        let sim = Sim::new(scenario, capacity)?;
        let ants = storage_buffer(device, "ants (cpu)", size_of_val(sim.ants()) as u64);
        let mounds = storage_buffer(device, "mounds (cpu)", (MOUND_COUNT * size_of::<Mound>()) as u64);
        let field = storage_buffer(device, "field (cpu)", size_of_val(sim.field().values()) as u64);
        Ok(Self { sim, ants, mounds, field, last_step_ms: None, overlap_requested: false, overlap: None })
    }

    fn mound_table(&self) -> [Mound; MOUND_COUNT] {
        let mut t = [Mound::default(); MOUND_COUNT];
        for (c, m) in t.iter_mut().enumerate().take(self.sim.scenario().colonies.len()) {
            let n = self.sim.nest(c);
            *m = Mound { center: [n.x, n.y], radius: n.r, kind: c as u32 };
        }
        for (i, f) in self.sim.food().iter().enumerate() {
            let c = f.circle();
            t[antsim::MAX_COLONIES + i] = Mound { center: [c.x, c.y], radius: c.r, kind: MOUND_FOOD };
        }
        t
    }
}

impl SimBackend for CpuBackend {
    fn name(&self) -> &'static str {
        "cpu"
    }

    fn world(&self) -> WorldInfo {
        WorldInfo {
            half: self.sim.scenario().half,
            capacity: self.sim.ants().len() as u32,
            colonies: self.sim.scenario().colonies.len() as u32,
            field: self.sim.field().layout,
        }
    }

    fn scenario(&self) -> &Scenario {
        self.sim.scenario()
    }

    fn piles(&self) -> Vec<antsim::sim::FoodPile> {
        self.sim.food().to_vec()
    }

    fn edit_piles(&mut self, edits: &[(usize, antsim::PileEdit)]) {
        for &(k, e) in edits {
            self.sim.edit_pile(k, e);
        }
    }

    fn set_params(&mut self, params: antsim::Params) {
        self.sim.set_params(params);
    }

    fn buffers(&self) -> SceneBuffers<'_> {
        SceneBuffers { ants: &self.ants, mounds: &self.mounds, field: &self.field }
    }

    fn step(&mut self, _gpu: &GpuCtx, steps: u32) {
        if steps == 0 {
            return;
        }
        let t0 = platform::now_ms();
        for _ in 0..steps {
            self.sim.step(&|| 0.0);
        }
        self.last_step_ms = Some((platform::now_ms() - t0) / steps as f64);
        if std::mem::take(&mut self.overlap_requested) {
            self.overlap = Some(self.sim.contact_stats());
        }
    }

    fn prepare(&mut self, gpu: &GpuCtx, field: bool) {
        gpu.queue.write_buffer(&self.ants, 0, ants_as_bytes(self.sim.ants()));
        gpu.queue.write_buffer(&self.mounds, 0, bytemuck::cast_slice(&self.mound_table()));
        if field {
            // Channel-major planes: the channels of colonies 0..n are a prefix.
            let f = self.sim.field();
            let n = f.layout.cells() * CHANNELS_PER_COLONY * self.sim.scenario().colonies.len();
            gpu.queue.write_buffer(&self.field, 0, field_as_bytes(&f.values()[..n]));
        }
    }

    fn stats(&self) -> SimStats {
        let mut s = SimStats {
            delivered: self.sim.delivered_total(),
            food_remaining: self.sim.food_remaining(),
            steps: self.sim.steps(),
            overlap: self.overlap,
            ..Default::default()
        };
        for a in self.sim.ants().iter().filter(|a| a.alive()) {
            s.population += 1;
            s.on_surface += a.on_surface() as u32;
            s.carrying += a.carrying() as u32;
        }
        s
    }

    fn request_overlap(&mut self) {
        self.overlap_requested = true;
    }

    fn last_step_ms(&self) -> Option<f64> {
        self.last_step_ms
    }
}
