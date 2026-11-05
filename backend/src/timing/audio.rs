//! A song as the aligner hears it: mono, 16 kHz (the decoding and
//! resampling are `audio16k`'s).

pub use crate::audio16k::RATE;
#[cfg(test)]
pub use crate::audio16k::samples_16k;
