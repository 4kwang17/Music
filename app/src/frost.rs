//! Frosted glass without a GPU pass: the playing song's cover, blurred once
//! on the CPU from a small copy (nothing moves, so it's done again only when
//! the cover or the window's size changes), drawn behind see-through panels.
//! `MUSIC_FROST=1` turns it on, to check it on each system before the Glass
//! look uses it (phase 3).

use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

use eframe::egui;
use image::RgbaImage;
use music_backend::backend::Backend;
use music_core::TrackId;

/// The blurred copy's longer side: small, then stretched by the GPU's filtering.
const SMALL: u32 = 96;

/// When the blurred backdrop has to be made again: only for a new cover (the blurred copy is
/// always small, and drawing stretches it to the window, so the window's size doesn't matter).
#[derive(Default)]
pub struct FrostCache {
    /// The cover last asked for (`Some(None)`: no cover).
    key: Option<Option<TrackId>>,
}

impl FrostCache {
    /// Whether the backdrop for `cover` has to be made (it changed).
    pub fn needs_redraw(&mut self, cover: Option<TrackId>) -> bool {
        let changed = self.key != Some(cover);
        self.key = Some(cover);
        changed
    }

    /// Whether a finished blur of `cover` is still the one wanted (an older one is dropped).
    pub fn wanted(&self, cover: Option<TrackId>) -> bool {
        self.key == Some(cover)
    }
}

/// `image` shrunk so its longer side is [`SMALL`], blurred (three box passes of `radius`
/// pixels, about a Gaussian), and its colours strengthened by `saturate` (CSS saturate()).
pub fn blur(image: &RgbaImage, radius: u32, saturate: f32) -> RgbaImage {
    let (w, h) = image.dimensions();
    let scale = SMALL as f32 / w.max(h).max(1) as f32;
    let (sw, sh) = (((w as f32 * scale).round() as u32).max(1), ((h as f32 * scale).round() as u32).max(1));
    let mut small = image::imageops::resize(image, sw, sh, image::imageops::FilterType::Triangle);
    for _ in 0..3 {
        small = box_pass(&small, radius, true);
        small = box_pass(&small, radius, false);
    }
    for pixel in small.pixels_mut() {
        let [r, g, b, a] = pixel.0.map(f32::from);
        let l = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        let s = |c: f32| (l + (c - l) * saturate).round().clamp(0.0, 255.0) as u8;
        pixel.0 = [s(r), s(g), s(b), a as u8];
    }
    small
}

/// One box blur of `radius` along rows (`across`) or columns; edges repeat their last pixel.
fn box_pass(image: &RgbaImage, radius: u32, across: bool) -> RgbaImage {
    let (w, h) = image.dimensions();
    let r = radius as i64;
    RgbaImage::from_fn(w, h, |x, y| {
        let mut sum = [0u32; 4];
        for d in -r..=r {
            let (px, py) = if across { ((x as i64 + d).clamp(0, w as i64 - 1) as u32, y) } else { (x, (y as i64 + d).clamp(0, h as i64 - 1) as u32) };
            for (total, value) in sum.iter_mut().zip(image.get_pixel(px, py).0) {
                *total += value as u32;
            }
        }
        let n = (2 * r + 1) as u32;
        image::Rgba(sum.map(|total| ((total + n / 2) / n) as u8))
    })
}

/// Whether `MUSIC_FROST=1` asks for the frosted check.
pub fn on() -> bool {
    std::env::var("MUSIC_FROST").is_ok_and(|v| v == "1")
}

/// The backdrop: the playing song's cover, blurred, as a texture; made off the UI thread.
pub struct Frost {
    cache: FrostCache,
    texture: Option<egui::TextureHandle>,
    tx: Sender<(Option<TrackId>, Option<egui::ColorImage>)>,
    rx: Receiver<(Option<TrackId>, Option<egui::ColorImage>)>,
}

impl Frost {
    pub fn new() -> Frost {
        let (tx, rx) = channel();
        Frost { cache: FrostCache::default(), texture: None, tx, rx }
    }

    /// The backdrop for `cover` (made again when it changes).
    pub fn backdrop(&mut self, ctx: &egui::Context, backend: &Arc<Backend>, cover: Option<TrackId>) -> Option<egui::TextureHandle> {
        for (made_for, image) in self.rx.try_iter().collect::<Vec<_>>() {
            if self.cache.wanted(made_for) {
                self.texture = image.map(|image| ctx.load_texture("frost", image, egui::TextureOptions::LINEAR));
            }
        }
        if self.cache.needs_redraw(cover) {
            let (backend, tx, ctx) = (Arc::clone(backend), self.tx.clone(), ctx.clone());
            std::thread::spawn(move || {
                let image = cover.and_then(|id| backend.cover_image(id)).and_then(|bytes| image::load_from_memory(&bytes).ok());
                let made = image.map(|image| {
                    let small = blur(&image.to_rgba8(), 6, 1.4);
                    egui::ColorImage::from_rgba_unmultiplied([small.width() as usize, small.height() as usize], small.as_raw())
                });
                let _ = tx.send((cover, made));
                ctx.request_repaint();
            });
        }
        self.texture.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_blur_is_redrawn_only_when_the_cover_changes() {
        let mut cache = FrostCache::default();
        assert!(cache.needs_redraw(Some(1)), "first time");
        assert!(!cache.needs_redraw(Some(1)), "same cover (a window resize doesn't matter: the copy is always small)");
        assert!(cache.needs_redraw(Some(2)), "a new cover");
        assert!(cache.needs_redraw(None), "no cover any more");
        assert!(!cache.needs_redraw(None));
    }

    #[test]
    fn a_blur_finished_for_an_older_cover_is_dropped() {
        let mut cache = FrostCache::default();
        cache.needs_redraw(Some(1));
        cache.needs_redraw(Some(2));
        assert!(!cache.wanted(Some(1)), "cover 1's blur came back after cover 2 was asked for");
        assert!(cache.wanted(Some(2)));
    }

    #[test]
    fn blurring_shrinks_and_spreads_a_hard_edge() {
        // Left half black, right half white.
        let image = RgbaImage::from_fn(400, 200, |x, _| if x < 200 { image::Rgba([0, 0, 0, 255]) } else { image::Rgba([255, 255, 255, 255]) });
        let small = blur(&image, 6, 1.0);
        assert_eq!((small.width(), small.height()), (96, 48));
        let middle = small.get_pixel(48, 24)[0];
        assert!((60..=195).contains(&middle), "the edge is soft: {middle}");
        assert!(small.get_pixel(2, 24)[0] < 40 && small.get_pixel(93, 24)[0] > 215, "the far sides keep their colour");
    }

    #[test]
    fn saturate_strengthens_colour_and_keeps_grey_grey() {
        let grey = RgbaImage::from_pixel(10, 10, image::Rgba([120, 120, 120, 255]));
        assert_eq!(blur(&grey, 2, 1.7).get_pixel(5, 5).0, [120, 120, 120, 255]);
        let red = RgbaImage::from_pixel(10, 10, image::Rgba([180, 90, 90, 255]));
        let stronger = blur(&red, 2, 1.7).get_pixel(5, 5).0;
        assert!(stronger[0] > 180 && stronger[1] < 90, "{stronger:?}");
    }
}
