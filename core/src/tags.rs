//! Writing title, artist, album and genre, and the cover, into a file's tags.

use std::fs::File;
use std::path::Path;

use anyhow::{Context, Result, bail};
use lofty::aac::AacFile;
use lofty::config::{ParseOptions, WriteOptions};
use lofty::file::FileType;
use lofty::flac::FlacFile;
use lofty::id3::v2::{Frame, Id3v2Tag};
use lofty::iff::wav::WavFile;
use lofty::mp4::{Ilst, Mp4File};
use lofty::mpeg::MpegFile;
use lofty::ogg::tag::VorbisComments;
use lofty::ogg::{OggPictureStorage, OpusFile, SpeexFile, VorbisFile};
use lofty::picture::{MimeType, Picture, PictureType};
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
    change_tags(path, Fields(edit))?;
    Ok(read_meta(path))
}

/// Put `jpeg` in as the file's cover, or take the cover out (`None`), keeping
/// everything else. Returns whether the file changed.
pub fn write_cover(path: &Path, jpeg: Option<&[u8]>) -> Result<bool> {
    let picture = jpeg.map(|data| {
        Picture::unchecked(data.to_vec())
            .pic_type(PictureType::CoverFront)
            .mime_type(MimeType::Jpeg)
            .build()
    });
    change_tags(path, Cover(picture))
}

/// Read the file through its format's own main tag, let `change` work on that
/// tag, and save the file with everything else it holds if `change` asks to.
fn change_tags(path: &Path, change: impl TagChange) -> Result<bool> {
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
        FileType::Flac => rewrite_file(path, |file: &mut FlacFile| {
            // FLAC keeps its pictures beside the comments. Moving them into the
            // comments puts every picture within the change's reach; they're
            // written back as picture blocks either way.
            let pictures = file.remove_pictures();
            let (take, put) = (FlacFile::remove_vorbis_comments, FlacFile::set_vorbis_comments);
            with_main_tag(file, seed, take, put, |comments| {
                for (picture, info) in pictures {
                    comments
                        .insert_picture(picture, Some(info))
                        .context("Couldn't keep a picture")?;
                }
                change.apply(comments)
            })
        }),
        FileType::Mpeg => rewrite_file(path, |file: &mut MpegFile| {
            with_main_tag(file, seed, MpegFile::remove_id3v2, MpegFile::set_id3v2, |tag| {
                change.apply(tag)
            })
        }),
        FileType::Aac => rewrite_file(path, |file: &mut AacFile| {
            with_main_tag(file, seed, AacFile::remove_id3v2, AacFile::set_id3v2, |tag| {
                change.apply(tag)
            })
        }),
        FileType::Wav => rewrite_file(path, |file: &mut WavFile| {
            with_main_tag(file, seed, WavFile::remove_id3v2, WavFile::set_id3v2, |tag| {
                change.apply(tag)
            })
        }),
        FileType::Mp4 => rewrite_file(path, |file: &mut Mp4File| {
            with_main_tag(file, seed, Mp4File::remove_ilst, Mp4File::set_ilst, |tag| {
                change.apply(tag)
            })
        }),
        FileType::Vorbis => rewrite_file(path, |file: &mut VorbisFile| {
            let take = |file: &mut VorbisFile| Some(file.remove_vorbis_comments());
            with_main_tag(file, seed, take, VorbisFile::set_vorbis_comments, |tag| {
                change.apply(tag)
            })
        }),
        FileType::Opus => rewrite_file(path, |file: &mut OpusFile| {
            let take = |file: &mut OpusFile| Some(file.remove_vorbis_comments());
            with_main_tag(file, seed, take, OpusFile::set_vorbis_comments, |tag| {
                change.apply(tag)
            })
        }),
        FileType::Speex => rewrite_file(path, |file: &mut SpeexFile| {
            let take = |file: &mut SpeexFile| Some(file.remove_vorbis_comments());
            with_main_tag(file, seed, take, SpeexFile::set_vorbis_comments, |tag| {
                change.apply(tag)
            })
        }),
        other => bail!("Editing {other:?} files isn't supported"),
    }
}

/// Read the file as format `F`, let `change` work on it, and save it if
/// `change` returns true. Returns whether it was saved.
fn rewrite_file<F: AudioFile>(
    path: &Path,
    change: impl FnOnce(&mut F) -> Result<bool>,
) -> Result<bool> {
    let options = ParseOptions::new().read_properties(false);
    let read = || -> Result<F> { Ok(F::read_from(&mut File::open(path)?, options)?) };
    let mut file = read().context("Couldn't read tags")?;
    if !change(&mut file)? {
        return Ok(false);
    }
    file.save_to_path(path, WriteOptions::default())
        .context("Couldn't save tags")?;
    Ok(true)
}

