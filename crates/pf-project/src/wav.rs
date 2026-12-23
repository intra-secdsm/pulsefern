use crate::{ProjectError, asset::RATES, disk::write_atomic};
use pf_model::Rng;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WavFormat {
    Pcm16,
    Pcm24,
}

impl WavFormat {
    pub fn bits(self) -> u16 {
        match self {
            WavFormat::Pcm16 => 16,
            WavFormat::Pcm24 => 24,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WavReport {
    /// Highest absolute sample value before conversion; above 1.0 it clipped.
    pub peak: f32,
    /// Sample values that had to be limited to full scale.
    pub clipped: usize,
}

/// Write a stereo PCM file, replacing `path` only once it is complete. Values
/// beyond full scale are clipped and counted; invalid ones become silence and
/// count too. Dither is triangular, one step either way, from a fixed seed.
pub fn write_wav(
    path: &Path,
    frames: &[[f32; 2]],
    rate: u32,
    format: WavFormat,
    dither: bool,
) -> Result<WavReport, ProjectError> {
    let bits = format.bits();
    if frames.len() as u64 * 2 * (bits as u64 / 8) + 68 > u32::MAX as u64 {
        return Err(ProjectError::TooLarge("a WAV file cannot exceed 4 GB; export a shorter part".into()));
    }
    if !RATES.contains(&rate) {
        return Err(ProjectError::Invalid(format!("{rate} Hz is not a usable sample rate")));
    }
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: rate,
        bits_per_sample: bits,
        sample_format: hound::SampleFormat::Int,
    };
    let err = |e| {
        let e = match e {
            hound::Error::IoError(e) => e,
            e => std::io::Error::other(e),
        };
        ProjectError::io("write", path)(e)
    };
    let full = ((1i32 << (bits - 1)) - 1) as f64;
    let mut rng = Rng::new(0x5EED);
    let mut report = WavReport { peak: 0.0, clipped: 0 };
    write_atomic(path, |w| {
        let mut w = hound::WavWriter::new(w, spec).map_err(err)?;
        for &x in frames.iter().flatten() {
            let finite = x.is_finite();
            let x = if finite { x } else { 0.0 };
            report.peak = report.peak.max(x.abs());
            report.clipped += usize::from(!finite || x.abs() > 1.0);
            let noise = if dither { (rng.unit() - rng.unit()) as f64 } else { 0.0 };
            let y = (x as f64 * full + noise).round().clamp(-full, full);
            w.write_sample(y as i32).map_err(err)?;
        }
        w.finalize().map_err(err)
    })?;
    Ok(report)
}
