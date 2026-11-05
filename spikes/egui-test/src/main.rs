//! Throwaway spike: the full lyrics view and the big video, in egui, to see
//! whether they run smoother than in the app's WebKit window.
//!
//!   cargo run --release -- [song] [--video] [--seconds N]
//!
//! Keys: 1 lyrics view, 2 big video, Space pause, H hide the numbers, Esc quit.

mod gfx;
mod ime;
mod stats;
mod trace;
#[cfg(feature = "video")]
mod video;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, FontData, FontDefinitions, FontFamily, FontId, Pos2, Rect, Vec2, emath::TSTransform, epaint::TextShape};
use music_core::lyrics::{LyricLine, Lyrics, parse_lrc};
use music_core::{AudioOutput, Engine, Library, Track, find_cover, read_meta};

const DEFAULT_SONG: &str = "music/YouTube/000MMD/【艦これ】鹿島たちでLAYSHA (레이샤) - Party Tonight【4K】【MMD】【カメラ配布 Camera DL】 [LdysS4v7aoY].opus";

const BG: [f32; 3] = [0.071, 0.075, 0.086];
const ACCENT: [f32; 3] = [0.55, 0.62, 0.95];
const TEXT: Color32 = Color32::from_rgb(242, 242, 245);

#[derive(Clone, Copy, PartialEq)]
enum Screen {
    Lyrics,
    Video,
}

struct Args {
    song: PathBuf,
    video: bool,
    seconds: Option<u64>,
    /// Save a screenshot here after 4 s (to check how it looks).
    shot: Option<PathBuf>,
    /// mpv's fast profile.
    fast: bool,
    /// The IME check screen instead of the player.
    ime: bool,
}

fn args() -> Args {
    let mut song = None;
    let mut video = false;
    let mut seconds = None;
    let mut shot = None;
    let mut fast = false;
    let mut ime = false;
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--video" => video = true,
            "--fast" => fast = true,
            "--ime" => ime = true,
            "--seconds" => seconds = it.next().and_then(|v| v.parse().ok()),
            "--shot" => shot = it.next().map(PathBuf::from),
            _ => song = Some(PathBuf::from(arg)),
        }
    }
    let song = song.unwrap_or_else(|| {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        root.join(DEFAULT_SONG)
    });
    Args { song, video, seconds, shot, fast, ime }
}

/// The song's synced lines: its `.lrc` beside it, else lyrics in its tags.
fn lyrics_of(song: &Path) -> Vec<LyricLine> {
    let lrc = song.with_extension("lrc");
    let lyrics = std::fs::read_to_string(&lrc).map(|t| parse_lrc(&t)).unwrap_or(Lyrics::None);
    match lyrics {
        Lyrics::Synced { lines } => lines,
        Lyrics::Plain { text } => text.lines().enumerate().map(|(i, l)| LyricLine { at_ms: i as u64 * 4000, text: l.into() }).collect(),
        _ => (0..60).map(|i| LyricLine { at_ms: i * 4000, text: format!("Line {i} of placeholder lyrics, long enough to wrap now and then") }).collect(),
    }
}

fn cover_of(song: &Path) -> Option<gfx::Image> {
    let cover = find_cover(song)?;
    let image = image::load_from_memory(&cover.data).ok()?.into_rgba8();
    let (w, h) = image.dimensions();
    Some(gfx::Image { rgba: image.into_raw(), w, h })
}

fn video_of(song: &Path) -> Option<PathBuf> {
    let stem = song.file_stem()?.to_string_lossy().into_owned();
    ["mp4", "webm", "mkv"].iter().map(|ext| song.with_file_name(format!("{stem}.video.{ext}"))).find(|p| p.exists())
}

fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let dir = Path::new("/usr/share/fonts/opentype/noto");
    for (name, file) in [("regular", "NotoSansCJK-Regular.ttc"), ("bold", "NotoSansCJK-Bold.ttc")] {
        let Ok(bytes) = std::fs::read(dir.join(file)) else { continue };
        // Index 0 of the collection is the Japanese face, which has Hangul too.
        fonts.font_data.insert(name.into(), Arc::new(FontData { index: 0, ..FontData::from_owned(bytes) }));
    }
    let defaults = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let mut regular = vec!["regular".to_string()];
    regular.extend(defaults.iter().cloned());
    let mut bold = vec!["bold".to_string(), "regular".to_string()];
    bold.extend(defaults);
    fonts.families.insert(FontFamily::Proportional, regular);
    fonts.families.insert(FontFamily::Name("bold".into()), bold);
    fonts
}

fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

struct App {
    engine: Engine,
    title: String,
    artist: String,
    lines: Vec<LyricLine>,
    /// Per line: how far into "sung" it is (0 → 1 over 0.35 s).
    sung_t: Vec<f32>,
    scroll: f32,
    screen: Screen,
    gfx: Arc<Mutex<gfx::Gfx>>,
    #[cfg(feature = "video")]
    video: Option<Arc<Mutex<video::Player>>>,
    started: Instant,
    last_frame: Instant,
    stats: stats::Stats,
    hud: bool,
    seconds: Option<u64>,
    shot: Option<PathBuf>,
    closing: bool,
    last_log: Instant,
    frame_no: u64,
    trace: trace::Trace,
    last_sung: Option<usize>,
}

impl App {
    fn position_ms(&self) -> u64 {
        self.engine.position().as_millis() as u64
    }

    fn sung_index(&self) -> Option<usize> {
        let ms = self.position_ms();
        let n = self.lines.partition_point(|l| l.at_ms <= ms);
        n.checked_sub(1)
    }
}

