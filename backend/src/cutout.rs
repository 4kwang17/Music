//! Cutting a character out of its picture: a segmentation model (behind
//! `Segmenter`) finds the character, its mask becomes the picture's alpha,
//! and the picture is trimmed to the character.

use image::imageops::{self, FilterType};
use image::{GrayImage, Rgb, RgbImage, RgbaImage};

/// The model's input: a square this many pixels wide.
pub const SIDE: u32 = 1024;

/// Finds the character: given the picture fitted into a `SIDE` × `SIDE`
/// square, answers a mask of the same size (255 = character).
pub trait Segmenter {
    fn mask(&mut self, input: &RgbImage) -> Result<GrayImage, String>;
}

/// Whether a picture is already cut out: more than 2% of it fully transparent.
pub fn is_transparent(img: &RgbaImage) -> bool {
    let clear = img.pixels().filter(|p| p[3] == 0).count();
    clear * 100 > img.pixels().len() * 2
}

/// The picture scaled to fit a `side` square, centered on black, and where
/// its content sits in the square (x, y, width, height).
pub fn letterbox(img: &RgbaImage, side: u32) -> (RgbImage, (u32, u32, u32, u32)) {
    let (w, h) = img.dimensions();
    let scale = side as f64 / w.max(h) as f64;
    let cw = ((w as f64 * scale).round() as u32).clamp(1, side);
    let ch = ((h as f64 * scale).round() as u32).clamp(1, side);
    let (x, y) = ((side - cw) / 2, (side - ch) / 2);
    let resized = imageops::resize(img, cw, ch, FilterType::Triangle);
    let mut square = RgbImage::new(side, side);
    for (px, py, p) in resized.enumerate_pixels() {
        square.put_pixel(x + px, y + py, Rgb([p[0], p[1], p[2]]));
    }
    (square, (x, y, cw, ch))
}

/// Cut the character out of `img`: the mask becomes its alpha (kept where
/// the picture was already see-through), trimmed to the character plus a 2%
/// margin.
pub fn cut_out(img: &RgbaImage, seg: &mut dyn Segmenter) -> Result<RgbaImage, String> {
    let mask = character_mask(img, seg)?;
    let mut out = img.clone();
    for (p, m) in out.pixels_mut().zip(mask.pixels()) {
        p[3] = ((p[3] as u32 * m[0] as u32 + 127) / 255) as u8;
    }
    Ok(trim(&out))
}

/// Where the model is unsure, between a strand of hair and the background
/// behind it: mask values up to `UNSURE.0` count as background (so the
/// background doesn't show through faintly, and stray specks don't stretch
/// the trim), values from `UNSURE.1` as character, and those between are
/// stretched to fill 0–255.
const UNSURE: (u8, u8) = (64, 192);

/// The model's mask for `img`, at the picture's size.
fn character_mask(img: &RgbaImage, seg: &mut dyn Segmenter) -> Result<GrayImage, String> {
    let (input, (x, y, w, h)) = letterbox(img, SIDE);
    let mask = seg.mask(&input)?;
    let content = imageops::crop_imm(&mask, x, y, w, h).to_image();
    let mut mask = imageops::resize(&content, img.width(), img.height(), FilterType::Triangle);
    let kept = mask.pixels().filter(|p| p[0] > 127).count();
    if kept * 1000 < mask.pixels().len() * 5 {
        return Err("No character found in this picture".into());
    }
    let (low, high) = (UNSURE.0 as u32, UNSURE.1 as u32);
    for p in mask.pixels_mut() {
        let v = (p[0] as u32).clamp(low, high);
        p[0] = (((v - low) * 255 + (high - low) / 2) / (high - low)) as u8;
    }
    Ok(mask)
}

/// The anime-segmentation model (model.rs) run by ONNX Runtime on this PC.
pub struct OrtSegmenter {
    session: ort::session::Session,
}

impl OrtSegmenter {
    /// Load the model at `model`.
    pub fn load(model: &std::path::Path) -> Result<Self, String> {
        let failed = |e: ort::Error| format!("Couldn't start the cutout model: {e}");
        // Nothing about the person's pictures leaves the PC: no telemetry.
        let environment = crate::model::onnx().map_err(|e| format!("Couldn't start the cutout model: {e}"))?;
        let session = ort::session::Session::builder(&environment)
            .map_err(failed)?
            .commit_from_file(model)
            .map_err(failed)?;
        Ok(OrtSegmenter { session })
    }
}

