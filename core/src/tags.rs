//! Writing title, artist, album and genre into a file's tags.

use std::path::Path;

use anyhow::{Context, Result};
use lofty::config::WriteOptions;
use lofty::prelude::*;
use lofty::tag::Tag;
use serde::Deserialize;

use crate::library::{TrackMeta, read_meta};

/// Fields to change. `None` leaves a field as it is; a blank string removes it.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TagEdit {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub genre: Option<String>,
}

/// Apply `edit` to the file's main tag and save it in place. Everything else
/// in the tag (track numbers, covers, …) is kept. Returns the file's metadata
/// as read back afterwards.
pub fn write_tags(path: &Path, edit: &TagEdit) -> Result<TrackMeta> {
    let mut file = lofty::read_from_path(path).context("Couldn't read tags")?;
    if file.primary_tag().is_none() {
        file.insert_tag(Tag::new(file.primary_tag_type()));
    }
    let tag = file
        .primary_tag_mut()
        .expect("a primary tag exists or was just inserted");
    apply(tag, edit.title.as_deref(), Tag::set_title, Tag::remove_title);
    apply(tag, edit.artist.as_deref(), Tag::set_artist, Tag::remove_artist);
    apply(tag, edit.album.as_deref(), Tag::set_album, Tag::remove_album);
    apply(tag, edit.genre.as_deref(), Tag::set_genre, Tag::remove_genre);
    file.save_to_path(path, WriteOptions::default())
        .context("Couldn't save tags")?;
    Ok(read_meta(path))
}

/// `None` keeps the field, blank text removes it, anything else sets it trimmed.
fn apply(tag: &mut Tag, value: Option<&str>, set: fn(&mut Tag, String), remove: fn(&mut Tag)) {
    match value.map(str::trim) {
        None => {}
        Some("") => remove(tag),
        Some(text) => set(tag, text.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use lofty::picture::PictureType;

    use super::*;
    use crate::testutil::{TestTags, solid_png, tag, write_wav};
    use crate::{find_cover, read_meta};

    fn edit() -> TagEdit {
        TagEdit::default()
    }

    #[test]
    fn sets_changed_fields_and_keeps_the_rest() {
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("a.wav");
        write_wav(&wav, 0.2, 440.0);
        tag(
            &wav,
            &TestTags {
                title: Some("A"),
                artist: Some("B"),
                album: Some("C"),
                track: Some(3),
                pictures: vec![(PictureType::CoverFront, solid_png(4, [1, 2, 3]))],
                ..Default::default()
            },
        );

        let meta = write_tags(
            &wav,
            &TagEdit {
                artist: Some("New".into()),
                genre: Some("Rock".into()),
                ..edit()
            },
        )
        .unwrap();
        assert_eq!(
            (
                meta.title.as_str(),
                meta.artist.as_deref(),
                meta.album.as_deref(),
                meta.genre.as_deref(),
                meta.track_no
            ),
            ("A", Some("New"), Some("C"), Some("Rock"), Some(3))
        );
        assert_eq!(find_cover(&wav).unwrap().data, solid_png(4, [1, 2, 3]));
    }

    #[test]
    fn blank_removes_and_values_are_trimmed() {
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("a.wav");
        write_wav(&wav, 0.2, 440.0);
        tag(
            &wav,
            &TestTags {
                title: Some("A"),
                album: Some("C"),
                ..Default::default()
            },
        );

        let meta = write_tags(
            &wav,
            &TagEdit {
                album: Some("  ".into()),
                genre: Some(" Rock ".into()),
                ..edit()
            },
        )
        .unwrap();
        assert_eq!((meta.album, meta.genre.as_deref()), (None, Some("Rock")));
    }

    #[test]
    fn untagged_file_gets_a_tag() {
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("plain.wav");
        write_wav(&wav, 0.2, 440.0);

        let meta = write_tags(
            &wav,
            &TagEdit {
                title: Some("Hello".into()),
                ..edit()
            },
        )
        .unwrap();
        assert_eq!(meta.title, "Hello");
        assert_eq!(read_meta(&wav).title, "Hello");
    }

    #[test]
    fn unicode_values_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("곡.wav");
        write_wav(&wav, 0.2, 440.0);

        let meta = write_tags(
            &wav,
            &TagEdit {
                artist: Some("ヨルシカ".into()),
                genre: Some("발라드".into()),
                ..edit()
            },
        )
        .unwrap();
        assert_eq!(
            (meta.artist.as_deref(), meta.genre.as_deref()),
            (Some("ヨルシカ"), Some("발라드"))
        );
    }

    #[test]
    fn read_only_file_is_an_error_and_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("a.wav");
        write_wav(&wav, 0.2, 440.0);
        tag(
            &wav,
            &TestTags {
                title: Some("A"),
                ..Default::default()
            },
        );
        let mut permissions = fs::metadata(&wav).unwrap().permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&wav, permissions.clone()).unwrap();

        let result = write_tags(
            &wav,
            &TagEdit {
                title: Some("B".into()),
                ..edit()
            },
        );
        assert!(result.is_err());
        assert_eq!(read_meta(&wav).title, "A");

        // Let the temp dir be deleted again.
        #[allow(clippy::permissions_set_readonly_false)]
        permissions.set_readonly(false);
        fs::set_permissions(&wav, permissions).unwrap();
    }
}
