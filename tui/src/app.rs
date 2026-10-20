use std::fs::File;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use ratatui::widgets::ListState;
use rodio::{Decoder, MixerDeviceSink, Player, Source};

use crate::library::Track;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Repeat {
    Off,
    All,
    One,
}

impl Repeat {
    fn next(self) -> Self {
        match self {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Repeat::Off => "off",
            Repeat::All => "all",
            Repeat::One => "one",
        }
    }
}

pub struct App {
    pub tracks: Vec<Track>,
    /// Indices into `tracks` that match the current search filter.
    pub visible: Vec<usize>,
    pub list_state: ListState,
    pub current: Option<usize>,
    pub duration: Option<Duration>,
    pub volume: f32,
    pub shuffle: bool,
    pub repeat: Repeat,
    pub search: String,
    pub searching: bool,
    pub status: String,
    pub should_quit: bool,
    /// Tracks played so far, used by "previous" when shuffling.
    history: Vec<usize>,
    rng: u64,
    player: Player,
    // Must outlive `player`; dropping it stops audio output.
    _sink: MixerDeviceSink,
}

impl App {
    pub fn new(tracks: Vec<Track>) -> Result<Self> {
        let mut sink = rodio::DeviceSinkBuilder::open_default_sink()
            .context("failed to open audio output device")?;
        sink.log_on_drop(false);
        let player = Player::connect_new(sink.mixer());
        let volume = 0.7;
        player.set_volume(volume);

        let mut list_state = ListState::default();
        if !tracks.is_empty() {
            list_state.select(Some(0));
        }
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E37_79B9_7F4A_7C15);

