//! Writing title, artist, album and genre into a file's tags.

use std::fs::File;
use std::path::Path;

use anyhow::{Context, Result, bail};
use lofty::aac::AacFile;
use lofty::config::{ParseOptions, WriteOptions};
use lofty::file::FileType;
use lofty::flac::FlacFile;
use lofty::iff::wav::WavFile;
use lofty::mp4::Mp4File;
use lofty::mpeg::MpegFile;
use lofty::ogg::{OpusFile, SpeexFile, VorbisFile};
use lofty::prelude::*;
use lofty::probe::Probe;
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
/// in the file (other fields, other tags, covers, …) is kept. Returns the
/// file's metadata as read back afterwards.
pub fn write_tags(path: &Path, edit: &TagEdit) -> Result<TrackMeta> {
    let shown = Probe::open(path)
        .and_then(|probe| probe.options(ParseOptions::new().read_properties(false)).read())
        .context("Couldn't read tags")?;
    // A file without a main tag yet gets one copied from the tag it was shown
    // with (see `read_meta`), so editing one field doesn't hide the others.
    // Its pictures stay where they are.
    let seed = || {
        let mut tag = Tag::new(shown.primary_tag_type());
        let old = shown.primary_tag().or_else(|| shown.first_tag());
        for item in old.into_iter().flat_map(Tag::items) {
            tag.push(item.clone());
        }
        tag
    };
    // Each format's own tag, not lofty's format-independent `Tag`: converting
    // to that drops fields it has no name for, like TIDAL Downloader's
    // TIDAL_GUID in FLAC files.
    match shown.file_type() {
        FileType::Flac => rewrite(
            path,
            edit,
            seed,
            FlacFile::remove_vorbis_comments,
            FlacFile::set_vorbis_comments,
        ),
        FileType::Mpeg => rewrite(path, edit, seed, MpegFile::remove_id3v2, MpegFile::set_id3v2),
        FileType::Aac => rewrite(path, edit, seed, AacFile::remove_id3v2, AacFile::set_id3v2),
        FileType::Wav => rewrite(path, edit, seed, WavFile::remove_id3v2, WavFile::set_id3v2),
        FileType::Mp4 => rewrite(path, edit, seed, Mp4File::remove_ilst, Mp4File::set_ilst),
        FileType::Vorbis => rewrite(
            path,
            edit,
            seed,
            |file: &mut VorbisFile| Some(file.remove_vorbis_comments()),
            VorbisFile::set_vorbis_comments,
        ),
        FileType::Opus => rewrite(
            path,
            edit,
            seed,
            |file: &mut OpusFile| Some(file.remove_vorbis_comments()),
            OpusFile::set_vorbis_comments,
        ),
        FileType::Speex => rewrite(
            path,
            edit,
            seed,
            |file: &mut SpeexFile| Some(file.remove_vorbis_comments()),
            SpeexFile::set_vorbis_comments,
        ),
        other => bail!("Editing {other:?} files isn't supported"),
    }?;
    Ok(read_meta(path))
}

/// Read the file as format `F`, apply `edit` to its main tag `T` (`take`n
/// out, or made from `seed` when there is none, then `put` back) and save the
/// file with everything else it holds.
fn rewrite<F: AudioFile, T: Accessor + From<Tag>>(
    path: &Path,
    edit: &TagEdit,
    seed: impl FnOnce() -> Tag,
    take: fn(&mut F) -> Option<T>,
    put: fn(&mut F, T) -> Option<T>,
) -> Result<()> {
    let options = ParseOptions::new().read_properties(false);
    let read = || -> Result<F> { Ok(F::read_from(&mut File::open(path)?, options)?) };
    let mut file = read().context("Couldn't read tags")?;
    let mut tag = take(&mut file).unwrap_or_else(|| seed().into());
    apply(&mut tag, edit.title.as_deref(), T::set_title, T::remove_title);
    apply(&mut tag, edit.artist.as_deref(), T::set_artist, T::remove_artist);
    apply(&mut tag, edit.album.as_deref(), T::set_album, T::remove_album);
    apply(&mut tag, edit.genre.as_deref(), T::set_genre, T::remove_genre);
    put(&mut file, tag);
    file.save_to_path(path, WriteOptions::default())
        .context("Couldn't save tags")
}

