//! Cover art for a track: embedded in its tags, else an image file next to it.

use std::fs;
use std::path::Path;

use lofty::picture::{Picture, PictureType};
use lofty::prelude::*;

/// Folder image names, most preferred first, matched case-insensitively.
const FOLDER_NAMES: &[&str] = &["cover", "folder", "front", "album"];
const FOLDER_EXTENSIONS: &[(&str, &str)] = &[
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("png", "image/png"),
];

#[derive(Clone, Debug, PartialEq)]
pub struct Cover {
    pub data: Vec<u8>,
    pub mime: String,
}

/// The embedded front cover (else an embedded picture of type "other", as many
/// taggers store covers), else a `cover`/`folder`/`front`/`album` image in the
/// track's folder, else any embedded picture (a back cover, say).
pub fn find_cover(track: &Path) -> Option<Cover> {
    let pictures = embedded_pictures(track);
    let of_type = |kind: PictureType| pictures.iter().find(|p| p.pic_type() == kind);
    of_type(PictureType::CoverFront)
        .or_else(|| of_type(PictureType::Other))
        .map(cover_of)
        .or_else(|| folder_cover(track))
        .or_else(|| pictures.first().map(cover_of))
}

fn embedded_pictures(track: &Path) -> Vec<Picture> {
    let Ok(file) = lofty::read_from_path(track) else {
        return Vec::new();
    };
    file.tags().iter().flat_map(|t| t.pictures()).cloned().collect()
}

fn cover_of(picture: &Picture) -> Cover {
    let data = picture.data().to_vec();
    let mime = match picture.mime_type() {
        Some(mime) => mime.as_str().to_string(),
        None => sniff_mime(&data).to_string(),
    };
    Cover { data, mime }
}

fn folder_cover(track: &Path) -> Option<Cover> {
    let mut candidates: Vec<_> = fs::read_dir(track.parent()?)
        .ok()?
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let path = entry.path();
            let stem = path.file_stem()?.to_str()?.to_lowercase();
            let ext = path.extension()?.to_str()?.to_lowercase();
            let rank = FOLDER_NAMES.iter().position(|n| *n == stem)?;
            let (_, mime) = FOLDER_EXTENSIONS.iter().find(|(e, _)| *e == ext)?;
            Some((rank, path, *mime))
        })
        .collect();
    candidates.sort();
    let (_, path, mime) = candidates.into_iter().next()?;
    Some(Cover {
        data: fs::read(path).ok()?,
        mime: mime.to_string(),
    })
}

fn sniff_mime(data: &[u8]) -> &'static str {
    if data.starts_with(b"\x89PNG") {
        "image/png"
    } else if data.starts_with(b"\xFF\xD8") {
        "image/jpeg"
    } else {
        "application/octet-stream"
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use lofty::picture::PictureType;

    use super::*;
    use crate::testutil::{TestTags, solid_png, tag, write_wav};

    const JPEG: &[u8] = b"\xFF\xD8\xFF\xE0 not really a jpeg";

    fn with_pictures(path: &Path, pictures: Vec<(PictureType, Vec<u8>)>) {
        write_wav(path, 0.2, 440.0);
        tag(
            path,
            &TestTags {
                title: Some("x"),
                pictures,
                ..Default::default()
            },
        );
    }

    #[test]
    fn embedded_front_cover_beats_folder_image() {
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("a.wav");
        let png = solid_png(4, [1, 2, 3]);
        with_pictures(&wav, vec![(PictureType::CoverFront, png.clone())]);
        fs::write(dir.path().join("cover.jpg"), JPEG).unwrap();

        let cover = find_cover(&wav).unwrap();
        assert_eq!((cover.mime.as_str(), cover.data), ("image/png", png));
    }

    #[test]
    fn front_cover_preferred_over_other_pictures() {
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("a.wav");
        let png = solid_png(4, [1, 2, 3]);
        with_pictures(
            &wav,
            vec![
                (PictureType::Other, JPEG.to_vec()),
                (PictureType::CoverFront, png.clone()),
            ],
        );
        assert_eq!(find_cover(&wav).unwrap().data, png);
    }

    #[test]
    fn folder_image_beats_pictures_that_arent_covers() {
        // After Remove photo, a back cover mustn't stand in for the album's picture.
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("a.wav");
        with_pictures(&wav, vec![(PictureType::CoverBack, solid_png(4, [1, 2, 3]))]);
        fs::write(dir.path().join("folder.jpg"), JPEG).unwrap();

        assert_eq!(find_cover(&wav).unwrap().data, JPEG);
    }

    #[test]
    fn any_picture_when_there_is_nothing_better() {
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("a.wav");
        let png = solid_png(4, [1, 2, 3]);
        with_pictures(&wav, vec![(PictureType::CoverBack, png.clone())]);

        assert_eq!(find_cover(&wav).unwrap().data, png);
    }

    #[test]
    fn folder_image_case_insensitive() {
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("a.wav");
        write_wav(&wav, 0.2, 440.0);
        fs::write(dir.path().join("Folder.JPG"), JPEG).unwrap();

        let cover = find_cover(&wav).unwrap();
        assert_eq!((cover.mime.as_str(), cover.data.as_slice()), ("image/jpeg", JPEG));
    }

    #[test]
    fn none_when_no_cover() {
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("a.wav");
        write_wav(&wav, 0.2, 440.0);
        fs::write(dir.path().join("notes.png.txt"), b"x").unwrap();
        assert_eq!(find_cover(&wav), None);
    }

    #[test]
    fn cover_in_unicode_folder() {
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("앨범/곡.wav");
        write_wav(&wav, 0.2, 440.0);
        fs::write(dir.path().join("앨범/cover.png"), solid_png(4, [9, 9, 9])).unwrap();
        assert_eq!(find_cover(&wav).unwrap().mime, "image/png");
    }
}