/// Run `change` on the file's main tag `T`: `take`n out, or made from `seed`
/// when there is none, then `put` back.
fn with_main_tag<F, T: From<Tag>>(
    file: &mut F,
    seed: impl FnOnce() -> Tag,
    take: impl FnOnce(&mut F) -> Option<T>,
    put: fn(&mut F, T) -> Option<T>,
    change: impl FnOnce(&mut T) -> Result<bool>,
) -> Result<bool> {
    let mut tag = take(file).unwrap_or_else(|| seed().into());
    let changed = change(&mut tag);
    put(file, tag);
    changed
}

/// A change to a file's main tag. A trait rather than a closure, because the
/// tag's type depends on the file's format.
trait TagChange {
    /// Returns whether the file needs saving.
    fn apply<T: Accessor + Pictures>(self, tag: &mut T) -> Result<bool>;
}

struct Fields<'a>(&'a TagEdit);

impl TagChange for Fields<'_> {
    fn apply<T: Accessor + Pictures>(self, tag: &mut T) -> Result<bool> {
        let edit = self.0;
        apply(tag, edit.title.as_deref(), T::set_title, T::remove_title);
        apply(tag, edit.artist.as_deref(), T::set_artist, T::remove_artist);
        apply(tag, edit.album.as_deref(), T::set_album, T::remove_album);
        apply(tag, edit.genre.as_deref(), T::set_genre, T::remove_genre);
        Ok(true)
    }
}

/// `None` keeps the field, blank text removes it, anything else sets it trimmed.
fn apply<T>(tag: &mut T, value: Option<&str>, set: fn(&mut T, String), remove: fn(&mut T)) {
    match value.map(str::trim) {
        None => {}
        Some("") => remove(tag),
        Some(text) => set(tag, text.to_string()),
    }
}

/// The new cover, or `None` to take the cover out.
struct Cover(Option<Picture>);

impl TagChange for Cover {
    fn apply<T: Accessor + Pictures>(self, tag: &mut T) -> Result<bool> {
        let had_cover = tag.remove_cover();
        match self.0 {
            Some(picture) => tag.add_cover(picture).map(|()| true),
            None => Ok(had_cover),
        }
    }
}

/// Picture types that count as the cover: many taggers store covers as "other".
const COVER_TYPES: [PictureType; 2] = [PictureType::CoverFront, PictureType::Other];

/// The pictures in a main tag.
trait Pictures {
    /// Remove the cover pictures; returns whether there were any.
    fn remove_cover(&mut self) -> bool;
    fn add_cover(&mut self, picture: Picture) -> Result<()>;
}

impl Pictures for Id3v2Tag {
    fn remove_cover(&mut self) -> bool {
        let is_cover = |frame: &Frame| {
            matches!(frame, Frame::Picture(f) if COVER_TYPES.contains(&f.picture.pic_type()))
        };
        let had_cover = (&*self).into_iter().any(is_cover);
        for kind in COVER_TYPES {
            self.remove_picture_type(kind);
        }
        had_cover
    }

    fn add_cover(&mut self, picture: Picture) -> Result<()> {
        self.insert_picture(picture);
        Ok(())
    }
}

impl Pictures for VorbisComments {
    fn remove_cover(&mut self) -> bool {
        let is_cover = |(picture, _): &(Picture, _)| COVER_TYPES.contains(&picture.pic_type());
        let had_cover = self.pictures().iter().any(is_cover);
        for kind in COVER_TYPES {
            self.remove_picture_type(kind);
        }
        had_cover
    }

    fn add_cover(&mut self, picture: Picture) -> Result<()> {
        self.insert_picture(picture, None)
            .context("Couldn't add the picture")?;
        Ok(())
    }
}

impl Pictures for Ilst {
    /// MP4 pictures have no type, so all of them are the cover.
    fn remove_cover(&mut self) -> bool {
        let had_cover = self.pictures().is_some_and(|mut pictures| pictures.next().is_some());
        self.remove_pictures();
        had_cover
    }

