//! The Windows sound device for exclusive output, through WASAPI.

use ::wasapi as w;

use super::{Device, DeviceOpener, OpenError};
use crate::format::{DeviceFormat, SampleType};

const DEVICE_IN_USE: u32 = 0x8889_000A; // AUDCLNT_E_DEVICE_IN_USE
const EXCLUSIVE_NOT_ALLOWED: u32 = 0x8889_000E; // AUDCLNT_E_EXCLUSIVE_MODE_NOT_ALLOWED
const UNSUPPORTED_FORMAT: u32 = 0x8889_0008; // AUDCLNT_E_UNSUPPORTED_FORMAT
const BUFFER_NOT_ALIGNED: u32 = 0x8889_0019; // AUDCLNT_E_BUFFER_SIZE_NOT_ALIGNED
const INVALID_ARG: u32 = 0x8007_0057; // E_INVALIDARG: a format the driver can't parse
/// How long to wait for the device to ask for more before giving up on it.
const EVENT_TIMEOUT_MS: u32 = 1000;

/// Opens the default output device, on the calling (render) thread.
pub fn wasapi_opener() -> DeviceOpener {
    Box::new(|| {
        // COM, once per thread; repeating it is harmless.
        let _ = w::initialize_mta();
        let device = w::DeviceEnumerator::new()
            .and_then(|e| e.get_default_device(&w::Direction::Render))
            .map_err(open_error)?;
        Ok(Box::new(WasapiDevice { device, probe: None, stream: None }) as Box<dyn Device>)
    })
}

fn open_error(error: w::WasapiError) -> OpenError {
    match &error {
        w::WasapiError::Windows(e) => open_error_code(e.code().0 as u32),
        _ => OpenError::Other(format!("the speakers refused ({error}).")),
    }
}

fn open_error_code(code: u32) -> OpenError {
    match code {
        DEVICE_IN_USE => OpenError::Busy,
        EXCLUSIVE_NOT_ALLOWED => OpenError::Forbidden,
        UNSUPPORTED_FORMAT => OpenError::Unsupported,
        _ => OpenError::Other(format!("the speakers refused (error {code:#010x}).")),
    }
}

/// What an exclusive format question's failure means: a format the device
/// doesn't take, or a reason it takes none (forbidden, busy, gone).
fn format_answer(code: u32) -> Result<bool, OpenError> {
    match code {
        UNSUPPORTED_FORMAT | INVALID_ARG => Ok(false),
        _ => Err(open_error_code(code)),
    }
}

fn wave_format(format: &DeviceFormat) -> w::WaveFormat {
    let sample = match format.sample {
        SampleType::Int => w::SampleType::Int,
        SampleType::Float => w::SampleType::Float,
    };
    w::WaveFormat::new(
        format.container_bits as usize,
        format.valid_bits as usize,
        &sample,
        format.rate as usize,
        format.channels as usize,
        None,
    )
}

struct Stream {
    client: w::AudioClient,
    render: w::AudioRenderClient,
    event: w::Handle,
    block_align: usize,
    started: bool,
}

struct WasapiDevice {
    device: w::Device,
    /// A client only for asking which formats work (one that opened a
    /// stream can't be asked again).
    probe: Option<w::AudioClient>,
    stream: Option<Stream>,
}

impl WasapiDevice {
    /// The format as the driver wants it described (some want the extensible form).
    fn accepted(&mut self, format: &DeviceFormat) -> Option<w::WaveFormat> {
        if self.probe.is_none() {
            self.probe = self.device.get_iaudioclient().ok();
        }
        self.probe.as_ref()?.is_supported_exclusive_with_quirks(&wave_format(format)).ok()
    }

    fn initialize(&self, format: &w::WaveFormat) -> Result<w::AudioClient, w::WasapiError> {
        let mut client = self.device.get_iaudioclient()?;
        let (default_period, _) = client.get_device_period()?;
        let mode = w::StreamMode::EventsExclusive { period_hns: default_period };
        match client.initialize_client(format, &w::Direction::Render, &mode) {
            Err(w::WasapiError::Windows(e)) if e.code().0 as u32 == BUFFER_NOT_ALIGNED => {
                // Ask again with the period the driver can do, as its documentation shows.
                let frames = client.get_buffer_size()? as i64;
                let period = w::calculate_period_100ns(frames, format.get_samplespersec() as i64);
                let mut client = self.device.get_iaudioclient()?;
                let mode = w::StreamMode::EventsExclusive { period_hns: period };
                client.initialize_client(format, &w::Direction::Render, &mode)?;
                Ok(client)
            }
            Err(e) => Err(e),
            Ok(()) => Ok(client),
        }
    }
}