/// `None` keeps the field, blank text removes it, anything else sets it trimmed.
fn apply<T>(tag: &mut T, value: Option<&str>, set: fn(&mut T, String), remove: fn(&mut T)) {
    match value.map(str::trim) {
        None => {}
        Some("") => remove(tag),
        Some(text) => set(tag, text.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use lofty::config::ParseOptions;
    use lofty::flac::FlacFile;
    use lofty::iff::wav::RiffInfoList;
    use lofty::ogg::OggPictureStorage;
    use lofty::ogg::tag::VorbisComments;
    use lofty::picture::{MimeType, Picture, PictureType};
    use lofty::tag::TagType;

    use super::*;
    use crate::testutil::{TestTags, solid_png, tag, write_flac, write_wav};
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

    fn flac_file(path: &Path) -> FlacFile {
        FlacFile::read_from(&mut fs::File::open(path).unwrap(), ParseOptions::new()).unwrap()
    }

    #[test]
    fn keeps_fields_it_does_not_edit_even_unknown_ones() {
        // TIDAL Downloader recognises its FLAC downloads by these two fields.
        let dir = tempfile::tempdir().unwrap();
        let flac = dir.path().join("a.flac");
        write_flac(&flac, 1.0);
        let mut comments = VorbisComments::default();
        comments.set_title("A".into());
        comments.insert("TIDAL_GUID".into(), "e907ac6f-aeeb".into());
        comments.insert("TIDAL_META".into(), r#"{"trackId":502075610}"#.into());
        comments.save_to_path(&flac, WriteOptions::default()).unwrap();

        write_tags(
            &flac,
            &TagEdit {
                genre: Some("J-Rock".into()),
                ..edit()
            },
        )
        .unwrap();

        let comments = flac_file(&flac).remove_vorbis_comments().unwrap();
        assert_eq!(comments.get("TIDAL_GUID"), Some("e907ac6f-aeeb"));
        assert_eq!(comments.get("TIDAL_META"), Some(r#"{"trackId":502075610}"#));
        assert_eq!(
            (comments.title().as_deref(), comments.genre().as_deref()),
            (Some("A"), Some("J-Rock"))
        );
    }

    #[test]
    fn flac_pictures_are_kept_once() {
        let dir = tempfile::tempdir().unwrap();
        let flac = dir.path().join("a.flac");
        write_flac(&flac, 1.0);
        let mut original = Tag::new(TagType::VorbisComments);
        original.set_title("A".into());
        original.push_picture(
            Picture::unchecked(solid_png(4, [1, 2, 3]))
                .pic_type(PictureType::CoverFront)
                .mime_type(MimeType::Png)
                .build(),
        );
        original.save_to_path(&flac, WriteOptions::default()).unwrap();

        write_tags(
            &flac,
            &TagEdit {
                title: Some("B".into()),
                ..edit()
            },
        )
        .unwrap();

        assert_eq!(read_meta(&flac).title, "B");
        assert_eq!(flac_file(&flac).pictures().len(), 1);
        assert_eq!(find_cover(&flac).unwrap().data, solid_png(4, [1, 2, 3]));
    }

    #[test]
    fn a_file_tagged_only_in_another_format_keeps_its_fields() {
        // Audacity's WAV exports carry RIFF INFO only. The main tag the edit
        // adds starts as a copy, so changing the genre hides nothing.
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("a.wav");
        write_wav(&wav, 0.2, 440.0);
        let mut info = RiffInfoList::default();
        info.set_title("Riff Title".into());
        info.set_artist("Riff Artist".into());
        info.set_album("Riff Album".into());
        info.save_to_path(&wav, WriteOptions::default()).unwrap();

        let meta = write_tags(
            &wav,
            &TagEdit {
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
                meta.genre.as_deref()
            ),
            ("Riff Title", Some("Riff Artist"), Some("Riff Album"), Some("Rock"))
        );
    }
}
