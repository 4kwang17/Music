//! Why frames come late: what each frame did, and for each hitch (a frame over
//! 1.5× the median, the stats' rule) the likely cause, printed a few frames
//! later once the GPU's timing for those frames is back.

use std::collections::VecDeque;

/// What one frame did.
#[derive(Clone, Copy, Default)]
pub struct Note {
    pub n: u64,
    /// Since the frame before: what the eye sees.
    pub interval_ms: f32,
    /// CPU time spent building this frame (egui layout, our logic).
    pub ui_ms: f32,
    /// eframe's own count for the frame before: layout, tessellation and painting, without the wait for vsync.
    pub prev_cpu_ms: f32,
    /// A new lyric line started.
    pub new_line: bool,
    /// egui's font atlas grew (new glyphs rasterised and uploaded).
    pub atlas: bool,
    /// Our own textures or buffers were (re)made.
    pub upload: bool,
    pub median_ms: f32,
}

impl Note {
    pub fn hitch(&self) -> bool {
        self.median_ms > 0.0 && self.interval_ms > 1.5 * self.median_ms
    }
}

pub const CAUSES: [&str; 6] = ["glyphs", "new line", "cpu", "gpu", "upload", "none (compositor)"];

pub struct Trace {
    notes: VecDeque<Note>,
    /// Hitches per cause, counted after the first seconds.
    pub counts: [u32; 6],
    pub counting: bool,
}

impl Trace {
    pub fn new() -> Trace {
        Trace { notes: VecDeque::new(), counts: [0; 6], counting: false }
    }

    /// Record this frame; look at the frame three back (its GPU time is in by now).
    pub fn push(&mut self, note: Note, gpu_ms: impl Fn(u64) -> Option<f32>) {
        self.notes.push_back(note);
        while self.notes.len() > 8 {
            self.notes.pop_front();
        }
        let len = self.notes.len();
        if len < 6 {
            return;
        }
        let at = len - 4;
        let hitch = self.notes[at];
        if !hitch.hitch() {
            return;
        }
        let around = [self.notes[at - 2], self.notes[at - 1], hitch];
        let prev = self.notes[at - 1];
        let gpu_prev = gpu_ms(prev.n).unwrap_or(0.0);
        let cause = if around.iter().any(|n| n.atlas) {
            0
        } else if around.iter().any(|n| n.new_line) {
            1
        } else if prev.ui_ms > 0.5 * hitch.median_ms || hitch.prev_cpu_ms > 0.5 * hitch.median_ms {
            2
        } else if gpu_prev > 0.5 * hitch.median_ms {
            3
        } else if around.iter().any(|n| n.upload) {
            4
        } else {
            5
        };
        if self.counting {
            self.counts[cause] += 1;
        }
        let rows: Vec<String> = around
            .iter()
            .map(|n| {
                let gpu = gpu_ms(n.n).map_or("?".into(), |g| format!("{g:.2}"));
                format!(
                    "#{} {:.1}ms (ui {:.2}, cpu before {:.2}, gpu {gpu}{}{}{})",
                    n.n,
                    n.interval_ms,
                    n.ui_ms,
                    n.prev_cpu_ms,
                    if n.new_line { ", new line" } else { "" },
                    if n.atlas { ", glyphs" } else { "" },
                    if n.upload { ", upload" } else { "" }
                )
            })
            .collect();
        eprintln!("hitch [{}] median {:.1}ms: {}", CAUSES[cause], hitch.median_ms, rows.join(" | "));
    }

    pub fn summary(&self, seconds: f32) -> String {
        let per5 = |c: u32| c as f32 * 5.0 / seconds.max(1.0);
        let total: u32 = self.counts.iter().sum();
        let parts: Vec<String> = CAUSES.iter().zip(self.counts).map(|(name, c)| format!("{name} {:.1}", per5(c))).collect();
        format!("hitches per 5 s: {:.1} total ({})", per5(total), parts.join(", "))
    }
}
