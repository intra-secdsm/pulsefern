use crate::{ProjectError, asset::RATES, disk, make_asset};
use pf_model::{Asset, MAX_SAMPLE_FRAMES, SampleData};
use std::fs::File;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use symphonia::core::errors::Error;
use symphonia::core::formats::{TrackType, probe::Hint};
use symphonia::core::io::MediaSourceStream;

/// Decode a WAV, FLAC, OGG Vorbis or MP3 file. Mono is played on both sides;
/// of surround files the first two channels are kept. The asset has id 0.
pub fn import_sample(path: &Path) -> Result<Asset, ProjectError> {
    let fail = |reason: String| ProjectError::Audio { path: path.to_owned(), reason };
    let (file, _) = disk::open(path).map_err(|e| match e {
        ProjectError::NotAProject(_) => fail("it is not a sound file".into()),
        e => e,
    })?;
    let ext = path.extension().and_then(|e| e.to_str());
    // A decoder bug triggered by a broken file must not take the program down.
    let data = catch_unwind(AssertUnwindSafe(|| decode(file, ext)))
        .unwrap_or_else(|_| Err("the file is damaged".into()))
        .map_err(fail)?;
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    // Only the file name: a full path would reveal the user's folders to
    // whoever receives the project.
    let source = format!("Imported from {}", path.file_name().unwrap_or_default().to_string_lossy());
    Ok(make_asset(&name, &source, data))
}

fn decode(file: File, ext: Option<&str>) -> Result<SampleData, String> {
    let text = |e: Error| match e {
        Error::Unsupported(_) => "the format is not supported".into(),
        e => e.to_string(),
    };
    let mut hint = Hint::new();
    if let Some(e) = ext {
        hint.with_extension(e);
    }
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    let mut format =
        symphonia::default::get_probe().probe(&hint, stream, Default::default(), Default::default()).map_err(text)?;
    let track = format.default_track(TrackType::Audio).ok_or("it contains no audio")?;
    let id = track.id;
    let params = track.codec_params.as_ref().and_then(|c| c.audio()).ok_or("it contains no audio")?;
    let mut decoder = symphonia::default::get_codecs().make_audio_decoder(params, &Default::default()).map_err(text)?;

    let mut out = SampleData { rate: 0, frames: vec![] };
    let mut buf: Vec<f32> = vec![];
    // Errors from the container end the file: a truncated recording is still
    // worth having. Single unreadable packets are skipped.
    while let Ok(Some(packet)) = format.next_packet() {
        if packet.track_id != id {
            continue;
        }
        let audio = match decoder.decode(&packet) {
            Ok(a) => a,
            Err(Error::DecodeError(_) | Error::IoError(_)) => continue,
            Err(e) => return Err(text(e)),
        };
        let (rate, channels) = (audio.spec().rate(), audio.num_planes());
        if audio.frames() == 0 || channels == 0 {
            continue;
        }
        if out.frames.is_empty() {
            out.rate = rate;
        } else if rate != out.rate {
            return Err("its sample rate changes part-way".into());
        }
        if out.frames.len() + audio.frames() > MAX_SAMPLE_FRAMES {
            return Err("it is longer than ten minutes at 48 kHz".into());
        }
        audio.copy_to_vec_interleaved(&mut buf);
        out.frames.extend(buf.chunks_exact(channels).map(|f| [f[0], f[1.min(channels - 1)]]));
    }
    if out.frames.is_empty() {
        return Err("it contains no readable audio".into());
    }
    if !RATES.contains(&out.rate) {
        return Err(format!("its sample rate of {} Hz is not supported", out.rate));
    }
    Ok(out)
}
