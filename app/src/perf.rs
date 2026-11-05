//! Measuring the window (spec §9): frame times, hitches, redraws and CPU.
//! `MUSIC_PERF=1` shows them at the top left (and keeps drawing, to measure);
//! `--seconds N` quits after N seconds and prints them.

use std::time::{Duration, Instant};

/// Every frame since the start.
pub struct Stats {
    started: Instant,
    last: Option<Instant>,
    /// Each frame's time since the one before, in ms.
    times: Vec<f64>,
    /// When each frame was drawn.
    stamps: Vec<Instant>,
    cpu_at_start: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Summary {
    pub frames: usize,
    pub fps: f64,
    pub median_ms: f64,
    pub worst_ms: f64,
    /// Frames over 1.5 times the median: a visible hitch each.
    pub hitches: usize,
    /// Frames per second of the whole run, idle time included: 0 when nothing redraws.
    pub redraws_per_s: f64,
    /// The same over the run's second half, after start-up has settled.
    pub late_redraws_per_s: f64,
    /// Of one core, as `top` counts it (Linux only).
    pub cpu: Option<f64>,
}

impl Stats {
    pub fn new(started: Instant) -> Stats {
        Stats { started, last: None, times: Vec::new(), stamps: Vec::new(), cpu_at_start: cpu_seconds() }
    }

    /// A frame was drawn at `at`.
    pub fn frame(&mut self, at: Instant) {
        self.stamps.push(at);
        if let Some(last) = self.last.replace(at) {
            self.times.push(at.duration_since(last).as_secs_f64() * 1000.0);
        }
    }

    pub fn summary(&self, now: Instant) -> Summary {
        let mut times = self.times.clone();
        times.sort_by(f64::total_cmp);
        let total: f64 = times.iter().sum();
        let median_ms = times.get(times.len() / 2).copied().unwrap_or(0.0);
        let elapsed = now.duration_since(self.started).as_secs_f64();
        let drawn = times.len() + usize::from(self.last.is_some());
        let cpu = match (self.cpu_at_start, cpu_seconds()) {
            (Some(start), Some(end)) if elapsed > 0.0 => Some((end - start) / elapsed * 100.0),
            _ => None,
        };
        Summary {
            frames: times.len(),
            fps: if total > 0.0 { times.len() as f64 * 1000.0 / total } else { 0.0 },
            median_ms,
            worst_ms: times.last().copied().unwrap_or(0.0),
            hitches: times.iter().filter(|&&ms| ms > 1.5 * median_ms).count(),
            redraws_per_s: if elapsed > 0.0 { drawn as f64 / elapsed } else { 0.0 },
            late_redraws_per_s: {
                let half = Duration::from_secs_f64(elapsed / 2.0);
                let late = self.stamps.iter().filter(|&&at| at >= self.started + half).count();
                if elapsed > 0.0 { late as f64 / (elapsed / 2.0) } else { 0.0 }
            },
            cpu,
        }
    }
}

impl std::fmt::Display for Summary {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(
            f,
            "frames {} fps {:.1} median {:.1} ms worst {:.1} ms hitches {} redraws/s {:.2} (second half {:.2})",
            self.frames, self.fps, self.median_ms, self.worst_ms, self.hitches, self.redraws_per_s, self.late_redraws_per_s
        )?;
        match self.cpu {
            Some(cpu) => write!(f, " cpu {cpu:.1}%"),
            None => Ok(()),
        }
    }
}

/// Whether `MUSIC_PERF=1` asks for the numbers on screen.
pub fn overlay_on() -> bool {
    std::env::var("MUSIC_PERF").is_ok_and(|v| v == "1")
}

/// utime + stime of this process, in seconds.
#[cfg(target_os = "linux")]
fn cpu_seconds() -> Option<f64> {
    let stat = std::fs::read_to_string("/proc/self/stat").ok()?;
    let (_, rest) = stat.rsplit_once(')')?;
    let fields: Vec<&str> = rest.split_whitespace().collect();
    let ticks = |i: usize| fields.get(i).and_then(|v| v.parse::<f64>().ok());
    Some((ticks(11)? + ticks(12)?) / 100.0)
}

#[cfg(not(target_os = "linux"))]
fn cpu_seconds() -> Option<f64> {
    None
}

/// Quit the app after `seconds` (measuring): one wake-up at the end, nothing before it.
pub fn quit_after(ctx: &eframe::egui::Context, seconds: u64) {
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(seconds));
        ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Close);
        ctx.request_repaint();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_counts_frames_and_hitches() {
        let start = Instant::now();
        let mut stats = Stats::new(start);
        let mut at = start;
        stats.frame(at);
        for _ in 0..20 {
            at += Duration::from_millis(7);
            stats.frame(at);
        }
        at += Duration::from_millis(20);
        stats.frame(at);
        let s = stats.summary(at);
        assert_eq!(s.frames, 21);
        assert!((s.median_ms - 7.0).abs() < 0.01, "{s:?}");
        assert!((s.worst_ms - 20.0).abs() < 0.01, "{s:?}");
        assert_eq!(s.hitches, 1);
    }

    #[test]
    fn late_redraws_leave_out_the_start() {
        let start = Instant::now();
        let mut stats = Stats::new(start);
        // A busy start (50 frames in the first second), then quiet until 10 s.
        for i in 0..50 {
            stats.frame(start + Duration::from_millis(i * 20));
        }
        stats.frame(start + Duration::from_secs(8));
        let s = stats.summary(start + Duration::from_secs(10));
        assert!(s.redraws_per_s > 5.0, "{s:?}");
        assert!(s.late_redraws_per_s < 0.5, "only one frame in the second half: {s:?}");
        // A busy second half counts: 100 frames from 6 s to 8 s.
        for i in 0..100 {
            stats.frame(start + Duration::from_secs(6) + Duration::from_millis(i * 20));
        }
        let busy = stats.summary(start + Duration::from_secs(10));
        assert!(busy.late_redraws_per_s > 15.0, "{busy:?}");
    }

    #[test]
    fn idle_has_no_redraws() {
        let start = Instant::now();
        let mut stats = Stats::new(start);
        stats.frame(start);
        stats.frame(start + Duration::from_secs(10));
        assert!(stats.summary(start + Duration::from_secs(10)).redraws_per_s < 0.5);
    }
}

/// After 3 seconds, save a screenshot to `path` and quit (`--shot`).
pub fn shoot_later(ctx: &eframe::egui::Context, path: std::path::PathBuf) {
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(3));
        let quit = ctx.clone();
        ctx.request_screenshot(move |image| {
            let [w, h] = image.size;
            let pixels: Vec<u8> = image.pixels.iter().flat_map(|p| p.to_array()).collect();
            if let Some(buffer) = image::RgbaImage::from_raw(w as u32, h as u32, pixels) {
                let _ = buffer.save(&path);
            }
            quit.send_viewport_cmd(eframe::egui::ViewportCommand::Close);
            quit.request_repaint();
        });
        ctx.request_repaint();
    });
}
