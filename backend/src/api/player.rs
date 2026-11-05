//! Playback: what plays, the queue, and the names the OS media controls show.

use std::time::Duration;

use music_core::{Jump, PlayerState, Repeat, TrackId};

use super::update_settings;
use crate::backend::{self, Backend, lock, with_engine};
use crate::media;

impl Backend {
    pub fn get_state(&self) -> Result<PlayerState, String> {
        match lock(&self.engine).as_ref() {
            Some(engine) => Ok(engine.state()),
            None => Err(backend::no_audio_message(self)),
        }
    }

    pub fn play_context(&self, track_ids: Vec<TrackId>, start_index: usize) -> Result<(), String> {
        with_engine(self, |e| e.play_context(track_ids, start_index))
    }

    pub fn toggle_play(&self) -> Result<(), String> {
        with_engine(self, |e| {
            e.toggle_play();
        })
    }

    pub fn next_track(&self) -> Result<(), String> {
        with_engine(self, |e| e.next())
    }

    pub fn previous_track(&self) -> Result<(), String> {
        with_engine(self, |e| e.previous())
    }

    pub fn stop(&self) -> Result<(), String> {
        with_engine(self, |e| e.stop())
    }

    pub fn seek(&self, position_ms: u64) -> Result<(), String> {
        with_engine(self, |e| e.seek(Duration::from_millis(position_ms)))
    }

    pub fn set_volume(&self, volume: f32) -> Result<(), String> {
        let volume = with_engine(self, |e| {
            e.set_volume(volume);
            e.volume()
        })?;
        update_settings(self, |s| s.volume = volume);
        Ok(())
    }

    pub fn set_shuffle(&self, on: bool) -> Result<(), String> {
        with_engine(self, |e| e.set_shuffle(on))?;
        update_settings(self, |s| s.shuffle = on);
        Ok(())
    }

    pub fn set_repeat(&self, mode: Repeat) -> Result<(), String> {
        with_engine(self, |e| e.set_repeat(mode))?;
        update_settings(self, |s| s.repeat = mode);
        Ok(())
    }

    pub fn play_next(&self, track_ids: Vec<TrackId>) -> Result<(), String> {
        with_engine(self, |e| e.play_next(&track_ids))
    }

    pub fn add_to_queue(&self, track_ids: Vec<TrackId>) -> Result<(), String> {
        with_engine(self, |e| e.add_to_queue(&track_ids))
    }

    pub fn remove_from_queue(&self, index: usize) -> Result<(), String> {
        with_engine(self, |e| e.remove_from_queue(index))
    }

    pub fn clear_queue(&self) -> Result<(), String> {
        with_engine(self, |e| e.clear_queue())
    }

    pub fn jump_to_queue(&self, index: usize) -> Result<(), String> {
        with_engine(self, |e| e.jump(Jump::Queue(index)))
    }

    pub fn jump_to_context(&self, order_index: usize) -> Result<(), String> {
        with_engine(self, |e| e.jump(Jump::Context(order_index)))
    }

    /// The names the interface shows for song `track_id`, for the OS media controls.
    pub fn set_shown_names(&self, track_id: TrackId, title: String, artist: Option<String>, album: Option<String>) {
        media::set_shown_names(self, media::ShownNames { track_id, title, artist, album });
    }
}

#[cfg(test)]
mod tests {
    use crate::backend::library_dto;
    use crate::backend::testing::started;

    #[test]
    fn playing_a_song_sends_the_player_state() {
        let (_dir, backend, recorder) = started();
        let id = library_dto(&backend).tracks[0].id;
        let before = recorder.names().len();
        backend.play_context(vec![id], 0).unwrap();
        assert!(recorder.names()[before..].contains(&"player-state"));
        assert_eq!(backend.get_state().unwrap().current, Some(id));
    }
}
