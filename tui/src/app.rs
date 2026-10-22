use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use music_core::{AudioOutput, Engine, Library, Track, TrackId};
use ratatui::widgets::ListState;

pub struct App {
    pub engine: Engine,
    /// Ids of the tracks that match the current search filter.
    pub visible: Vec<TrackId>,
    pub list_state: ListState,
    pub search: String,
    pub searching: bool,
    pub status: String,
    pub should_quit: bool,
}

impl App {
    pub fn new(library: Library) -> Result<Self> {
        let count = library.tracks.len();
        let engine = Engine::new(Arc::new(library), AudioOutput::open_default()?);
        let mut list_state = ListState::default();
        if count > 0 {
            list_state.select(Some(0));
        }
        Ok(Self {
            engine,
            visible: (0..count as TrackId).collect(),
            list_state,
            search: String::new(),
            searching: false,
            status: format!("{count} tracks loaded"),
            should_quit: false,
        })
    }

    pub fn tracks(&self) -> &[Track] {
        &self.engine.library().tracks
    }

    pub fn position(&self) -> Duration {
        self.engine.position()
    }

    /// Called every tick: the engine moves on once the current track finishes.
    pub fn tick(&mut self) {
        if self.engine.tick() {
            self.report_track();
        } else if let Some(error) = self.engine.take_error() {
            self.status = error;
        }
    }

    pub fn play_selected(&mut self) {
        if let Some(pos) = self.list_state.selected().filter(|&p| p < self.visible.len()) {
            self.engine.play_context(self.visible.clone(), pos);
            self.report_track();
        }
    }

    pub fn toggle_pause(&mut self) {
        if !self.engine.toggle_play() {
            self.play_selected();
        }
    }

    pub fn stop(&mut self) {
        self.engine.stop();
        self.status = "Stopped".into();
    }

    pub fn next(&mut self) {
        if self.engine.current().is_none() {
            self.play_selected();
        } else {
            self.engine.next();
            self.report_track();
        }
    }

    pub fn previous(&mut self) {
        self.engine.previous();
        self.report_track();
    }

    pub fn seek_by(&mut self, secs: i64) {
        self.engine.seek_by(secs);
        if let Some(error) = self.engine.take_error() {
            self.status = error;
        }
    }

    pub fn change_volume(&mut self, delta: f32) {
        self.engine.set_volume(self.engine.volume() + delta);
        self.status = format!("Volume: {:.0}%", self.engine.volume() * 100.0);
    }

    pub fn toggle_shuffle(&mut self) {
        self.engine.set_shuffle(!self.engine.shuffle());
        let state = if self.engine.shuffle() { "on" } else { "off" };
        self.status = format!("Shuffle: {state}");
    }

    pub fn cycle_repeat(&mut self) {
        self.engine.set_repeat(self.engine.repeat().cycle());
        self.status = format!("Repeat: {}", self.engine.repeat().label());
    }

    pub fn move_selection(&mut self, delta: isize) {
        if self.visible.is_empty() {
            return;
        }
        let len = self.visible.len() as isize;
        let cur = self.list_state.selected().unwrap_or(0) as isize;
        let next = (cur + delta).clamp(0, len - 1);
        self.list_state.select(Some(next as usize));
    }

    pub fn select_first(&mut self) {
        if !self.visible.is_empty() {
            self.list_state.select(Some(0));
        }
    }

    pub fn select_last(&mut self) {
        if !self.visible.is_empty() {
            self.list_state.select(Some(self.visible.len() - 1));
        }
    }

    pub fn jump_to_current(&mut self) {
        if let Some(cur) = self.engine.current() {
            self.select_track(cur);
        }
    }

    pub fn push_search(&mut self, c: char) {
        self.search.push(c);
        self.apply_filter();
    }

    pub fn pop_search(&mut self) {
        self.search.pop();
        self.apply_filter();
    }

    pub fn clear_search(&mut self) {
        self.search.clear();
        self.apply_filter();
    }

    fn apply_filter(&mut self) {
        let needle = self.search.to_lowercase();
        self.visible = self
            .tracks()
            .iter()
            .filter(|t| matches(t, &needle))
            .map(|t| t.id)
            .collect();
        self.list_state
            .select(if self.visible.is_empty() { None } else { Some(0) });
    }

    /// Show what is playing now (or the latest error) and select it in the list.
    fn report_track(&mut self) {
        let current = self.engine.current();
        self.status = match (self.engine.take_error(), current) {
            (Some(error), _) => error,
            (None, Some(id)) => format!("Playing: {}", self.tracks()[id as usize].meta.title),
            (None, None) => "Playback finished".into(),
        };
        if let Some(id) = current {
            self.select_track(id);
        }
    }

    fn select_track(&mut self, id: TrackId) {
        if let Some(pos) = self.visible.iter().position(|&i| i == id) {
            self.list_state.select(Some(pos));
        }
    }
}

/// Whether the search text `needle` (already lowercase) matches the track's
/// title, artist, album or folder.
pub fn matches(track: &Track, needle: &str) -> bool {
    let meta = &track.meta;
    needle.is_empty()
        || [
            Some(&meta.title),
            meta.artist.as_ref(),
            meta.album.as_ref(),
            Some(&track.folder),
        ]
        .into_iter()
        .flatten()
        .any(|field| field.to_lowercase().contains(needle))
}

#[cfg(test)]
mod tests {
    use music_core::TrackMeta;

    use super::*;

    #[test]
    fn matches_title_artist_album_folder() {
        let t = Track {
            id: 0,
            path: "x/노래.mp3".into(),
            folder: "Disc 1".into(),
            video: None,
            video_offset_ms: 0,
            meta: TrackMeta {
                title: "Yesterday".into(),
                artist: Some("The Beatles".into()),
                album: Some("Help!".into()),
                ..Default::default()
            },
        };
        for n in ["yester", "beatles", "help", "disc 1", ""] {
            assert!(matches(&t, n), "{n}");
        }
        assert!(!matches(&t, "stones"));
    }
}
