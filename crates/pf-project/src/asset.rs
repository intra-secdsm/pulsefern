//! Samples as stored: 32-bit float stereo WAV with one fixed header layout, so
//! equal audio always has equal bytes and the file name can be its hash.
use crate::MAX_AUDIO_BYTES;
use pf_model::*;
use sha2::{Digest, Sha256};
use std::io::{self, ErrorKind, Read};
use std::ops::RangeInclusive;

pub const HEADER: usize = 58;
pub const FRAME: usize = 8;
pub const RATES: RangeInclusive<u32> = 1_000..=768_000;

fn hex(d: impl AsRef<[u8]>) -> String {
    d.as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

/// Lower-case hexadecimal SHA-256.
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex(Sha256::digest(bytes))
}

/// Accept only what [`hash`] can produce, which also rules out path tricks.
pub fn is_hash(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Path of a sample relative to the manifest.
pub fn asset_path(hash: &str) -> String {
    format!("assets/{hash}.wav")
}

fn header(rate: u32, frames: u32) -> [u8; HEADER] {
    let data = frames * FRAME as u32;
    let mut h = [0; HEADER];
    let mut at = 0;
    let mut put = |b: &[u8]| {
        h[at..at + b.len()].copy_from_slice(b);
        at += b.len();
    };
    put(b"RIFF");
    put(&(data + HEADER as u32 - 8).to_le_bytes());
    put(b"WAVEfmt ");
    put(&18u32.to_le_bytes());
    put(&3u16.to_le_bytes()); // IEEE float
    put(&2u16.to_le_bytes());
    put(&rate.to_le_bytes());
    put(&(rate * FRAME as u32).to_le_bytes());
    put(&(FRAME as u16).to_le_bytes());
    put(&32u16.to_le_bytes());
    put(&0u16.to_le_bytes());
    put(b"fact");
    put(&4u32.to_le_bytes());
    put(&frames.to_le_bytes());
    put(b"data");
    put(&data.to_le_bytes());
    h
}

/// Whether audio respects the limits that make it loadable again.
pub fn check(d: &SampleData) -> Result<(), &'static str> {
    if !RATES.contains(&d.rate) {
        Err("unsupported sample rate")
    } else if d.frames.len() > MAX_SAMPLE_FRAMES {
        Err("longer than ten minutes at 48 kHz")
    } else if d.frames.iter().flatten().any(|x| !x.is_finite()) {
        Err("contains invalid sample values")
    } else {
        Ok(())
    }
}

/// Pass the stored form of checked audio to `sink` piece by piece.
pub fn encode<E>(d: &SampleData, mut sink: impl FnMut(&[u8]) -> Result<(), E>) -> Result<(), E> {
    sink(&header(d.rate, d.frames.len() as u32))?;
    let mut buf = Vec::with_capacity(4096 * FRAME);
    for part in d.frames.chunks(4096) {
        buf.clear();
        buf.extend(part.iter().flatten().flat_map(|x| x.to_le_bytes()));
        sink(&buf)?;
    }
    Ok(())
}

pub fn hash(d: &SampleData) -> String {
    let mut h = Sha256::new();
    let Ok(()) = encode(d, |b| {
        h.update(b);
        Ok::<_, std::convert::Infallible>(())
    });
    hex(h.finalize())
}

/// Read stored audio and check it against its hash. Memory grows only as data
/// arrives, and `budget` limits the bytes accepted over a whole project.
pub fn decode(mut r: impl Read, expected: &str, budget: &mut u64) -> Result<SampleData, String> {
    let text = |e: io::Error| match e.kind() {
        ErrorKind::UnexpectedEof => "ends too early".to_string(),
        _ => e.to_string(),
    };
    let mut head = [0; HEADER];
    r.read_exact(&mut head).map_err(text)?;
    let word = |i: usize| u32::from_le_bytes([head[i], head[i + 1], head[i + 2], head[i + 3]]);
    let (rate, frames) = (word(24), word(46) as usize);
    if frames > MAX_SAMPLE_FRAMES || !RATES.contains(&rate) || head != header(rate, frames as u32) {
        return Err("is not stored in the expected format".into());
    }
    let mut left = frames * FRAME;
    *budget = budget
        .checked_sub((HEADER + left) as u64)
        .ok_or_else(|| format!("does not fit: a project can hold {} MB of samples", MAX_AUDIO_BYTES >> 20))?;
    let mut sha = Sha256::new();
    sha.update(head);
    let mut out = SampleData { rate, frames: vec![] };
    let mut buf = vec![0; 8192 * FRAME];
    while left > 0 {
        let part = &mut buf[..left.min(8192 * FRAME)];
        r.read_exact(part).map_err(text)?;
        sha.update(&*part);
        left -= part.len();
        out.frames.extend(
            part.as_chunks::<FRAME>()
                .0
                .iter()
                .map(|b| [f32::from_le_bytes([b[0], b[1], b[2], b[3]]), f32::from_le_bytes([b[4], b[5], b[6], b[7]])]),
        );
    }
    // Reaching the end also makes the archive reader verify its checksum.
    if r.read(&mut [0]).map_err(text)? != 0 || hex(sha.finalize()) != expected {
        return Err("has been altered or damaged".into());
    }
    check(&out)?;
    Ok(out)
}

/// Wrap audio as a project asset with id 0; the caller assigns a real id.
/// Invalid values become silence and anything past the length limit is cut.
pub fn make_asset(name: &str, source: &str, mut data: SampleData) -> Asset {
    data.rate = data.rate.clamp(*RATES.start(), *RATES.end());
    data.frames.truncate(MAX_SAMPLE_FRAMES);
    data.frames.iter_mut().flatten().filter(|x| !x.is_finite()).for_each(|x| *x = 0.0);
    let hash = hash(&data);
    Asset { id: AssetId(0), name: name.into(), source: source.into(), hash, data: Some(data.into()) }
}
