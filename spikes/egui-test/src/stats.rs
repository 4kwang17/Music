//! Frame times and this process's CPU, over a rolling window.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

const WINDOW: Duration = Duration::from_secs(5);

pub struct Stats {
    last: Option<Instant>,
    frames: VecDeque<(Instant, f32)>,
    cpu_at: (Instant, f64),
    cpu: f32,
}

pub struct Summary {
    pub fps: f32,
    pub median_ms: f32,
    pub worst_ms: f32,
    /// Frames that took over 1.5 times the usual frame (the screen's refresh): a visible hitch each.
    pub dropped: usize,
    /// Of one core, as `top` counts it (all of this process's threads).
    pub cpu: f32,
}

impl Stats {
    pub fn new() -> Stats {
        Stats { last: None, frames: VecDeque::new(), cpu_at: (Instant::now(), cpu_seconds()), cpu: 0.0 }
    }

    pub fn frame(&mut self) {
        let now = Instant::now();
        if let Some(last) = self.last.replace(now) {
            self.frames.push_back((now, (now - last).as_secs_f32() * 1000.0));
        }
        while self.frames.front().is_some_and(|(at, _)| now - *at > WINDOW) {
            self.frames.pop_front();
        }
        let elapsed = (now - self.cpu_at.0).as_secs_f64();
        if elapsed >= 1.0 {
            let used = cpu_seconds();
            self.cpu = ((used - self.cpu_at.1) / elapsed * 100.0) as f32;
            self.cpu_at = (now, used);
        }
    }

    pub fn summary(&self) -> Summary {
        let mut times: Vec<f32> = self.frames.iter().map(|(_, ms)| *ms).collect();
        times.sort_by(f32::total_cmp);
        let total: f32 = times.iter().sum();
        let median_ms = times.get(times.len() / 2).copied().unwrap_or(0.0);
        Summary {
            fps: if total > 0.0 { times.len() as f32 * 1000.0 / total } else { 0.0 },
            median_ms,
            worst_ms: times.last().copied().unwrap_or(0.0),
            dropped: times.iter().filter(|&&ms| ms > 1.5 * median_ms).count(),
            cpu: self.cpu,
        }
    }
}

/// utime + stime of this process, in seconds.
fn cpu_seconds() -> f64 {
    let Ok(stat) = std::fs::read_to_string("/proc/self/stat") else { return 0.0 };
    let Some((_, rest)) = stat.rsplit_once(')') else { return 0.0 };
    let fields: Vec<&str> = rest.split_whitespace().collect();
    let ticks = |i: usize| fields.get(i).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
    (ticks(11) + ticks(12)) / 100.0
}