        Ok(Self {
            visible: (0..tracks.len()).collect(),
            status: format!("{} tracks loaded", tracks.len()),
            tracks,
            list_state,
            current: None,
            duration: None,
            volume,
            shuffle: false,
            repeat: Repeat::Off,
            search: String::new(),
            searching: false,
            should_quit: false,
            history: Vec::new(),
            rng: seed | 1,
            player,
            _sink: sink,
        })
    }

    pub fn position(&self) -> Duration {
        if self.current.is_some() {
            self.player.get_pos()
        } else {
            Duration::ZERO
        }
    }

    pub fn is_paused(&self) -> bool {
        self.player.is_paused()
    }

    /// Called every tick: advance to the next track once the current one finishes.
    pub fn tick(&mut self) {
        if let Some(cur) = self.current
            && self.player.empty()
        {
            let next = match self.repeat {
                Repeat::One => Some(cur),
                _ => self.next_index(cur),
            };
            match next {
                Some(i) => self.play(i),
                None => {
                    self.current = None;
                    self.duration = None;
                    self.status = "Playback finished".into();
                }
            }
        }
    }

    pub fn play(&mut self, index: usize) {
        let track = &self.tracks[index];
        let result = File::open(&track.path)
            .map_err(anyhow::Error::from)
            .and_then(|f| Decoder::try_from(f).map_err(anyhow::Error::from));
        match result {
            Ok(source) => {
                self.duration = source.total_duration();
                self.player.clear();
                self.player.append(source);
                self.player.play();
                if self.current != Some(index) {
                    self.history.push(index);
                }
                self.current = Some(index);
                self.status = format!("Playing: {}", track.title);
                self.select_track(index);
            }
            Err(e) => {
                self.status = format!("Cannot play {}: {e}", track.title);
                // Skip unplayable files rather than stopping playback entirely.
                self.current = None;
                self.duration = None;
                self.player.clear();
            }
        }
    }

    pub fn play_selected(&mut self) {
        if let Some(i) = self.selected_track() {
            self.play(i);
        }
    }

    pub fn toggle_pause(&mut self) {
        match self.current {
            None => self.play_selected(),
            Some(_) if self.player.is_paused() => self.player.play(),
            Some(_) => self.player.pause(),
        }
    }

    pub fn stop(&mut self) {
        self.player.clear();
        self.current = None;
        self.duration = None;
        self.status = "Stopped".into();
    }

    pub fn next(&mut self) {
        let next = match self.current {
            Some(cur) => self.next_index(cur),
            None => self.selected_track(),
        };
        if let Some(i) = next {
            self.play(i);
        }
    }

    pub fn previous(&mut self) {
        // Restart the current track if we're more than a few seconds in.
        if self.current.is_some() && self.position() > Duration::from_secs(3) {
            self.seek_to(Duration::ZERO);
            return;
        }
        let prev = if self.shuffle {
            self.history.pop();
            self.history.last().copied()
        } else {
            self.current.and_then(|cur| {
                let pos = self.visible.iter().position(|&i| i == cur)?;
                match pos {
                    0 if self.repeat == Repeat::All => self.visible.last().copied(),
                    0 => None,
                    p => Some(self.visible[p - 1]),
                }
            })
        };
        if let Some(i) = prev {
            self.play(i);
        }
    }

    pub fn seek_by(&mut self, secs: i64) {
        if self.current.is_none() {
            return;
        }
        let pos = self.player.get_pos().as_secs_f64() + secs as f64;
        let mut target = Duration::from_secs_f64(pos.max(0.0));
        if let Some(d) = self.duration {
            target = target.min(d.saturating_sub(Duration::from_millis(500)));
        }
        self.seek_to(target);
    }

    fn seek_to(&mut self, target: Duration) {
        if let Err(e) = self.player.try_seek(target) {
            self.status = format!("Seek failed: {e}");
        }
    }

    pub fn change_volume(&mut self, delta: f32) {
        self.volume = (self.volume + delta).clamp(0.0, 1.5);
        self.player.set_volume(self.volume);
        self.status = format!("Volume: {:.0}%", self.volume * 100.0);
    }

    pub fn toggle_shuffle(&mut self) {
        self.shuffle = !self.shuffle;
        self.status = format!("Shuffle: {}", if self.shuffle { "on" } else { "off" });
    }

    pub fn cycle_repeat(&mut self) {
        self.repeat = self.repeat.next();
        self.status = format!("Repeat: {}", self.repeat.label());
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
        if let Some(cur) = self.current {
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
            .tracks
            .iter()
            .enumerate()
            .filter(|(_, t)| {
                needle.is_empty()
                    || t.title.to_lowercase().contains(&needle)
                    || t.folder.to_lowercase().contains(&needle)
            })
            .map(|(i, _)| i)
            .collect();
        self.list_state.select(if self.visible.is_empty() {
            None
        } else {
            Some(0)
        });
    }

    fn selected_track(&self) -> Option<usize> {
        self.list_state
            .selected()
            .and_then(|i| self.visible.get(i).copied())
    }

    fn select_track(&mut self, index: usize) {
        if let Some(pos) = self.visible.iter().position(|&i| i == index) {
            self.list_state.select(Some(pos));
        }
    }

    /// Next track to play after `cur`, honouring shuffle/repeat and the search filter.
    fn next_index(&mut self, cur: usize) -> Option<usize> {
        if self.visible.is_empty() {
            return None;
        }
        if self.shuffle {
            if self.visible.len() == 1 {
                return (self.repeat != Repeat::Off).then_some(self.visible[0]);
            }
            loop {
                let r = self.random();
                let pick = self.visible[(r % self.visible.len() as u64) as usize];
                if pick != cur {
                    return Some(pick);
                }
            }
        }
        match self.visible.iter().position(|&i| i == cur) {
            Some(p) if p + 1 < self.visible.len() => Some(self.visible[p + 1]),
            Some(_) if self.repeat == Repeat::All => Some(self.visible[0]),
            Some(_) => None,
            // Current track was filtered out: continue from the top of the visible list.
            None => Some(self.visible[0]),
        }
    }

    /// xorshift64 — good enough for shuffling without pulling in `rand`.
    fn random(&mut self) -> u64 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng = x;
        x
    }
}
