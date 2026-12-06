//! Fixed-length measurement run (`measure=S`, T11): after a warm-up, frame
//! intervals and GPU pass timings are accumulated for S seconds and turned
//! into one `MEASURE` result line. With `report=PORT` (web) the line is sent
//! to a local listener (`tools/result_listener.py`) and the app halts, so
//! browser batches (`tools/browser_batch.sh`) run unattended.
//!
//! "Holds 60 fps" = mean interval and fraction of intervals > 25 ms, never p95
//! (`docs/spike/LESSONS.md` L9).

use crate::frame_stats::DROPPED_MS;
use crate::timing::GpuTimes;

/// Frames in the first seconds (start-up, shader compilation, first trails)
/// are not counted.
pub const WARMUP_MS: f64 = 3000.0;

#[derive(Default)]
struct Mean {
    sum: f64,
    n: u64,
}

impl Mean {
    fn add(&mut self, v: f64) {
        self.sum += v;
        self.n += 1;
    }

    fn get(&self) -> Option<f64> {
        (self.n > 0).then(|| self.sum / self.n as f64)
    }
}

pub struct Measurement {
    seconds: f64,
    created_ms: f64,
    start_ms: Option<f64>,
    elapsed_ms: f64,
    intervals: Mean,
    dropped: u64,
    max_ms: f64,
    gpu_sim: Mean,
    gpu_render: Mean,
    steps: u64,
}

impl Measurement {
    pub fn new(seconds: f64, now_ms: f64) -> Self {
        Self {
            seconds,
            created_ms: now_ms,
            start_ms: None,
            elapsed_ms: 0.0,
            intervals: Mean::default(),
            dropped: 0,
            max_ms: 0.0,
            gpu_sim: Mean::default(),
            gpu_render: Mean::default(),
            steps: 0,
        }
    }

    /// Record a presented frame. `interval_ms` = time since the previous
    /// frame (`None` after a pause gap), `gpu` = a new GPU timing sample if
    /// one came back this frame, `steps` = simulation steps run this frame.
    /// Returns `true` once the run is complete.
    pub fn frame(&mut self, now_ms: f64, interval_ms: Option<f64>, gpu: Option<GpuTimes>, steps: u32) -> bool {
        if now_ms - self.created_ms < WARMUP_MS {
            return false;
        }
        let start = *self.start_ms.get_or_insert(now_ms);
        if let Some(d) = interval_ms.filter(|_| now_ms > start) {
            self.intervals.add(d);
            self.dropped += (d > DROPPED_MS) as u64;
            self.max_ms = self.max_ms.max(d);
            self.steps += steps as u64;
        }
        if let Some(g) = gpu {
            if let Some(s) = g.sim_ms {
                self.gpu_sim.add(s);
            }
            self.gpu_render.add(g.render_ms);
        }
        self.elapsed_ms = now_ms - start;
        self.elapsed_ms >= self.seconds * 1000.0
    }

    pub fn progress(&self) -> f64 {
        (self.elapsed_ms / (self.seconds * 1000.0)).clamp(0.0, 1.0)
    }

    /// The result fields (without the context: backend, canvas, browser).
    pub fn summary(&self) -> String {
        let mean = self.intervals.get().unwrap_or(f64::NAN);
        let opt = |v: Option<f64>| v.map_or("n/a".to_string(), |v| format!("{v:.3}"));
        format!(
            "seconds={:.1} frames={} fps={:.2} mean_ms={mean:.2} dropped={:.2}% max_ms={:.1} steps_per_frame={:.2} gpu_sim_ms={} gpu_render_ms={} gpu_samples={}",
            self.elapsed_ms / 1000.0,
            self.intervals.n,
            1000.0 / mean,
            100.0 * self.dropped as f64 / self.intervals.n.max(1) as f64,
            self.max_ms,
            self.steps as f64 / self.intervals.n.max(1) as f64,
            opt(self.gpu_sim.get()),
            opt(self.gpu_render.get()),
            self.gpu_render.n,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warmup_then_window() {
        let mut m = Measurement::new(1.0, 0.0);
        let mut t = 0.0;
        let mut done = false;
        while !done {
            t += 1000.0 / 60.0;
            let gpu = GpuTimes { sim_ms: Some(1.0), render_ms: 2.0 };
            done = m.frame(t, Some(1000.0 / 60.0), Some(gpu), 1);
            assert!(t < WARMUP_MS + 1200.0);
        }
        assert!((m.intervals.get().unwrap() - 1000.0 / 60.0).abs() < 1e-9);
        assert!((59..=61).contains(&m.intervals.n), "{}", m.intervals.n);
        assert_eq!(m.dropped, 0);
        assert!(m.summary().contains("gpu_sim_ms=1.000"));
    }
}
