use crate::{ProjectError, asset::RATES, disk::Atomic};
use pf_model::Rng;
use std::fs::File;
use std::io::BufWriter;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WavFormat {
    Pcm16,
    Pcm24,
    /// 32-bit float, which keeps levels above full scale.
    Float,
}

impl WavFormat {
    pub fn bits(self) -> u16 {
        match self {
            WavFormat::Pcm16 => 16,
            WavFormat::Pcm24 => 24,
            WavFormat::Float => 32,
        }
    }
    /// Longest file in frames: WAV sizes are 32-bit numbers.
    pub fn max_frames(self) -> u64 {
        (u32::MAX as u64 - 100) / (2 * self.bits() as u64 / 8)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WavReport {
    /// Highest absolute sample value before conversion; above 1.0 it clipped,
    /// unless the file is floating point.
    pub peak: f32,
    /// Sample values that had to be limited to full scale.
    pub clipped: usize,
}

/// Writes a stereo file piece by piece, replacing `path` only once it is
/// complete. Values beyond full scale are clipped and counted, except in
/// floating point; invalid ones become silence and count too. Dither is
/// triangular, one step either way, from a fixed seed.
pub struct WavWriter {
    // Dropped in this order, so the temporary file is closed when removed.
    out: Option<hound::WavWriter<BufWriter<File>>>,
    file: Atomic,
    path: PathBuf,
    format: WavFormat,
    dither: Option<Rng>,
    frames: u64,
    report: WavReport,
}

impl WavWriter {
    pub fn create(path: &Path, rate: u32, format: WavFormat, dither: bool) -> Result<Self, ProjectError> {
        if !RATES.contains(&rate) {
            return Err(ProjectError::Invalid(format!("{rate} Hz is not a usable sample rate")));
        }
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: rate,
            bits_per_sample: format.bits(),
            sample_format: if format == WavFormat::Float {
                hound::SampleFormat::Float
            } else {
                hound::SampleFormat::Int
            },
        };
        let file = Atomic::create(path)?;
        let out = hound::WavWriter::new(BufWriter::new(file.handle()?), spec).map_err(|e| failed(path, e))?;
        Ok(Self {
            out: Some(out),
            file,
            path: path.to_owned(),
            format,
            dither: (dither && format != WavFormat::Float).then(|| Rng::new(0x5EED)),
            frames: 0,
            report: WavReport { peak: 0.0, clipped: 0 },
        })
    }

    pub fn write(&mut self, frames: &[[f32; 2]]) -> Result<(), ProjectError> {
        self.frames += frames.len() as u64;
        if self.frames > self.format.max_frames() {
            return Err(ProjectError::TooLarge("a WAV file cannot exceed 4 GB; export a shorter part".into()));
        }
        let Some(out) = &mut self.out else { return Ok(()) };
        let float = self.format == WavFormat::Float;
        let full = ((1i64 << (self.format.bits() - 1)) - 1) as f64;
        for &x in frames.iter().flatten() {
            let finite = x.is_finite();
            let x = if finite { x } else { 0.0 };
            self.report.peak = self.report.peak.max(x.abs());
            self.report.clipped += usize::from(!finite || (!float && x.abs() > 1.0));
            let r = if float {
                out.write_sample(x)
            } else {
                let noise = self.dither.as_mut().map_or(0.0, |r| (r.unit() - r.unit()) as f64);
                out.write_sample((x as f64 * full + noise).round().clamp(-full, full) as i32)
            };
            r.map_err(|e| failed(&self.path, e))?;
        }
        Ok(())
    }

    /// Complete the file and put it in place.
    pub fn finish(mut self) -> Result<WavReport, ProjectError> {
        if let Some(out) = self.out.take() {
            out.finalize().map_err(|e| failed(&self.path, e))?;
        }
        self.file.commit()?;
        Ok(self.report)
    }
}

fn failed(path: &Path, e: hound::Error) -> ProjectError {
    let e = match e {
        hound::Error::IoError(e) => e,
        e => std::io::Error::other(e),
    };
    ProjectError::io("write", path)(e)
}

/// Write a whole stereo file at once; see [`WavWriter`].
pub fn write_wav(
    path: &Path,
    frames: &[[f32; 2]],
    rate: u32,
    format: WavFormat,
    dither: bool,
) -> Result<WavReport, ProjectError> {
    if frames.len() as u64 > format.max_frames() {
        return Err(ProjectError::TooLarge("a WAV file cannot exceed 4 GB; export a shorter part".into()));
    }
    let mut w = WavWriter::create(path, rate, format, dither)?;
    w.write(frames)?;
    w.finish()
}
