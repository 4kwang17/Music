//! Photos: preparing an image file for storing, and the artist, genre and
//! playlist photos kept in the music folder's `.artwork` folder.

use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use icu_normalizer::ComposingNormalizerBorrowed;
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::imageops::FilterType;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageReader, Rgb, RgbImage};
use percent_encoding::percent_decode_str;
use serde::Serialize;

/// Photos are shrunk to fit a square this many pixels wide.
pub const MAX_PHOTO_SIZE: u32 = 1200;
/// The lobby image is shrunk to fit a square this many pixels wide.
pub const MAX_LOBBY_SIZE: u32 = 2048;
const JPEG_QUALITY: u8 = 88;
const ARTWORK_FOLDER: &str = ".artwork";
/// The longest file name, in bytes and without `.jpg`, a photo can have.
const MAX_STEM_BYTES: usize = 200;
/// Names Windows keeps for devices, whatever follows a dot.
const DEVICE_NAMES: &[&str] = &[
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
    "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhotoKind {
    Artist,
    Genre,
    Playlist,
}

impl PhotoKind {
    fn folder(self) -> &'static str {
        match self {
            PhotoKind::Artist => "artists",
            PhotoKind::Genre => "genres",
            PhotoKind::Playlist => "playlists",
        }
    }
}

/// The keys of the photos that exist, per kind, sorted.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Photos {
    pub artists: Vec<String>,
    pub genres: Vec<String>,
    pub playlists: Vec<String>,
}

/// Open an image file, turn it upright and shrink it for storing. Returns JPEG bytes.
pub fn prepare_photo(path: &Path) -> Result<Vec<u8>> {
    decode_upright(path)
        .and_then(encode)
        .context("Couldn't open that image")
}

/// Open the lobby image, turn it upright and shrink it to fit a square
/// `MAX_LOBBY_SIZE` wide. Returns PNG bytes, transparency kept.
pub fn prepare_lobby(path: &Path) -> Result<Vec<u8>> {
    decode_upright(path)
        .and_then(|image| {
            let image = if image.width() > MAX_LOBBY_SIZE || image.height() > MAX_LOBBY_SIZE {
                image.resize(MAX_LOBBY_SIZE, MAX_LOBBY_SIZE, FilterType::Lanczos3)
            } else {
                image
            };
            let mut bytes = Vec::new();
            image.to_rgba8().write_with_encoder(PngEncoder::new(&mut bytes))?;
            Ok(bytes)
        })
        .context("Couldn't open that image")
}

fn decode_upright(path: &Path) -> Result<DynamicImage> {
    let mut decoder = ImageReader::open(path)?.with_guessed_format()?.into_decoder()?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut image = DynamicImage::from_decoder(decoder)?;
    image.apply_orientation(orientation);
    Ok(image)
}

fn encode(image: DynamicImage) -> Result<Vec<u8>> {
    let image = if image.width() > MAX_PHOTO_SIZE || image.height() > MAX_PHOTO_SIZE {
        image.resize(MAX_PHOTO_SIZE, MAX_PHOTO_SIZE, FilterType::Lanczos3)
    } else {
        image
    };
    // JPEG has no transparency: transparent parts are shown on white.
    let rgba = image.to_rgba8();
    let rgb = RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let [r, g, b, a] = rgba[(x, y)].0;
        let on_white = |c: u8| ((c as u16 * a as u16 + 255 * (255 - a as u16)) / 255) as u8;
        Rgb([on_white(r), on_white(g), on_white(b)])
    });
    let mut bytes = Vec::new();
    JpegEncoder::new_with_quality(&mut bytes, JPEG_QUALITY).encode_image(&rgb)?;
    Ok(bytes)
}

/// Unicode NFC, so the same letters compare equal however they were composed
/// (macOS stores Korean file names decomposed).
pub(crate) fn nfc(text: &str) -> String {
    ComposingNormalizerBorrowed::new_nfc().normalize(text).into_owned()
}

/// The key a photo is kept under: the name in NFC, lowercased, so names that
/// differ only in capitals or composition share a photo.
pub fn photo_key(name: &str) -> String {
    nfc(name).to_lowercase()
}

/// Where the photo for `key` lives: `<root>/.artwork/<kind>/<file name>.jpg`.
pub fn photo_path(root: &Path, kind: PhotoKind, key: &str) -> Result<PathBuf> {
    let stem = file_stem(key);
    if stem.len() > MAX_STEM_BYTES {
        bail!("That name is too long for a photo");
    }
    Ok(kind_folder(root, kind).join(format!("{stem}.jpg")))
}

fn kind_folder(root: &Path, kind: PhotoKind) -> PathBuf {
    root.join(ARTWORK_FOLDER).join(kind.folder())
}

