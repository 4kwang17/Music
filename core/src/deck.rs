//! What the engine plays the current song through: a [`Deck`].

use std::time::Duration;

use rodio::mixer::Mixer;
use rodio::{Player, Source};

/// The song being played, however it reaches the device.
pub trait Deck: Send + Sync {
    fn play(&self);
    fn pause(&self);
    fn is_paused(&self) -> bool;
    fn position(&self) -> Duration;
    /// May wait for the audio thread; the engine calls it with a timeout.
    fn try_seek(&self, to: Duration) -> Result<(), String>;
    /// The song has ended (or nothing was loaded).
    fn finished(&self) -> bool;
    fn set_volume(&self, volume: f32);
    /// Why the deck stopped early, if the device failed.
    fn failure(&self) -> Option<String> {
        None
    }
}

/// Nothing loaded.
pub struct IdleDeck;

impl Deck for IdleDeck {
    fn play(&self) {}
    fn pause(&self) {}
    fn is_paused(&self) -> bool {
        false
    }
    fn position(&self) -> Duration {
        Duration::ZERO
    }
    fn try_seek(&self, _to: Duration) -> Result<(), String> {
        Ok(())
    }
    fn finished(&self) -> bool {
        true
    }
    fn set_volume(&self, _volume: f32) {}
}

/// A song mixed by the system: a rodio player on the shared output's mixer.
/// Dropping it stops its sound without waiting for the audio thread.
pub struct SharedDeck(Player);

impl SharedDeck {
    pub fn new(mixer: &Mixer, source: impl Source + Send + 'static, volume: f32) -> SharedDeck {
        let player = Player::connect_new(mixer);
        player.set_volume(volume);
        player.append(source);
        SharedDeck(player)
    }
}

impl Deck for SharedDeck {
    fn play(&self) {
        self.0.play();
    }
    fn pause(&self) {
        self.0.pause();
    }
    fn is_paused(&self) -> bool {
        self.0.is_paused()
    }
    fn position(&self) -> Duration {
        self.0.get_pos()
    }
    fn try_seek(&self, to: Duration) -> Result<(), String> {
        self.0.try_seek(to).map_err(|e| e.to_string())
    }
    fn finished(&self) -> bool {
        self.0.empty()
    }
    fn set_volume(&self, volume: f32) {
        self.0.set_volume(volume);
    }
}

#[cfg(test)]
mod tests {
    use std::fs::File;
    use std::thread;
    use std::time::Instant;

    use rodio::Decoder;

    use super::*;
    use crate::testutil::{virtual_output, write_wav};

    #[test]
    fn idle_deck_is_finished_and_still() {
        let deck = IdleDeck;
        assert!(deck.finished());
        assert!(!deck.is_paused());
        assert_eq!(deck.position(), Duration::ZERO);
        assert_eq!(deck.try_seek(Duration::from_secs(1)), Ok(()));
        assert_eq!(deck.failure(), None);
    }

    #[test]
    fn shared_deck_plays_to_the_end() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.wav");
        write_wav(&path, 2.0, 440.0); // about 25 ms at the virtual output's speed
        let output = virtual_output();
        let source = Decoder::try_from(File::open(&path).unwrap()).unwrap();
        let deck = SharedDeck::new(output.mixer(), source, 0.5);
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut moved = false;
        while !deck.finished() {
            moved |= deck.position() > Duration::ZERO;
            assert!(Instant::now() < deadline, "timed out");
            thread::sleep(Duration::from_millis(1));
        }
        assert!(moved);
    }
}
