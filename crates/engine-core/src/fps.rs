//! Rolling FPS / frame-time counter with plot history.

use std::collections::VecDeque;

/// Tracks frame timing over a rolling window and keeps a small history for
/// plotting.
pub struct FpsCounter {
    /// (timestamp_ms, delta_ms) pairs. Timestamps are monotonically increasing
    /// relative to the first recorded frame.
    samples: VecDeque<(f32, f32)>,
    /// Current time in milliseconds (sum of all recorded deltas).
    current_time_ms: f32,
    /// Window length in seconds.
    window_seconds: f32,
    /// Frame-time history for graph plotting, oldest first.
    plot_data: Vec<f32>,
    /// Maximum number of samples kept in `plot_data`.
    plot_capacity: usize,
}

impl FpsCounter {
    /// Create a counter with the given rolling-window length and plot capacity.
    pub fn new(window_seconds: f32, plot_capacity: usize) -> Self {
        Self {
            samples: VecDeque::new(),
            current_time_ms: 0.0,
            window_seconds,
            plot_data: Vec::with_capacity(plot_capacity),
            plot_capacity,
        }
    }

    /// Record a new frame delta in milliseconds.
    pub fn record(&mut self, delta_ms: f32) {
        self.current_time_ms += delta_ms;
        self.samples.push_back((self.current_time_ms, delta_ms));

        let cutoff = self.current_time_ms - self.window_seconds * 1000.0;
        while let Some(&(t, _)) = self.samples.front() {
            if t < cutoff {
                self.samples.pop_front();
            } else {
                break;
            }
        }

        self.plot_data.push(delta_ms);
        if self.plot_data.len() > self.plot_capacity {
            self.plot_data.remove(0);
        }
    }

    /// Average frames per second over the rolling window.
    pub fn fps(&self) -> f32 {
        if self.samples.is_empty() {
            return 0.0;
        }
        let total_ms: f32 = self.samples.iter().map(|&(_, d)| d).sum();
        let avg_ms = total_ms / self.samples.len() as f32;
        if avg_ms > 0.0 { 1000.0 / avg_ms } else { 0.0 }
    }

    /// Average frame time in milliseconds over the rolling window.
    pub fn avg_ms(&self) -> f32 {
        if self.samples.is_empty() {
            return 0.0;
        }
        let total_ms: f32 = self.samples.iter().map(|&(_, d)| d).sum();
        total_ms / self.samples.len() as f32
    }

    /// Frame-time history suitable for a line plot.
    pub fn plot_data(&self) -> &[f32] {
        &self.plot_data
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fps_zero_with_no_samples() {
        let counter = FpsCounter::new(1.0, 128);
        assert!((counter.fps()).abs() < f32::EPSILON);
        assert!((counter.avg_ms()).abs() < f32::EPSILON);
        assert!(counter.plot_data().is_empty());
    }

    #[test]
    fn test_fps_single_frame() {
        let mut counter = FpsCounter::new(1.0, 128);
        counter.record(16.6667);
        assert!((counter.fps() - 60.0).abs() < 0.1);
        assert!((counter.avg_ms() - 16.6667).abs() < 0.01);
    }

    #[test]
    fn test_fps_rolling_average() {
        let mut counter = FpsCounter::new(1.0, 128);
        for _ in 0..60 {
            counter.record(16.6667);
        }
        assert!((counter.fps() - 60.0).abs() < 0.1);
        assert!((counter.avg_ms() - 16.6667).abs() < 0.01);
    }

    #[test]
    fn test_window_pruning() {
        let mut counter = FpsCounter::new(0.5, 128);
        // 100 frames at 20ms = 2.0 seconds; the last 0.5s keeps the samples
        // with timestamps in [1500, 2000], which is 26 frames.
        for _ in 0..100 {
            counter.record(20.0);
        }
        assert_eq!(counter.samples.len(), 26);
        assert!((counter.avg_ms() - 20.0).abs() < f32::EPSILON);
    }

    #[test]
    fn test_plot_data_capped() {
        let mut counter = FpsCounter::new(1.0, 4);
        for i in 1..=10 {
            counter.record(i as f32);
        }
        assert_eq!(counter.plot_data().len(), 4);
        assert_eq!(counter.plot_data(), &[7.0, 8.0, 9.0, 10.0]);
    }

    #[test]
    fn test_fps_unstable() {
        let mut counter = FpsCounter::new(1.0, 128);
        // Alternate 10ms and 30ms; average is 20ms => 50 FPS.
        for _ in 0..100 {
            counter.record(10.0);
            counter.record(30.0);
        }
        assert!((counter.fps() - 50.0).abs() < 2.0);
        assert!((counter.avg_ms() - 20.0).abs() < 1.0);
    }

    #[test]
    fn test_plot_data_returns_history() {
        let mut counter = FpsCounter::new(1.0, 128);
        counter.record(10.0);
        counter.record(20.0);
        counter.record(30.0);
        assert_eq!(counter.plot_data(), &[10.0, 20.0, 30.0]);
    }
}