/// `key` as a file name. What a file name can't hold is percent-encoded as its
/// UTF-8 bytes; every other letter stays readable.
fn file_stem(key: &str) -> String {
    let base = key.split('.').next().unwrap_or_default();
    let device = DEVICE_NAMES.contains(&base);
    let count = key.chars().count();
    let mut stem = String::with_capacity(key.len());
    for (i, c) in key.chars().enumerate() {
        let last = i + 1 == count;
        let encode = matches!(c, '%' | '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
            || c.is_control()
            || (i == 0 && (c == '.' || device))
            || (last && (c == '.' || c == ' '));
        if encode {
            for byte in c.encode_utf8(&mut [0; 4]).bytes() {
                let _ = write!(stem, "%{byte:02X}");
            }
        } else {
            stem.push(c);
        }
    }
    stem
}

/// Save `jpeg` as the photo for `key`, replacing any photo it had.
pub fn save_photo(root: &Path, kind: PhotoKind, key: &str, jpeg: &[u8]) -> Result<()> {
    let path = photo_path(root, kind, key)?;
    fs::create_dir_all(kind_folder(root, kind)).context("Couldn't save the photo")?;
    let tmp = path.with_extension("jpg.tmp");
    fs::write(&tmp, jpeg).context("Couldn't save the photo")?;
    fs::rename(&tmp, &path).context("Couldn't save the photo")
}

pub fn read_photo(root: &Path, kind: PhotoKind, key: &str) -> Option<Vec<u8>> {
    fs::read(photo_path(root, kind, key).ok()?).ok()
}

/// Remove the photo for `key`; having none is fine.
pub fn remove_photo(root: &Path, kind: PhotoKind, key: &str) -> Result<()> {
    // A key too long for a photo can't have one.
    let Ok(path) = photo_path(root, kind, key) else {
        return Ok(());
    };
    match fs::remove_file(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result.context("Couldn't remove the photo"),
    }
}

/// Keep the photo of `from` under `to`; having none is fine.
pub fn rename_photo(root: &Path, kind: PhotoKind, from: &str, to: &str) -> Result<()> {
    // A key too long for a photo can't have one.
    let Ok(from) = photo_path(root, kind, from) else {
        return Ok(());
    };
    if !from.exists() {
        return Ok(());
    }
    let to = photo_path(root, kind, to)?;
    if from == to {
        return Ok(());
    }
    fs::rename(&from, &to).context("Couldn't rename the photo")
}

pub fn list_photos(root: &Path) -> Photos {
    let keys = |kind| {
        let mut keys: Vec<String> = fs::read_dir(kind_folder(root, kind))
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let name = entry.file_name().into_string().ok()?;
                let stem = name.strip_suffix(".jpg")?;
                Some(nfc(&percent_decode_str(stem).decode_utf8().ok()?))
            })
            .collect();
        keys.sort();
        keys
    };
    Photos {
        artists: keys(PhotoKind::Artist),
        genres: keys(PhotoKind::Genre),
        playlists: keys(PhotoKind::Playlist),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use image::{Rgba, RgbaImage};

    use super::*;
    use crate::testutil::jpeg;

    /// `jpeg` with an EXIF segment saying "turn 90° clockwise to show" (orientation 6).
    fn rotated_jpeg(width: u32, height: u32) -> Vec<u8> {
        let plain = jpeg(width, height, [200, 30, 30]);
        let tiff = [
            b"II*\0".as_slice(),
            &8u32.to_le_bytes(),
            &1u16.to_le_bytes(),
            &0x0112u16.to_le_bytes(),
            &3u16.to_le_bytes(),
            &1u32.to_le_bytes(),
            &6u32.to_le_bytes(),
            &0u32.to_le_bytes(),
        ]
        .concat();
        let body = [b"Exif\0\0".as_slice(), &tiff].concat();
        let segment = [&[0xFF, 0xE1][..], &((body.len() + 2) as u16).to_be_bytes(), &body].concat();
        [&plain[..2], &segment, &plain[2..]].concat()
    }

    fn png(path: &Path, width: u32, height: u32, rgba: [u8; 4]) {
        RgbaImage::from_pixel(width, height, Rgba(rgba)).save(path).unwrap();
    }

    fn dimensions(jpeg: &[u8]) -> (u32, u32) {
        let image = image::load_from_memory(jpeg).unwrap();
        (image.width(), image.height())
    }

    #[test]
    fn prepare_photo_shrinks_to_fit_1200() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wide.png");
        png(&path, 3000, 1000, [10, 120, 200, 255]);
        assert_eq!(dimensions(&prepare_photo(&path).unwrap()), (1200, 400));
    }

    #[test]
    fn prepare_photo_never_enlarges() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("small.png");
        png(&path, 40, 30, [10, 120, 200, 255]);
        assert_eq!(dimensions(&prepare_photo(&path).unwrap()), (40, 30));
    }

    #[test]
    fn lobby_keeps_transparency() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.png");
        png(&path, 20, 30, [10, 120, 200, 128]);
        let bytes = prepare_lobby(&path).unwrap();
        assert_eq!(image::guess_format(&bytes).unwrap(), image::ImageFormat::Png);
        let image = image::load_from_memory(&bytes).unwrap();
        assert_eq!((image.width(), image.height()), (20, 30));
        assert_eq!(image.to_rgba8()[(5, 5)].0, [10, 120, 200, 128]);
    }

    #[test]
    fn lobby_shrinks_to_fit_2048() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("big.png");
        png(&path, 3000, 1500, [0, 0, 0, 255]);
        assert_eq!(dimensions(&prepare_lobby(&path).unwrap()), (2048, 1024));
    }

    #[test]
    fn lobby_refuses_a_text_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("note.png");
        fs::write(&path, "not an image").unwrap();
        assert!(prepare_lobby(&path).is_err());
    }

    #[test]
    fn prepare_photo_turns_exif_orientation_upright() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("phone.jpg");
        fs::write(&path, rotated_jpeg(30, 10)).unwrap();
        assert_eq!(dimensions(&prepare_photo(&path).unwrap()), (10, 30));
    }

    #[test]
    fn prepare_photo_puts_transparency_on_white() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("clear.png");
        png(&path, 4, 4, [0, 0, 0, 0]);
        let photo = prepare_photo(&path).unwrap();
        let pixel = image::load_from_memory(&photo).unwrap().to_rgb8()[(0, 0)];
        assert!(pixel.0.iter().all(|&c| c >= 245), "{pixel:?}");
    }

    #[test]
    fn prepare_photo_rejects_non_images() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes.txt");
        fs::write(&path, "not an image").unwrap();
        let error = format!("{:#}", prepare_photo(&path).unwrap_err());
        assert!(error.starts_with("Couldn't open that image: "), "{error}");
    }

    #[test]
    fn photo_keys_ignore_case_and_composition() {
        assert_eq!(photo_key("Yoshimoto Ojisan"), "yoshimoto ojisan");
        // 바다 decomposed into letters, as macOS stores file names.
        assert_eq!(photo_key("\u{1107}\u{1161}\u{1103}\u{1161}"), "바다");
    }

    #[test]
    fn photo_file_names_are_safe_and_reversible() {
        let dir = tempfile::tempdir().unwrap();
        let cases = [
            ("con", "%63on"),
            ("con.live", "%63on.live"),
            ("ac/dc", "ac%2Fdc"),
            ("..", "%2E%2E"),
            ("end.", "end%2E"),
            ("ヨルシカ", "ヨルシカ"),
        ];
        for (key, stem) in cases {
            let path = photo_path(dir.path(), PhotoKind::Artist, key).unwrap();
            assert_eq!(path.file_stem().unwrap().to_str().unwrap(), stem);
            save_photo(dir.path(), PhotoKind::Artist, key, b"jpeg").unwrap();
        }
        let mut keys: Vec<_> = cases.iter().map(|(key, _)| key.to_string()).collect();
        keys.sort();
        assert_eq!(list_photos(dir.path()).artists, keys);
    }

    #[test]
    fn too_long_photo_names_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let error = photo_path(dir.path(), PhotoKind::Genre, &"a".repeat(201)).unwrap_err();
        assert_eq!(error.to_string(), "That name is too long for a photo");
    }

    #[test]
    fn photo_files_save_read_rename_remove_and_list() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        save_photo(root, PhotoKind::Artist, "yorushika", b"artist").unwrap();
        save_photo(root, PhotoKind::Genre, "j-pop", b"genre").unwrap();
        save_photo(root, PhotoKind::Playlist, "rainy days", b"playlist").unwrap();
        assert_eq!(
            list_photos(root),
            Photos {
                artists: vec!["yorushika".into()],
                genres: vec!["j-pop".into()],
                playlists: vec!["rainy days".into()],
            }
        );
        assert_eq!(read_photo(root, PhotoKind::Genre, "j-pop").as_deref(), Some(&b"genre"[..]));

        rename_photo(root, PhotoKind::Playlist, "rainy days", "rainy nights").unwrap();
        assert_eq!(list_photos(root).playlists, ["rainy nights"]);
        assert_eq!(read_photo(root, PhotoKind::Playlist, "rainy days"), None);

        remove_photo(root, PhotoKind::Artist, "yorushika").unwrap();
        assert!(list_photos(root).artists.is_empty());
        remove_photo(root, PhotoKind::Artist, "yorushika").unwrap();
        rename_photo(root, PhotoKind::Genre, "rock", "pop").unwrap();
    }
}
