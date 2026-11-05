//! Playlists: the music folder's .m3u8 files, matched to the library.

use music_core::TrackId;
use music_core::artwork::photo_key;

use crate::backend::{AppState, Backend};
use crate::events::Event;
use crate::photos;
use crate::playlists::{self, AddReport, PlaylistsDto};

impl Backend {
    pub fn get_playlists(&self) -> Result<PlaylistsDto, String> {
        Ok(playlists::playlists_dto(self))
    }

    /// Make a playlist of `track_ids`, taken from library `generation`.
    pub fn create_playlist(&self, name: String, track_ids: Vec<TrackId>, generation: u64) -> Result<PlaylistsDto, String> {
        let result = playlists::create(self, &name, &track_ids, generation);
        // Even a refusal can have found another app's playlist to show.
        self.send(Event::PlaylistsChanged);
        result
    }

    /// Add `track_ids` (from library `generation`) to the end, skipping songs already there.
    pub fn add_to_playlist(&self, name: String, track_ids: Vec<TrackId>, generation: u64) -> Result<AddReport, String> {
        let result = playlists::add(self, &name, &track_ids, generation);
        // Even a refusal can have read another app's change to show.
        self.send(Event::PlaylistsChanged);
        result
    }

    /// Remove the entries at `positions` from the playlist shown at `revision`.
    pub fn remove_from_playlist(&self, name: String, positions: Vec<usize>, revision: u64) -> Result<PlaylistsDto, String> {
        let result = playlists::remove(self, &name, &positions, revision);
        // Even a refusal can have read another app's change to show.
        self.send(Event::PlaylistsChanged);
        result
    }

    /// Move the entries at `positions` to index `to` of the list without them.
    pub fn move_in_playlist(&self, name: String, positions: Vec<usize>, to: usize, revision: u64) -> Result<PlaylistsDto, String> {
        let result = playlists::move_in(self, &name, &positions, to, revision);
        // Even a refusal can have read another app's change to show.
        self.send(Event::PlaylistsChanged);
        result
    }

    pub fn rename_playlist(&self, name: String, new_name: String) -> Result<PlaylistsDto, String> {
        let had_photo = has_photo(self, &name);
        let result = playlists::rename(self, &name, &new_name);
        // Even a refusal can have found another app's playlist to show.
        self.send(Event::PlaylistsChanged);
        if had_photo {
            self.send(Event::PhotosChanged);
        }
        result
    }

    /// Delete a playlist and its photo; its songs stay.
    pub fn delete_playlist(&self, name: String) -> Result<PlaylistsDto, String> {
        let had_photo = has_photo(self, &name);
        let result = playlists::delete(self, &name);
        self.send(Event::PlaylistsChanged);
        // The photo goes first, so it may be gone even if the playlist couldn't go.
        if had_photo {
            self.send(Event::PhotosChanged);
        }
        result
    }

    /// `name` trimmed if a playlist can be called that (when renaming the playlist
    /// `renaming`), else why not.
    pub fn check_playlist_name(&self, name: String, renaming: Option<String>) -> Result<String, String> {
        playlists::check_name(self, &name, renaming.as_deref())
    }
}

fn has_photo(state: &AppState, playlist: &str) -> bool {
    photos::photos_dto(state).playlists.contains(&photo_key(playlist))
}

#[cfg(test)]
mod tests {
    use crate::backend::library_dto;
    use crate::backend::testing::started;

    #[test]
    fn creating_a_playlist_says_playlists_changed() {
        let (_dir, backend, recorder) = started();
        let library = library_dto(&backend);
        let before = recorder.names().len();
        let made = backend.create_playlist("Mix".into(), vec![library.tracks[0].id], library.generation).unwrap();
        assert!(made.playlists.iter().any(|p| p.name == "Mix"));
        assert!(recorder.names()[before..].contains(&"playlists-changed"));
    }
}
