//! What picture an album, artist, genre or playlist shows (pictures.js): its
//! own photo, else covers of its songs.

use std::collections::HashSet;

use music_core::TrackId;

use crate::view::groups::{AlbumGroup, ArtistGroup, GenreGroup, GroupKind, Grouping, non_blank};
use crate::view::naming::ShownTrack;
use crate::view::playlists::PlaylistGroup;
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

/// A group's tagged spellings that have a photo, in order (a merged group may have several).
pub fn photo_names<G: Pictured>(group: &G, photos: &PhotoKeys) -> Vec<String> {
    let Some(keys) = photos.of(G::KIND) else { return Vec::new() };
    spellings(group).into_iter().filter(|name| keys.contains(&name_key(name))).map(str::to_string).collect()
}

/// The group's tagged spellings, or its name when it has none (a playlist).
fn spellings<G: Grouping>(group: &G) -> Vec<&str> {
    if group.names().is_empty() { vec![group.name()] } else { group.names().iter().map(String::as_str).collect() }
}

pub fn picture_of<G: Pictured>(group: &G, photos: &PhotoKeys) -> Picture {
    // A merged group (aliases) may have its photo under any of its spellings.
    let photo = photos.of(G::KIND).and_then(|keys| spellings(group).into_iter().map(name_key).find(|key| keys.contains(key)));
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
        let plain = crate::view::naming::AliasIndex::new(&[]);
        let song = |id, album: &str| crate::view::naming::shown_track(&plain, crate::view::naming::Lang::En, &crate::backend::TrackDto {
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
    fn picture_of_finds_a_photo_under_any_of_the_groups_spellings() {
        let miku = artist("하츠네 미쿠", &["Hatsune Miku"], 1);
        assert_eq!(picture_of(&miku, &photos(&["hatsune miku"], &[], &[])).photo.as_deref(), Some("hatsune miku"));
        assert_eq!(picture_of(&miku, &none()).photo, None);
    }

    #[test]
    fn photo_names_list_a_merged_groups_spellings_that_have_a_photo_in_order() {
        let miku = artist("하츠네 미쿠", &["Hatsune Miku", "初音ミク"], 1);
        assert_eq!(photo_names(&miku, &photos(&["初音ミク"], &[], &[])), vec!["初音ミク".to_string()]);
        assert_eq!(photo_names(&miku, &photos(&["初音ミク", "hatsune miku"], &[], &[])), vec!["Hatsune Miku".to_string(), "初音ミク".to_string()]);
        assert_eq!(photo_names(&miku, &none()), Vec::<String>::new());
        assert_eq!(photo_names(&playlist("Rainy Days", vec![]), &photos(&[], &[], &["rainy days"])), vec!["Rainy Days".to_string()]);
    }
}
