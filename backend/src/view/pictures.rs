//! What picture an album, artist, genre or playlist shows (pictures.js): its
//! own photo, else covers of its songs.

use std::collections::HashSet;

use music_core::TrackId;

use crate::view::groups::{AlbumGroup, ArtistGroup, GenreGroup, GroupKind, Grouping, non_blank};
use crate::view::playlists::PlaylistGroup;
use crate::view::songs::ShownTrack;
use crate::view::text::name_key;

/// The keys of the photos that exist, by kind.
#[derive(Clone, Debug, Default)]
pub struct PhotoKeys {
    pub artists: HashSet<String>,
    pub genres: HashSet<String>,
    pub playlists: HashSet<String>,
}

impl PhotoKeys {
    fn of(&self, kind: GroupKind) -> Option<&HashSet<String>> {
        match kind {
            GroupKind::Artists => Some(&self.artists),
            GroupKind::Genres => Some(&self.genres),
            GroupKind::Playlists => Some(&self.playlists),
            GroupKind::Albums => None,
        }
    }
}

/// A group's picture: round (artists) or square, its photo's key, and the
/// songs whose covers stand in for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub round: bool,
    pub photo: Option<String>,
    pub covers: Vec<TrackId>,
}

/// A group that shows a picture.
pub trait Pictured: Grouping {
    const KIND: GroupKind;
    /// The songs whose covers stand in when it has no photo (or behind it).
    fn covers(&self) -> Vec<TrackId>;
}

impl Pictured for AlbumGroup {
    const KIND: GroupKind = GroupKind::Albums;
    fn covers(&self) -> Vec<TrackId> {
        vec![self.cover_id]
    }
}

impl Pictured for ArtistGroup {
    const KIND: GroupKind = GroupKind::Artists;
    fn covers(&self) -> Vec<TrackId> {
        vec![self.cover_id]
    }
}

impl Pictured for GenreGroup {
    const KIND: GroupKind = GroupKind::Genres;
    fn covers(&self) -> Vec<TrackId> {
        Vec::new()
    }
}

impl Pictured for PlaylistGroup {
    const KIND: GroupKind = GroupKind::Playlists;
    fn covers(&self) -> Vec<TrackId> {
        self.cover_ids.clone()
    }
}

pub fn picture_of<G: Pictured>(group: &G, photos: &PhotoKeys) -> Picture {
    // A group's spellings differ only in case or Unicode form: its photo is under its name's key.
    let key = name_key(group.name());
    let photo = photos.of(G::KIND).filter(|keys| keys.contains(&key)).map(|_| key);
    Picture { round: G::KIND == GroupKind::Artists, photo, covers: group.covers() }
}

