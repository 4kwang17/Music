//! The Playlists tab (playlists.js): each playlist's rows and length, and
//! where moved rows land.

use std::collections::HashMap;

use music_core::TrackId;

use crate::playlists::PlaylistsDto;
use crate::view::naming::ShownTrack;
use crate::view::songs::{SongRow, SortKey};
use crate::view::groups::Grouping;
use crate::view::pictures::mosaic_ids;
use crate::view::text::{format_count, name_key};

/// A playlist's entry as listed: its song, or for a song not found, its label.
#[derive(Clone, Debug)]
pub struct PlaylistRow {
    /// Its place in the playlist.
    pub key: usize,
    pub track: Option<ShownTrack>,
    /// The song's shown title, or for a song not found its `#EXTINF` title or file name.
    pub label: String,
    pub duration_ms: Option<u64>,
}

/// A song not found is searched and sorted by its label, as its title and its file name.
impl SongRow for PlaylistRow {
    fn search_parts(&self) -> Vec<&str> {
        match &self.track {
            Some(track) => track.search_parts(),
            None => vec![&self.label, &self.label],
        }
    }

    fn sort_text(&self, key: SortKey) -> Option<&str> {
        match (&self.track, key) {
            (Some(track), _) => track.sort_text(key),
            (None, SortKey::Title) => Some(&self.label),
            (None, _) => None,
        }
    }

    fn duration_ms(&self) -> Option<u64> {
        self.duration_ms
    }
}

#[derive(Clone, Debug)]
pub struct PlaylistGroup {
    pub name: String,
    pub key: String,
    pub revision: u64,
    pub rows: Vec<PlaylistRow>,
    /// The songs found, in order.
    pub track_ids: Vec<TrackId>,
    /// Every row, found or not.
    pub song_count: usize,
    pub cover_ids: Vec<TrackId>,
    pub duration_ms: u64,
}

impl Grouping for PlaylistGroup {
    fn key(&self) -> &str {
        &self.key
    }
    fn name(&self) -> &str {
        &self.name
    }
    /// A playlist has one spelling: its name.
    fn names(&self) -> &[String] {
        &[]
    }
    fn track_ids(&self) -> &[TrackId] {
        &self.track_ids
    }
}

/// The playlists with their songs looked up in `tracks` (as shown), in the order of the files.
pub fn playlist_groups(dto: &PlaylistsDto, tracks: &HashMap<TrackId, ShownTrack>) -> Vec<PlaylistGroup> {
    dto.playlists
        .iter()
        .map(|playlist| {
            let rows: Vec<PlaylistRow> = playlist
                .entries
                .iter()
                .enumerate()
                .map(|(key, entry)| match entry.track_id.and_then(|id| tracks.get(&id)) {
                    Some(track) => PlaylistRow { key, label: track.title.clone(), duration_ms: track.track.duration_ms, track: Some(track.clone()) },
                    None => PlaylistRow { key, track: None, label: entry.label.clone(), duration_ms: entry.duration_ms },
                })
                .collect();
            let songs: Vec<ShownTrack> = rows.iter().filter_map(|row| row.track.clone()).collect();
            PlaylistGroup {
                name: playlist.name.clone(),
                key: name_key(&playlist.name),
                revision: playlist.revision,
                track_ids: songs.iter().map(|t| t.track.id).collect(),
                song_count: rows.len(),
                cover_ids: mosaic_ids(&songs),
                duration_ms: rows.iter().map(|row| row.duration_ms.unwrap_or(0)).sum(),
                rows,
            }
        })
        .collect()
}

/// The toast after adding songs to the playlist `name`.
pub fn added_message(name: &str, added: usize, skipped: usize) -> String {
    if added == 0 {
        return format!("{name} already has {}", if skipped == 1 { "this song" } else { "these songs" });
    }
    let message = format!("Added {} to {name}", format_count(added, "song", "songs"));
    if skipped == 0 {
        return message;
    }
    format!("{message} ({} already in it)", format_count(skipped, "was", "were"))
}

/// Dropping the rows at `positions` into `gap` (0 to the row count): the `to`
/// of move_in_playlist, an index in the list without the moved rows.
pub fn move_target(positions: &[usize], gap: usize) -> usize {
    gap - positions.iter().filter(|&&p| p < gap).count()
}

/// Alt+↑/↓: the `to` that moves the rows at `positions` one place, or `None` at the ends.
pub fn nudge_target(positions: &[usize], delta: isize, count: usize) -> Option<usize> {
    let to = *positions.iter().min()? as isize + delta;
    (to >= 0 && to as usize + positions.len() <= count).then_some(to as usize)
}