/// cubic-bezier(0.2, 0.8, 0.2, 1), near enough.
fn ease(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

fn fade(color: Color32, alpha: f32) -> Color32 {
    color.gamma_multiply(alpha.clamp(0.0, 1.0))
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let prev_cpu_ms = frame.info().cpu_usage.unwrap_or(0.0) * 1000.0;
        let built = Instant::now();
        let atlas_before = ctx.fonts(|f| f.font_atlas_fill_ratio());
        self.frame_no += 1;
        self.stats.frame();
        let now = Instant::now();
        let interval_ms = (now - self.last_frame).as_secs_f32() * 1000.0;
        let dt = (now - self.last_frame).as_secs_f32().min(0.1);
        self.last_frame = now;
        self.engine.tick();

        ctx.input(|i| {
            if i.key_pressed(egui::Key::Num1) {
                self.screen = Screen::Lyrics;
            }
            if i.key_pressed(egui::Key::Num2) {
                self.screen = Screen::Video;
            }
            if i.key_pressed(egui::Key::H) {
                self.hud = !self.hud;
            }
        });
        if ctx.input(|i| i.key_pressed(egui::Key::Space)) {
            self.engine.toggle_play();
        }
        if let Some(path) = self.shot.take_if(|_| self.started.elapsed() >= Duration::from_secs(self.seconds.map_or(4, |s| s.saturating_sub(2)))) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |image| {
                let [w, h] = image.size;
                let rgba: Vec<u8> = image.pixels.iter().flat_map(|c| c.to_array()).collect();
                if let Some(png) = image::RgbaImage::from_raw(w as u32, h as u32, rgba) {
                    let _ = png.save(&path);
                    println!("saved {}", path.display());
                }
            })));
        }
        if !self.closing && ctx.input(|i| i.key_pressed(egui::Key::Escape)) || !self.closing && self.seconds.is_some_and(|s| self.started.elapsed() >= Duration::from_secs(s)) {
            let s = self.stats.summary();
            println!("final: {:.1} fps, median {:.1} ms, worst {:.1} ms, {} dropped frames in the last 5 s, CPU {:.0}% of a core", s.fps, s.median_ms, s.worst_ms, s.dropped, s.cpu);
            println!("final: {}", self.trace.summary(self.started.elapsed().as_secs_f32() - 2.0));
            self.closing = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if self.last_log.elapsed() >= Duration::from_secs(5) {
            let secs = self.last_log.elapsed().as_secs_f32();
            self.last_log = now;
            let s = self.stats.summary();
            #[allow(unused_mut)]
            let mut extra = String::new();
            #[cfg(feature = "video")]
            if let Some(v) = &self.video {
                let mut v = v.lock().unwrap();
                let (avg, frames) = v.take_timing();
                extra = format!(" | mpv: {} decoder, {:.1} video fps, {:.1} ms per draw call", if v.hwdec.is_empty() { "no".into() } else { v.hwdec.clone() }, frames as f32 / secs, avg);
            }
            println!("{:.1} fps, median {:.1} ms, worst {:.1} ms, {} dropped, CPU {:.0}%{extra}", s.fps, s.median_ms, s.worst_ms, s.dropped, s.cpu);
        }
        #[cfg(feature = "video")]
        if let Some(v) = &self.video {
            v.lock().unwrap().swapped();
        }

        let screen = ctx.content_rect();
        let (w, h) = (screen.width(), screen.height());
        let painter = ctx.layer_painter(egui::LayerId::background());
        // The GPU layer goes under the text: its place first, filled in once laid out.
        let gpu_slot = painter.add(egui::Shape::Noop);
        let playing = !self.engine.is_paused();

        let mut cards = Vec::new();
        let sung = self.sung_index();
        for (i, t) in self.sung_t.iter_mut().enumerate() {
            let target = if Some(i) == sung { 1.0 } else { 0.0 };
            let step = dt / 0.35;
            *t = if target > *t { (*t + step).min(1.0) } else { (*t - step).max(0.0) };
        }

        let mut video_rect = None;
        match self.screen {
            Screen::Lyrics => {
                // .lv-stage: two columns, 0.8fr / 1.2fr
                let pad_x = (w * 0.06).clamp(28.0, 96.0);
                let gap = (w * 0.05).clamp(28.0, 72.0);
                let inner = Rect::from_min_max(Pos2::new(pad_x, 56.0), Pos2::new(w - pad_x, h - 40.0));
                let left_w = (inner.width() - gap) * 0.8 / 2.0;
                let right = Rect::from_min_max(Pos2::new(inner.left() + left_w + gap, inner.top()), inner.max);
                // The cover and the names, centred together
                let side = left_w.min(h * 0.52);
                let names_h = 24.0 + 30.0 + 4.0 + 20.0;
                let top = inner.center().y - (side + names_h) / 2.0;
                let cover = Rect::from_min_size(Pos2::new(inner.left() + (left_w - side) / 2.0, top), Vec2::splat(side));
                cards.push(gfx::Card {
                    rect: [cover.left(), cover.top(), side, side],
                    radius: 22.0,
                    source: gfx::Source::Cover,
                    shadow: [32.0, 80.0, -24.0, 0.55],
                    rim: 0.14,
                    inset: [0.35, 0.0],
                    sheen: 0.22,
                    glow: 0.0,
                });
                let title = painter.layout(self.title.clone(), bold(24.0), TEXT, side);
                let title_pos = Pos2::new(cover.left(), cover.bottom() + 24.0);
                let title_h = title.size().y;
                painter.galley(title_pos, title, TEXT);
                painter.text(Pos2::new(cover.left(), title_pos.y + title_h + 4.0), egui::Align2::LEFT_TOP, &self.artist, FontId::proportional(15.0), fade(TEXT, 0.6));

                // .lv-glass
                let glass_h = right.height().min(760.0);
                let glass = Rect::from_center_size(right.center(), Vec2::new(right.width(), glass_h));
                cards.push(gfx::Card {
                    rect: [glass.left(), glass.top(), glass.width(), glass.height()],
                    radius: 28.0,
                    source: gfx::Source::Glass,
                    shadow: [28.0, 80.0, -28.0, 0.45],
                    rim: 0.16,
                    inset: [0.32, 0.06],
                    sheen: 0.0,
                    glow: 1.0,
                });

                // .lv-lines: padding 32vh 40px 44vh, lines 30px bold, scale 0.94 unless sung
                let wrap = glass.width() - 80.0;
                let mut y = h * 0.32;
                let mut tops = Vec::with_capacity(self.lines.len());
                let galleys: Vec<_> = self
                    .lines
                    .iter()
                    .map(|line| {
                        let text = if line.text.is_empty() { "♪".to_string() } else { line.text.clone() };
                        let galley = painter.layout(text, bold(30.0), TEXT, wrap);
                        tops.push(y);
                        y += galley.size().y + 18.0;
                        galley
                    })
                    .collect();
                if let Some(i) = sung {
                    let target = tops[i] + 9.0 + galleys[i].size().y / 2.0 - glass_h / 2.0;
                    let k = 1.0 - (-dt * 9.0).exp();
                    self.scroll += (target - self.scroll) * k;
                }
                let clip = painter.with_clip_rect(glass);
                for (i, galley) in galleys.into_iter().enumerate() {
                    let top = glass.top() + tops[i] - self.scroll + 9.0;
                    let bottom = top + galley.size().y;
                    if bottom < glass.top() || top > glass.bottom() {
                        continue;
                    }
                    // mask-image: fade in over the top 16%, out over the bottom 16%
                    let mid = ((top + bottom) / 2.0 - glass.top()) / glass_h;
                    let mask = (mid / 0.16).min((1.0 - mid) / 0.16).clamp(0.0, 1.0);
                    let t = ease(self.sung_t[i]);
                    let color = fade(TEXT, (0.4 + 0.6 * t) * mask);
                    let scale = 0.94 + 0.06 * t;
                    let anchor = Pos2::new(glass.left() + 40.0, (top + bottom) / 2.0);
                    let mut shape = TextShape::new(Pos2::new(glass.left() + 40.0, top), galley, color);
                    shape.override_text_color = Some(color);
                    if scale != 1.0 {
                        shape.transform(TSTransform { scaling: scale, translation: anchor.to_vec2() * (1.0 - scale) });
                    }
                    clip.add(shape);
                }
            }
            Screen::Video => {
                // .big-video: the video at the top, the sung line and the next under it
                let strip = 96.0;
                let aspect = self.video_aspect();
                let vw = (w - 48.0).min(aspect * (h - 80.0 - strip - 48.0)).max(1.0);
                let rect = Rect::from_min_size(Pos2::new((w - vw) / 2.0, 24.0), Vec2::new(vw, vw / aspect));
                video_rect = Some(rect);
                let now_text = sung.map(|i| self.lines[i].text.clone()).unwrap_or_default();
                let next_text = sung.map_or(0, |i| i + 1);
                let next_text = self.lines.get(next_text).map(|l| l.text.clone()).unwrap_or_default();
                let strip_w = (w - 48.0).min(72.0 * 15.0);
                let now = painter.layout(now_text, bold(22.0), TEXT, strip_w);
                let next = painter.layout_no_wrap(next_text, FontId::proportional(15.0), fade(TEXT, 0.6));
                let block = now.size().y + 4.0 + next.size().y;
                let top = h - 12.0 - (strip - 24.0).max(block) / 2.0 - block / 2.0;
                painter.galley(Pos2::new((w - now.size().x) / 2.0, top), now.clone(), TEXT);
                painter.galley(Pos2::new((w - next.size().x) / 2.0, top + now.size().y + 4.0), next, TEXT);
            }
        }

        self.paint_gpu(&painter, gpu_slot, screen, cards, video_rect, playing);

        if self.hud {
            let s = self.stats.summary();
            let text = format!(
                "egui  ·  {}  ·  {:.0} fps  ·  median {:.1} ms  ·  worst {:.1} ms  ·  {} dropped / 5 s  ·  CPU {:.0}%\n1 lyrics  2 video  Space pause  H hide",
                if self.screen == Screen::Lyrics { "lyrics view" } else { "big video" },
                s.fps, s.median_ms, s.worst_ms, s.dropped, s.cpu
            );
            #[cfg(feature = "video")]
            let text = match (&self.video, self.screen) {
                (Some(v), Screen::Video) => {
                    let hwdec = v.lock().unwrap().hwdec.clone();
                    format!("{text}\nvideo decoder: {}", if hwdec.is_empty() || hwdec == "no" { "software (CPU)" } else { &hwdec })
                }
                _ => text,
            };
            let galley = ctx.fonts_mut(|f| f.layout(text, FontId::monospace(12.0), Color32::WHITE, f32::INFINITY));
            let rect = Rect::from_min_size(Pos2::new(8.0, 8.0), galley.size() + Vec2::splat(12.0));
            let top = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, #[allow(deprecated)] egui::Id::new("hud")));
            top.rect_filled(rect, 6.0, Color32::from_black_alpha(170));
            top.galley(rect.min + Vec2::splat(6.0), galley, Color32::WHITE);
        }

        // The backdrop turns all the time, as in the app: draw every frame.
        ctx.request_repaint();

        // What this frame did, for the hitch trace (counted after the first 2 s).
        let sung = self.sung_index();
        let upload = std::mem::take(&mut self.gfx.lock().unwrap().uploads) > 0;
        let note = trace::Note {
            n: self.frame_no,
            interval_ms,
            ui_ms: built.elapsed().as_secs_f32() * 1000.0,
            prev_cpu_ms,
            new_line: sung != self.last_sung,
            atlas: ctx.fonts(|f| f.font_atlas_fill_ratio()) != atlas_before,
            upload,
            median_ms: self.stats.summary().median_ms,
        };
        self.last_sung = sung;
        self.trace.counting = self.started.elapsed() >= Duration::from_secs(2);
        let gfx = self.gfx.lock().unwrap();
        self.trace.push(note, |n| gfx.gpu_ms.iter().find(|(f, _)| *f == n).map(|(_, ms)| *ms));
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        #[cfg(feature = "video")]
        self.close_video();
    }
}

