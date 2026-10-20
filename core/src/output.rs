//! The audio output device, kept alive on its own thread.

use std::sync::mpsc;
use std::thread;

use anyhow::{Context, Result, anyhow};
use rodio::mixer::Mixer;

pub struct AudioOutput {
    mixer: Mixer,
    /// Dropping this ends the device thread, which closes the device.
    _close: Option<mpsc::Sender<()>>,
}

impl AudioOutput {
    /// Open the default output device.
    ///
    /// The device handle is not `Send`, so a dedicated thread owns it and
    /// hands back only its mixer. That keeps [`crate::Engine`] `Send`.
    pub fn open_default() -> Result<AudioOutput> {
        let (ready_tx, ready_rx) = mpsc::channel();
        let (close_tx, close_rx) = mpsc::channel::<()>();
        thread::Builder::new()
            .name("audio-device".into())
            .spawn(move || match rodio::DeviceSinkBuilder::open_default_sink() {
                Ok(mut sink) => {
                    sink.log_on_drop(false);
                    let _ = ready_tx.send(Ok(sink.mixer().clone()));
                    // Returns once the AudioOutput, and with it the sender, is dropped.
                    let _ = close_rx.recv();
                }
                Err(e) => {
                    let _ = ready_tx.send(Err(e));
                }
            })
            .context("failed to start the audio thread")?;

        let mixer = ready_rx
            .recv()
            .map_err(|_| anyhow!("the audio thread exited unexpectedly"))?
            .context("failed to open the audio output device")?;
        Ok(AudioOutput {
            mixer,
            _close: Some(close_tx),
        })
    }

    /// Use an existing mixer. Its output must be consumed continuously,
    /// because `rodio::Player::clear` waits for the audio thread.
    pub fn from_mixer(mixer: Mixer) -> AudioOutput {
        AudioOutput {
            mixer,
            _close: None,
        }
    }

    pub fn mixer(&self) -> &Mixer {
        &self.mixer
    }
}