impl Segmenter for OrtSegmenter {
    fn mask(&mut self, input: &RgbImage) -> Result<GrayImage, String> {
        let failed = |e: ort::Error| format!("The cutout model failed: {e}");
        let (w, h) = input.dimensions();
        let plane = (w * h) as usize;
        // RGB, 0–1, channels first (NCHW).
        let mut data = vec![0f32; 3 * plane];
        for (i, p) in input.pixels().enumerate() {
            for c in 0..3 {
                data[c * plane + i] = p[c] as f32 / 255.0;
            }
        }
        let tensor = ort::value::Tensor::from_array(([1usize, 3, h as usize, w as usize], data)).map_err(failed)?;
        let outputs = self.session.run(ort::inputs![tensor]).map_err(failed)?;
        let (_, mask) = outputs[0].try_extract_tensor::<f32>().map_err(failed)?;
        if mask.len() < plane {
            return Err("The cutout model answered an unexpected shape".into());
        }
        Ok(GrayImage::from_fn(w, h, |x, y| {
            image::Luma([(mask[(y * w + x) as usize].clamp(0.0, 1.0) * 255.0).round() as u8])
        }))
    }
}

/// `img` trimmed to its visible pixels plus a margin of 2% of the longer side.
fn trim(img: &RgbaImage) -> RgbaImage {
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
    for (x, y, p) in img.enumerate_pixels() {
        if p[3] > 0 {
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
    }
    if x0 > x1 {
        return img.clone();
    }
    let margin = (((x1 - x0 + 1).max(y1 - y0 + 1) as f64) * 0.02).ceil() as u32;
    let (x0, y0) = (x0.saturating_sub(margin), y0.saturating_sub(margin));
    let x1 = (x1 + margin).min(img.width() - 1);
    let y1 = (y1 + margin).min(img.height() - 1);
    imageops::crop_imm(img, x0, y0, x1 - x0 + 1, y1 - y0 + 1).to_image()
}

#[cfg(test)]
mod tests {
    use image::{GrayImage, Luma, Rgba, RgbaImage};

    use super::*;

    /// A segmenter that answers with a fixed mask.
    struct Fake(GrayImage);

    impl Segmenter for Fake {
        fn mask(&mut self, input: &RgbImage) -> Result<GrayImage, String> {
            assert_eq!(input.dimensions(), (1024, 1024));
            Ok(self.0.clone())
        }
    }

    /// A 1024 × 1024 mask that is white inside [x0, x1) × [y0, y1).
    fn rect_mask(x0: u32, y0: u32, x1: u32, y1: u32) -> GrayImage {
        GrayImage::from_fn(1024, 1024, |x, y| Luma([if (x0..x1).contains(&x) && (y0..y1).contains(&y) { 255 } else { 0 }]))
    }

    fn opaque(w: u32, h: u32) -> RgbaImage {
        RgbaImage::from_pixel(w, h, Rgba([40, 90, 200, 255]))
    }

    #[test]
    fn letterbox_fits_and_centers() {
        let (input, content) = letterbox(&opaque(2000, 1000), 1024);
        assert_eq!(input.dimensions(), (1024, 1024));
        assert_eq!(content, (0, 256, 1024, 512));
        let (_, content) = letterbox(&opaque(300, 600), 1024);
        assert_eq!(content, (256, 0, 512, 1024));
    }

    #[test]
    fn mask_becomes_alpha_and_trims_with_margin() {
        // On a 400 × 400 picture (scaled 2.56× into the model's square), keep
        // the picture's 100 × 50 rectangle at (100, 100).
        let mut seg = Fake(rect_mask(256, 256, 512, 384));
        let out = cut_out(&opaque(400, 400), &mut seg).unwrap();
        let (w, h) = out.dimensions();
        // The rectangle plus a 2% margin (2 px) each side, give or take the mask's soft edge.
        assert!((102..=108).contains(&w), "width {w}");
        assert!((52..=58).contains(&h), "height {h}");
        assert_eq!(out.get_pixel(w / 2, h / 2)[3], 255);
        assert_eq!(out.get_pixel(0, 0)[3], 0);
        assert_eq!(out.get_pixel(w - 1, h - 1)[3], 0);
    }

    #[test]
    fn already_transparent_is_detected() {
        let mut img = opaque(100, 100);
        for i in 0..300 {
            img.put_pixel(i % 100, i / 100, Rgba([0, 0, 0, 0]));
        }
        assert!(is_transparent(&img));
        let mut img = opaque(100, 100);
        for i in 0..100 {
            img.put_pixel(i, 0, Rgba([0, 0, 0, 0]));
        }
        assert!(!is_transparent(&img));
    }

    #[test]
    fn an_empty_mask_is_no_character() {
        let mut seg = Fake(GrayImage::new(1024, 1024));
        assert_eq!(cut_out(&opaque(300, 300), &mut seg).unwrap_err(), "No character found in this picture");
    }

    /// The real model on a real sprite: set MUSIC_CUTOUT_MODEL to isnetis.onnx and
    /// MUSIC_CUTOUT_SPRITE to a transparent PNG of a character, then run with --ignored.
    #[test]
    #[ignore]
    fn the_real_model_finds_a_sprite_on_a_busy_background() {
        let model = std::env::var("MUSIC_CUTOUT_MODEL").expect("MUSIC_CUTOUT_MODEL");
        let sprite = image::open(std::env::var("MUSIC_CUTOUT_SPRITE").expect("MUSIC_CUTOUT_SPRITE")).unwrap().to_rgba8();
        // The sprite over stripes and noise, on a canvas with room around it.
        let (w, h) = (sprite.width() + 200, sprite.height() + 100);
        let mut busy = RgbaImage::from_fn(w, h, |x, y| {
            let n = (x.wrapping_mul(2_654_435_761) ^ y.wrapping_mul(40_503)) % 64;
            Rgba([((x / 17) % 2 * 120 + n) as u8, ((y / 23) % 2 * 110 + n) as u8, 160, 255])
        });
        imageops::overlay(&mut busy, &sprite, 100, 50);
        let mut seg = OrtSegmenter::load(std::path::Path::new(&model)).unwrap();
        let started = std::time::Instant::now();
        let mask = character_mask(&busy, &mut seg).unwrap();
        let out = cut_out(&busy, &mut seg).unwrap();
        eprintln!("cut in {:?}, {}x{}", started.elapsed(), out.width(), out.height());
        if let Ok(dir) = std::env::var("MUSIC_CUTOUT_SAVE") {
            busy.save(format!("{dir}/cutout-input.png")).unwrap();
            out.save(format!("{dir}/cutout-output.png")).unwrap();
        }
        // Compare the model's mask with where the sprite is opaque, on the whole canvas.
        let (mut both, mut either) = (0u64, 0u64);
        for (x, y, m) in mask.enumerate_pixels() {
            let inside = x >= 100 && y >= 50 && x < 100 + sprite.width() && y < 50 + sprite.height();
            let truth = inside && sprite.get_pixel(x - 100, y - 50)[3] > 127;
            let found = m[0] > 127;
            both += (found && truth) as u64;
            either += (found || truth) as u64;
        }
        let iou = both as f64 / either as f64;
        eprintln!("intersection over union {iou:.3}");
        assert!(iou >= 0.9, "iou {iou}");
    }

    #[test]
    fn existing_alpha_is_kept_where_the_mask_keeps_it() {
        // The left half is already see-through; the mask keeps everything.
        let mut img = opaque(200, 200);
        for x in 0..100 {
            for y in 0..200 {
                img.put_pixel(x, y, Rgba([0, 0, 0, 0]));
            }
        }
        let mut seg = Fake(GrayImage::from_pixel(1024, 1024, Luma([255])));
        let out = cut_out(&img, &mut seg).unwrap();
        // Trimmed to the opaque right half (plus margin): the left edge is see-through, the middle solid.
        assert_eq!(out.get_pixel(0, out.height() / 2)[3], 0);
        assert_eq!(out.get_pixel(out.width() / 2, out.height() / 2)[3], 255);
        assert!(out.width() < 120, "width {}", out.width());
    }

    #[test]
    fn faint_mask_values_are_dropped_and_the_rest_stretched() {
        // Thirds of the picture: a faint haze (40), unsure (128), sure (255).
        let mask = GrayImage::from_fn(1024, 1024, |x, _| Luma([if x < 341 { 40 } else if x < 683 { 128 } else { 255 }]));
        let mut seg = Fake(mask);
        let out = character_mask(&opaque(1024, 1024), &mut seg).unwrap();
        assert_eq!(out.get_pixel(170, 500)[0], 0);
        assert!((126..=130).contains(&out.get_pixel(512, 500)[0]), "{}", out.get_pixel(512, 500)[0]);
        assert_eq!(out.get_pixel(850, 500)[0], 255);
    }
}