impl App {
    #[cfg(feature = "video")]
    fn close_video(&mut self) {
        if let Some(v) = &self.video {
            v.lock().unwrap().close();
        }
    }

    #[cfg(feature = "video")]
    fn video_aspect(&self) -> f32 {
        self.video.as_ref().map(|v| v.lock().unwrap().aspect()).unwrap_or(16.0 / 9.0)
    }

    #[cfg(not(feature = "video"))]
    fn video_aspect(&self) -> f32 {
        16.0 / 9.0
    }

    fn paint_gpu(&mut self, painter: &egui::Painter, slot: egui::layers::ShapeIdx, screen: Rect, cards: Vec<gfx::Card>, video_rect: Option<Rect>, playing: bool) {
        let gfx = self.gfx.clone();
        let time_s = self.started.elapsed().as_secs_f32();
        let frame_no = self.frame_no;
        #[cfg(feature = "video")]
        let video = self.video.clone();
        #[cfg(feature = "video")]
        if let Some(video) = &video {
            video.lock().unwrap().follow(self.engine.position().as_secs_f64(), playing && video_rect.is_some());
        }
        #[cfg(not(feature = "video"))]
        let _ = playing;
        let callback = eframe::egui_glow::CallbackFn::new(move |info, glow_painter| {
            let gl = glow_painter.gl();
            #[allow(unused_mut)]
            let mut cards = cards.clone();
            if let Some(rect) = video_rect {
                #[cfg(feature = "video")]
                let tex = video.as_ref().and_then(|v| v.lock().unwrap().render(gl, (rect.width() * info.pixels_per_point) as i32, (rect.height() * info.pixels_per_point) as i32));
                #[cfg(not(feature = "video"))]
                let tex: Option<eframe::glow::Texture> = None;
                cards.push(gfx::Card {
                    rect: [rect.left(), rect.top(), rect.width(), rect.height()],
                    radius: 14.0,
                    source: tex.map(gfx::Source::Texture).unwrap_or(gfx::Source::Cover),
                    shadow: [32.0, 80.0, -24.0, 0.55],
                    rim: 0.14,
                    inset: [0.0, 0.0],
                    sheen: 0.0,
                    glow: 0.0,
                });
            }
            let frame = gfx::Frame { number: frame_no, time_s, cards, bg: BG, accent: ACCENT };
            gfx.lock().unwrap().paint(gl, &info, glow_painter.intermediate_fbo(), &frame);
        });
        // Under everything egui draws this frame
        painter.set(slot, egui::PaintCallback { rect: screen, callback: Arc::new(callback) });

    }
}