    fn add_cover(&mut self, picture: Picture) -> Result<()> {
        self.insert_picture(picture);
        Ok(())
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
    use crate::testutil::{TestTags, jpeg, solid_png, tag, write_flac, write_wav};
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

    /// A FLAC from TIDAL Downloader: its fields, a front cover and a back cover.
    fn tidal_flac(path: &Path) {
        write_flac(path, 1.0);
        let mut flac = flac_file(path);
        let mut comments = VorbisComments::default();
        comments.set_title("A".into());
        comments.insert("TIDAL_GUID".into(), "g-1".into());
        comments.insert("TIDAL_META".into(), r#"{"trackId":1}"#.into());
        flac.set_vorbis_comments(comments);
        let pictures = [
            (PictureType::CoverFront, [200, 0, 0]),
            (PictureType::CoverBack, [0, 0, 200]),
        ];
        for (kind, rgb) in pictures {
            let picture = Picture::unchecked(solid_png(4, rgb))
                .pic_type(kind)
                .mime_type(MimeType::Png)
                .build();
            flac.insert_picture(picture, None).unwrap();
        }
        flac.save_to_path(path, WriteOptions::default()).unwrap();
    }

    /// Every picture in a FLAC: its picture blocks and any in its comments.
    fn flac_pictures(path: &Path) -> Vec<(PictureType, Vec<u8>)> {
        let flac = flac_file(path);
        let comments = flac.vorbis_comments().map(|c| c.pictures()).unwrap_or_default();
        flac.pictures()
            .iter()
            .chain(comments)
            .map(|(picture, _)| (picture.pic_type(), picture.data().to_vec()))
            .collect()
    }

    #[test]
    fn cover_replaces_front_cover_keeping_tidal_fields_and_back_cover() {
        let dir = tempfile::tempdir().unwrap();
        let flac = dir.path().join("a.flac");
        tidal_flac(&flac);
        let new = jpeg(8, 8, [0, 200, 0]);

        assert!(write_cover(&flac, Some(&new)).unwrap());

        let comments = flac_file(&flac).remove_vorbis_comments().unwrap();
        assert_eq!(comments.get("TIDAL_GUID"), Some("g-1"));
        assert_eq!(comments.get("TIDAL_META"), Some(r#"{"trackId":1}"#));
        assert_eq!(comments.title().as_deref(), Some("A"));
        let pictures = flac_pictures(&flac);
        let is_front = |(kind, _): &&(PictureType, Vec<u8>)| *kind == PictureType::CoverFront;
        let fronts: Vec<_> = pictures.iter().filter(is_front).collect();
        assert_eq!(fronts.len(), 1);
        assert_eq!(fronts[0].1, new);
        assert!(pictures.contains(&(PictureType::CoverBack, solid_png(4, [0, 0, 200]))));
        assert_eq!(find_cover(&flac).unwrap().data, new);
    }

    #[test]
    fn removing_the_cover_keeps_other_pictures() {
        let dir = tempfile::tempdir().unwrap();
        let flac = dir.path().join("a.flac");
        tidal_flac(&flac);

        assert!(write_cover(&flac, None).unwrap());

        assert_eq!(flac_pictures(&flac), [(PictureType::CoverBack, solid_png(4, [0, 0, 200]))]);
        assert_eq!(read_meta(&flac).title, "A");
    }

    #[test]
    fn removing_without_a_cover_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let flac = dir.path().join("a.flac");
        write_flac(&flac, 1.0);
        let before = fs::read(&flac).unwrap();

        assert!(!write_cover(&flac, None).unwrap());

        assert_eq!(fs::read(&flac).unwrap(), before);
    }

    #[test]
    fn wav_cover_can_be_set_and_removed() {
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
        let new = jpeg(8, 8, [0, 200, 0]);

        assert!(write_cover(&wav, Some(&new)).unwrap());
        assert_eq!(find_cover(&wav).unwrap().data, new);
        assert_eq!(read_meta(&wav).title, "A");

        assert!(write_cover(&wav, None).unwrap());
        assert_eq!(find_cover(&wav), None);
    }

    #[test]
    fn an_untyped_cover_counts_as_the_cover() {
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("a.wav");
        write_wav(&wav, 0.2, 440.0);
        tag(
            &wav,
            &TestTags {
                title: Some("A"),
                pictures: vec![(PictureType::Other, solid_png(4, [9, 9, 9]))],
                ..Default::default()
            },
        );
        let new = jpeg(8, 8, [0, 200, 0]);

        assert!(write_cover(&wav, Some(&new)).unwrap());

        assert_eq!(find_cover(&wav).unwrap().data, new);
        let file = lofty::read_from_path(&wav).unwrap();
        let untyped = file.tags().iter().flat_map(|t| t.pictures());
        assert_eq!(untyped.filter(|p| p.pic_type() == PictureType::Other).count(), 0);
    }
}
