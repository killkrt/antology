//! Rolling frame-interval statistics for the status line. "Holds 60 fps" is
//! judged by the mean interval and the fraction of intervals > 25 ms, never by
//! p95 (`PRODUCT.md` §2, `docs/spike/LESSONS.md` L9).

use std::collections::VecDeque;

/// An interval longer than this counts as a dropped frame.
pub const DROPPED_MS: f64 = 25.0;

pub struct FrameStats {
    window_ms: f64,
    /// (timestamp ms, interval ms) of each frame in the window.
    samples: VecDeque<(f64, f64)>,
    last_ms: Option<f64>,
}

impl FrameStats {
    pub fn new(window_ms: f64) -> Self {
        Self { window_ms, samples: VecDeque::new(), last_ms: None }
    }

    /// Record a frame presented at `now_ms`.
    pub fn frame(&mut self, now_ms: f64) {
        if let Some(last) = self.last_ms {
            self.samples.push_back((now_ms, now_ms - last));
        }
        self.last_ms = Some(now_ms);
        while self.samples.front().is_some_and(|&(t, _)| now_ms - t > self.window_ms) {
            self.samples.pop_front();
        }
    }

    /// Forget the previous frame (after a pause in rendering, e.g. a hidden
    /// tab) so the gap is not counted as an interval.
    pub fn break_sequence(&mut self) {
        self.last_ms = None;
    }

    pub fn mean_ms(&self) -> Option<f64> {
        (!self.samples.is_empty())
            .then(|| self.samples.iter().map(|&(_, d)| d).sum::<f64>() / self.samples.len() as f64)
    }

    pub fn fps(&self) -> Option<f64> {
        self.mean_ms().filter(|&m| m > 0.0).map(|m| 1000.0 / m)
    }

    /// Fraction (0..=1) of intervals longer than `DROPPED_MS`.
    pub fn dropped_fraction(&self) -> f64 {
        if self.samples.is_empty() {
            return 0.0;
        }
        self.samples.iter().filter(|&&(_, d)| d > DROPPED_MS).count() as f64 / self.samples.len() as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steady_60_hz() {
        let mut s = FrameStats::new(1000.0);
        for i in 0..120 {
            s.frame(i as f64 * 1000.0 / 60.0);
        }
        assert!((s.fps().unwrap() - 60.0).abs() < 1e-6);
        assert_eq!(s.dropped_fraction(), 0.0);
        // Only the last second is kept.
        assert!(s.samples.len() <= 61);
    }

    #[test]
    fn dropped_frames_and_breaks() {
        let mut s = FrameStats::new(10_000.0);
        s.frame(0.0);
        s.frame(16.0);
        s.frame(50.0); // 34 ms: dropped
        s.frame(66.0);
        assert!((s.dropped_fraction() - 1.0 / 3.0).abs() < 1e-9);
        s.break_sequence();
        s.frame(5000.0); // gap not counted
        assert_eq!(s.samples.len(), 3);
        assert!(FrameStats::new(1000.0).fps().is_none());
    }
}