/// Covers for a playlist without a photo: the first song of each of four
/// different albums (by their shown names); with fewer albums, the first
/// song; with none, nothing.
pub fn mosaic_ids(tracks: &[ShownTrack]) -> Vec<TrackId> {
    let mut albums = HashSet::new();
    let mut firsts = Vec::new();
    for t in tracks {
        let album_artist = non_blank(t.album_artist.as_deref()).or(non_blank(t.artist.as_deref()));
        let album = (name_key(non_blank(t.album.as_deref()).unwrap_or("")), name_key(album_artist.unwrap_or("")));
        if albums.insert(album) {
            firsts.push(t.track.id);
            if firsts.len() == 4 {
                return firsts;
            }
        }
    }
    tracks.first().map(|t| vec![t.track.id]).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn photos(artists: &[&str], genres: &[&str], playlists: &[&str]) -> PhotoKeys {
        let set = |keys: &[&str]| keys.iter().map(|k| k.to_string()).collect();
        PhotoKeys { artists: set(artists), genres: set(genres), playlists: set(playlists) }
    }

    fn none() -> PhotoKeys {
        PhotoKeys::default()
    }

    fn artist(name: &str, names: &[&str], cover_id: TrackId) -> ArtistGroup {
        ArtistGroup { key: name_key(name), name: name.into(), names: names.iter().map(|n| n.to_string()).collect(), track_ids: vec![cover_id], album_count: 1, cover_id }
    }

    fn playlist(name: &str, cover_ids: Vec<TrackId>) -> PlaylistGroup {
        PlaylistGroup { name: name.into(), key: name_key(name), revision: 0, rows: vec![], track_ids: vec![], song_count: 0, cover_ids, duration_ms: 0 }
    }

    fn picture(round: bool, photo: Option<&str>, covers: Vec<TrackId>) -> Picture {
        Picture { round, photo: photo.map(Into::into), covers }
    }

    #[test]
    fn name_key_matches_the_cores_photo_key() {
        assert_eq!(name_key("Yoshimoto Ojisan"), "yoshimoto ojisan");
        assert_eq!(name_key("\u{1107}\u{1161}\u{1103}\u{1161}"), "바다");
    }

    #[test]
    fn artists_use_their_photo_else_a_songs_cover() {
        let ada = artist("Ada Lin", &["Ada Lin"], 7);
        assert_eq!(picture_of(&ada, &photos(&["ada lin"], &[], &[])), picture(true, Some("ada lin"), vec![7]));
        assert_eq!(picture_of(&ada, &none()), picture(true, None, vec![7]));
        let album = AlbumGroup { key: "k".into(), title: "Elma".into(), artist: "Yorushika".into(), names: vec!["Elma".into()], track_ids: vec![5], cover_id: 5, duration_ms: 0 };
        assert_eq!(picture_of(&album, &none()), picture(false, None, vec![5]));
    }

    #[test]
    fn genres_use_their_photo_else_nothing() {
        let rock = GenreGroup { key: "rock".into(), name: "Rock".into(), names: vec!["Rock".into()], track_ids: vec![1] };
        assert_eq!(picture_of(&rock, &photos(&[], &["rock"], &[])), picture(false, Some("rock"), vec![]));
        assert_eq!(picture_of(&rock, &none()), picture(false, None, vec![]));
    }

    #[test]
    fn playlists_use_their_photo_else_their_mosaic() {
        let rainy = playlist("Rainy days", vec![1, 2, 3, 4]);
        assert_eq!(picture_of(&rainy, &photos(&[], &[], &["rainy days"])), picture(false, Some("rainy days"), vec![1, 2, 3, 4]));
        assert_eq!(picture_of(&rainy, &none()), picture(false, None, vec![1, 2, 3, 4]));
    }

    #[test]
    fn mosaic_ids_take_the_first_song_of_four_different_albums() {
        let song = |id, album: &str| ShownTrack::of(&crate::backend::TrackDto {
            id,
            title: String::new(),
            artist: Some("Yorushika".into()),
            album: Some(album.into()),
            album_artist: None,
            track_no: None,
            disc_no: None,
            duration_ms: None,
            genre: None,
            file: String::new(),
            folder: String::new(),
        });
        let five = [song(1, "Elma"), song(2, "Elma"), song(3, "Plagiarism"), song(4, "Magic"), song(5, "Sunny")];
        assert_eq!(mosaic_ids(&five), vec![1, 3, 4, 5]);
        assert_eq!(mosaic_ids(&[song(1, "Elma"), song(2, "Magic"), song(3, "Elma")]), vec![1]);
        assert_eq!(mosaic_ids(&[]), Vec::<TrackId>::new());
    }

    #[test]
    fn a_groups_photo_is_under_its_name_whatever_the_case_or_form() {
        let ojisan = artist("yoshimoto ojisan", &["yoshimoto ojisan", "Yoshimoto Ojisan"], 1);
        assert_eq!(picture_of(&ojisan, &photos(&["yoshimoto ojisan"], &[], &[])).photo.as_deref(), Some("yoshimoto ojisan"));
        let bada = artist("\u{1107}\u{1161}\u{1103}\u{1161}", &["\u{1107}\u{1161}\u{1103}\u{1161}", "바다"], 2);
        assert_eq!(picture_of(&bada, &photos(&["바다"], &[], &[])).photo.as_deref(), Some("바다"));
        // Another name's photo isn't this group's, even one of the same thing in another script.
        let miku = artist("Hatsune Miku", &["Hatsune Miku"], 3);
        assert_eq!(picture_of(&miku, &photos(&["初音ミク"], &[], &[])).photo, None);
    }
}