impl Device for WasapiDevice {
    fn supports(&mut self, format: &DeviceFormat) -> Result<bool, OpenError> {
        if self.probe.is_none() {
            self.probe = Some(self.device.get_iaudioclient().map_err(open_error)?);
        }
        let probe = self.probe.as_ref().expect("made above");
        // The quirks helper hides why a format failed; the plain question tells.
        if let Err(w::WasapiError::Windows(e)) =
            probe.is_supported(&wave_format(format), &w::ShareMode::Exclusive)
        {
            format_answer(e.code().0 as u32)?;
        }
        Ok(self.accepted(format).is_some())
    }

    fn open(&mut self, format: &DeviceFormat) -> Result<(), OpenError> {
        self.close();
        let wave = self.accepted(format).ok_or(OpenError::Unsupported)?;
        // The probe client mustn't hold the device while the stream opens.
        self.probe = None;
        let client = self.initialize(&wave).map_err(open_error)?;
        let event = client.set_get_eventhandle().map_err(open_error)?;
        let render = client.get_audiorenderclient().map_err(open_error)?;
        let block_align = wave.get_blockalign() as usize;
        self.stream = Some(Stream { client, render, event, block_align, started: false });
        Ok(())
    }

    fn wait(&mut self) -> Result<usize, String> {
        let stream = self.stream.as_ref().ok_or("no stream is open")?;
        // Before the start, fill the whole buffer so playback begins with sound.
        if stream.started {
            stream.event.wait_for_event(EVENT_TIMEOUT_MS).map_err(|e| e.to_string())?;
        }
        let frames = stream.client.get_available_space_in_frames().map_err(|e| e.to_string())?;
        Ok(frames as usize)
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        let stream = self.stream.as_mut().ok_or("no stream is open")?;
        let frames = bytes.len() / stream.block_align;
        stream.render.write_to_device(frames, bytes, None).map_err(|e| e.to_string())?;
        if !stream.started {
            stream.client.start_stream().map_err(|e| e.to_string())?;
            stream.started = true;
        }
        Ok(())
    }

    fn close(&mut self) {
        if let Some(stream) = self.stream.take()
            && stream.started
        {
            let _ = stream.client.stop_stream();
        }
    }
}

impl Drop for WasapiDevice {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
mod tests {
    use std::fs::File;
    use std::thread;
    use std::time::{Duration, Instant};

    use rodio::Decoder;

    use super::*;
    use crate::deck::Deck;
    use crate::exclusive::ExclusiveOutput;
    use crate::format::read_source_format;
    use crate::testutil::write_wav;

    #[test]
    fn error_codes_map_to_fallbacks() {
        assert_eq!(open_error_code(0x8889_000A), OpenError::Busy);
        assert_eq!(open_error_code(0x8889_000E), OpenError::Forbidden);
        assert_eq!(open_error_code(0x8889_0008), OpenError::Unsupported);
        // Asking about a format: only a format answer means "no".
        assert_eq!(format_answer(0x8889_0008), Ok(false));
        assert_eq!(format_answer(0x8007_0057), Ok(false)); // E_INVALIDARG
        assert_eq!(format_answer(0x8889_000E), Err(OpenError::Forbidden));
        assert_eq!(format_answer(0x8889_000A), Err(OpenError::Busy));
        assert_eq!(
            open_error_code(0x8000_4005),
            OpenError::Other("the speakers refused (error 0x80004005).".into())
        );
    }

    /// Takes the speakers from every app for about a second: run by hand only.
    #[test]
    #[ignore]
    fn plays_a_tone_exclusively() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tone.wav");
        write_wav(&path, 1.0, 440.0);
        let output = ExclusiveOutput::new(wasapi_opener());
        let decoder = Decoder::try_from(File::open(&path).unwrap()).unwrap();
        let format = read_source_format(&path).unwrap();
        let (deck, choice) = output.load(Box::new(decoder), format).unwrap();
        println!("playing in {:?}", choice);
        deck.play();
        let deadline = Instant::now() + Duration::from_secs(5);
        while !deck.finished() {
            assert!(Instant::now() < deadline, "timed out");
            thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(deck.failure(), None);
        assert!(deck.position() >= Duration::from_millis(900));
    }
}