/// Whether moving the rows at `positions` (ascending) to `to` leaves the order as it is.
pub fn keeps_order(positions: &[usize], to: usize) -> bool {
    positions.iter().enumerate().all(|(i, &p)| p == to + i)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::TrackDto;
    use crate::playlists::{EntryDto, PlaylistDto};
    use crate::view::naming::{AliasIndex, Lang, shown_track};

    fn song(id: TrackId, album: &str, duration_ms: u64) -> TrackDto {
        TrackDto {
            id,
            title: format!("Song {id}"),
            artist: Some("Yorushika".into()),
            album: Some(album.into()),
            album_artist: None,
            track_no: None,
            disc_no: None,
            duration_ms: Some(duration_ms),
            genre: None,
            file: format!("{id}.flac"),
            folder: String::new(),
        }
    }

    #[test]
    fn playlist_groups_keep_order_mark_songs_not_found_and_add_up_the_length() {
        let plain = AliasIndex::new(&[]);
        let tracks = HashMap::from([(1, shown_track(&plain, Lang::En, &song(1, "Elma", 200_000))), (2, shown_track(&plain, Lang::En, &song(2, "Magic", 100_000)))]);
        let entry = |track_id, label: &str, duration_ms| EntryDto { track_id, label: label.into(), duration_ms };
        let dto = PlaylistsDto {
            playlists: vec![PlaylistDto {
                name: "Rainy days".into(),
                revision: 7,
                entries: vec![entry(Some(2), "Song 2", None), entry(None, "Gone", Some(50_000)), entry(Some(1), "Song 1", None)],
            }],
            unreadable: vec![],
        };

        let groups = playlist_groups(&dto, &tracks);
        let group = &groups[0];

        assert_eq!((group.name.as_str(), group.key.as_str(), group.revision), ("Rainy days", "rainy days", 7));
        let rows: Vec<_> = group.rows.iter().map(|r| (r.key, r.track.as_ref().map(|t| t.track.id))).collect();
        assert_eq!(rows, vec![(0, Some(2)), (1, None), (2, Some(1))]);
        assert_eq!(group.rows[1].label, "Gone");
        assert_eq!(group.track_ids, vec![2, 1]);
        assert_eq!(group.duration_ms, 350_000);
        assert_eq!(group.cover_ids, vec![2], "two albums: the first song's cover alone");
        assert_eq!(group.song_count, 3);
    }

    #[test]
    fn added_message_covers_added_partly_skipped_and_all_skipped() {
        assert_eq!(added_message("Rainy days", 3, 0), "Added 3 songs to Rainy days");
        assert_eq!(added_message("Rainy days", 1, 0), "Added 1 song to Rainy days");
        assert_eq!(added_message("Rainy days", 2, 1), "Added 2 songs to Rainy days (1 was already in it)");
        assert_eq!(added_message("Rainy days", 1, 2), "Added 1 song to Rainy days (2 were already in it)");
        assert_eq!(added_message("Rainy days", 0, 3), "Rainy days already has these songs");
        assert_eq!(added_message("Rainy days", 0, 1), "Rainy days already has this song");
    }

    #[test]
    fn move_target_turns_a_drop_gap_into_the_index_in_the_list_without_the_moved_songs() {
        assert_eq!(move_target(&[1, 3], 0), 0);
        assert_eq!(move_target(&[1, 3], 2), 1);
        assert_eq!(move_target(&[1, 3], 5), 3);
    }

    #[test]
    fn nudge_target_moves_the_selection_one_place_and_stops_at_the_ends() {
        assert_eq!(nudge_target(&[2], -1, 5), Some(1));
        assert_eq!(nudge_target(&[0], -1, 5), None);
        assert_eq!(nudge_target(&[1, 2], 1, 5), Some(2));
        assert_eq!(nudge_target(&[3, 4], 1, 5), None);
    }

    #[test]
    fn keeps_order_tells_a_move_that_changes_nothing() {
        assert!(keeps_order(&[1, 2], 1), "dropped just above or below itself");
        assert!(keeps_order(&[0], 0));
        assert!(!keeps_order(&[1, 2], 2));
        assert!(!keeps_order(&[1, 3], 1), "gathering rows apart changes the order");
    }

    fn shown_songs(lang: crate::view::naming::Lang) -> HashMap<TrackId, ShownTrack> {
        let index = crate::view::naming::AliasIndex::new(&[crate::aliases::Alias { en: Some("Forget it".into()), kr: Some("잊어주세요".into()), jp: None }]);
        let forget = TrackDto { title: "Forget it".into(), ..song(1, "Elma", 200_000) };
        HashMap::from([(1, crate::view::naming::shown_track(&index, lang, &forget))])
    }

    fn rainy(entries: Vec<EntryDto>) -> PlaylistsDto {
        PlaylistsDto { playlists: vec![PlaylistDto { name: "Rainy days".into(), revision: 1, entries }], unreadable: vec![] }
    }

    #[test]
    fn playlist_rows_show_the_names_in_the_language() {
        let entries = vec![EntryDto { track_id: Some(1), label: "Forget it".into(), duration_ms: None }];
        let groups = playlist_groups(&rainy(entries), &shown_songs(crate::view::naming::Lang::Kr));
        assert_eq!(groups[0].rows[0].label, "잊어주세요");
    }

    #[test]
    fn a_playlists_rows_are_searched_and_sorted_even_when_a_song_is_not_found() {
        use crate::view::songs::{SongSearch, SortKey, compare_songs};
        let entries = vec![
            EntryDto { track_id: Some(1), label: "Forget it".into(), duration_ms: None },
            EntryDto { track_id: None, label: "Gone.flac".into(), duration_ms: Some(1000) },
        ];
        let groups = playlist_groups(&rainy(entries), &shown_songs(crate::view::naming::Lang::Kr));
        let rows = &groups[0].rows;
        let search = SongSearch::new(rows);
        assert_eq!(search.filter("gone"), vec![1], "a song not found, by its label");
        assert_eq!(search.filter("forget"), vec![0], "a song by its name as tagged");
        let mut by_title: Vec<&PlaylistRow> = rows.iter().collect();
        by_title.sort_by(|a, b| compare_songs(*a, *b, SortKey::Title, true));
        assert_eq!(by_title.iter().map(|r| r.label.as_str()).collect::<Vec<_>>(), vec!["Gone.flac", "잊어주세요"]);
        let mut by_length: Vec<&PlaylistRow> = rows.iter().collect();
        by_length.sort_by(|a, b| compare_songs(*a, *b, SortKey::Duration, true));
        assert_eq!(by_length[0].key, 1, "1 s before 200 s");
    }
}