fn main() -> eframe::Result {
    let args = args();
    if args.ime {
        let options = eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default().with_title("egui IME check").with_inner_size([900.0, 700.0]),
            renderer: eframe::Renderer::Glow,
            ..Default::default()
        };
        return eframe::run_native("egui IME check", options, Box::new(|cc| {
            cc.egui_ctx.set_fonts(fonts());
            Ok(Box::new(ime::Ime::new()))
        }));
    }
    let song = args.song.canonicalize().unwrap_or(args.song.clone());
    assert!(song.exists(), "no song at {}", song.display());
    let meta = read_meta(&song);
    let track = Track {
        id: 0,
        path: song.clone(),
        folder: String::new(),
        meta: meta.clone(),
        video: None,
        video_offset_ms: 0,
    };
    let library = Arc::new(Library { root: song.parent().unwrap().to_path_buf(), tracks: vec![track] });
    let output = AudioOutput::open_default().expect("no sound output");
    let mut engine = Engine::new(library, output);
    engine.play_context(vec![0], 0);
    let lines = lyrics_of(&song);
    let cover = cover_of(&song);
    let video_file = video_of(&song).filter(|_| args.video);
    if args.video && video_file.is_none() {
        eprintln!("no video beside {}", song.display());
    }
    #[cfg(not(feature = "video"))]
    if video_file.is_some() {
        eprintln!("built without the video feature: the big video screen shows the cover");
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title("egui test").with_inner_size([1280.0, 800.0]),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    if let Some(seconds) = args.seconds {
        // A hidden window gets no frames, so its own timer can't be trusted to end the run.
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(seconds + 3));
            eprintln!("the window got no frames at the end (hidden or covered?)");
            std::process::exit(2);
        });
    }
    let screen = if video_file.is_some() { Screen::Video } else { Screen::Lyrics };
    eframe::run_native(
        "egui test",
        options,
        Box::new(move |cc| {
            cc.egui_ctx.set_fonts(fonts());
            let gl = cc.gl.as_ref().expect("needs the glow renderer");
            {
                use eframe::glow::HasContext;
                let (vendor, renderer) = unsafe { (gl.get_parameter_string(eframe::glow::VENDOR), gl.get_parameter_string(eframe::glow::RENDERER)) };
                println!("window drawn by: {vendor} / {renderer}");
            }
            let gfx = Arc::new(Mutex::new(gfx::Gfx::new(gl, cover.as_ref())));
            #[cfg(feature = "video")]
            let video = video_file.as_ref().and_then(|file| {
                let proc_address = cc.get_proc_address.clone().expect("GL proc address");
                let ctx = cc.egui_ctx.clone();
                use raw_window_handle::{HasDisplayHandle, RawDisplayHandle};
                let wl_display = match cc.display_handle().map(|h| h.as_raw()) {
                    Ok(RawDisplayHandle::Wayland(h)) => Some(h.display.as_ptr()),
                    _ => None,
                };
                video::Player::new(file, args.fast, proc_address, wl_display, move || ctx.request_repaint()).map(|p| Arc::new(Mutex::new(p)))
            });
            let n = lines.len();
            Ok(Box::new(App {
                engine,
                title: meta.title.clone(),
                artist: meta.artist.clone().unwrap_or_default(),
                lines,
                sung_t: vec![0.0; n],
                scroll: 0.0,
                screen,
                gfx,
                #[cfg(feature = "video")]
                video,
                started: Instant::now(),
                last_frame: Instant::now(),
                stats: stats::Stats::new(),
                hud: true,
                seconds: args.seconds,
                shot: args.shot.clone(),
                closing: false,
                last_log: Instant::now(),
                frame_no: 0,
                trace: trace::Trace::new(),
                last_sung: None,
            }))
        }),
    )
}
