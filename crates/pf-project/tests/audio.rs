//! Sample import and WAV export.
mod common;
use common::*;
use pf_model::*;
use pf_project::*;
use std::path::Path;

fn data(p: &Path) -> std::sync::Arc<SampleData> {
    import_sample(p).unwrap().data.unwrap()
}

#[test]
fn wav_import_keeps_values_at_every_depth() {
    let d = Dir::new("depths");
    let wave = |i: usize| ((i * 37 % 200) as f32 / 100.0 - 1.0) * 0.9;
    for channels in [1u16, 2, 4] {
        for (bits, float) in [(8, false), (16, false), (24, false), (32, false), (32, true)] {
            let path = d.at(&format!("{channels}-{bits}-{float}.wav"));
            let sample_format = if float { hound::SampleFormat::Float } else { hound::SampleFormat::Int };
            let spec = hound::WavSpec { channels, sample_rate: 44_100, bits_per_sample: bits, sample_format };
            let mut w = hound::WavWriter::create(&path, spec).unwrap();
            for i in 0..1000 {
                for c in 0..channels as usize {
                    let x = wave(i + c * 11);
                    if float {
                        w.write_sample(x).unwrap();
                    } else {
                        w.write_sample((x as f64 * 2f64.powi(bits as i32 - 1)).round() as i32).unwrap();
                    }
                }
            }
            w.finalize().unwrap();
            let a = data(&path);
            assert_eq!((a.rate, a.frames.len()), (44_100, 1000), "{path:?}");
            let step = if float { 0.0 } else { 2f32.powi(1 - bits as i32) + 1e-7 };
            for (i, f) in a.frames.iter().enumerate() {
                let right = wave(i + if channels == 1 { 0 } else { 11 });
                assert!((f[0] - wave(i)).abs() <= step && (f[1] - right).abs() <= step, "{path:?} {i} {f:?}");
            }
        }
    }
}

#[test]
fn compressed_formats_decode_to_the_same_tone() {
    // Quarter-second 1 kHz sines at half scale, made with GStreamer's encoders.
    for (file, rate, slack) in
        [("tone-stereo.flac", 44_100, 2e-3f32), ("tone-mono.ogg", 48_000, 0.05), ("tone-stereo.mp3", 44_100, 0.05)]
    {
        let a = import_sample(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(file)).unwrap();
        assert_eq!(a.id, AssetId(0));
        assert_eq!(a.name, file.split('.').next().unwrap());
        assert_eq!(a.source, format!("Imported from {file}"));
        let s = a.data.unwrap();
        assert_eq!(s.rate, rate);
        assert!((11_900..=14_500).contains(&s.frames.len()), "{file}: {}", s.frames.len());
        let mid = &s.frames[3_000..9_000];
        let peak = mid.iter().fold(0.0f32, |m, f| m.max(f[0].abs()));
        assert!((peak - 0.5).abs() < slack, "{file}: peak {peak}");
        assert!(mid.iter().all(|f| (f[0] - f[1]).abs() < 0.01));
        let rising = mid.windows(2).filter(|w| w[0][0] < 0.0 && w[1][0] >= 0.0).count() as f32;
        assert!((rising * rate as f32 / 6_000.0 - 1_000.0).abs() < 10.0, "{file}: {rising}");
    }
}

#[test]
fn broken_sound_files_are_refused_or_cut_short() {
    let d = Dir::new("broken-audio");
    for junk in [&b""[..], b"RIFF", b"RIFF\xff\xff\xff\xffWAVEfmt \xff\xff\xff\xff", b"fLaC\0\0\0\0", b"OggS", b"text"]
    {
        let path = d.at("junk.wav");
        std::fs::write(&path, junk).unwrap();
        let e = import_sample(&path).unwrap_err();
        assert!(matches!(e, ProjectError::Audio { .. }), "{e}");
    }
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");
    let mut rng = Rng::new(5);
    for f in std::fs::read_dir(dir).unwrap() {
        let f = f.unwrap().path();
        let good = std::fs::read(&f).unwrap();
        let path = d.at(f.file_name().unwrap().to_str().unwrap());
        std::fs::write(&path, &good[..good.len() * 2 / 3]).unwrap();
        // The headers alone take up most of the small OGG file.
        let headers_cut = f.extension().is_some_and(|e| e == "ogg");
        assert!(headers_cut || data(&path).frames.len() > 1_000, "{f:?}: the readable part should be kept");
        for _ in 0..150 {
            let mut b = good.clone();
            for _ in 0..4 {
                let at = if rng.chance(0.5) { rng.below(200) } else { rng.below(b.len()) };
                b[at] = rng.next_u64() as u8;
            }
            std::fs::write(&path, &b).unwrap();
            if let Ok(a) = import_sample(&path) {
                assert!(a.data.unwrap().frames.iter().flatten().all(|x| x.is_finite()));
            }
        }
    }
}

#[test]
fn exported_wav_files_are_correct() {
    let d = Dir::new("export");
    let path = d.at("mix.wav");
    let frames: Vec<[f32; 2]> = (0..4_800).map(|i| [(i as f32 * 0.05).sin() * 0.5, 0.25]).collect();
    for (format, bits) in [(WavFormat::Pcm16, 16), (WavFormat::Pcm24, 24)] {
        for dither in [false, true] {
            let r = write_wav(&path, &frames, 48_000, format, dither).unwrap();
            assert!(r.clipped == 0 && (r.peak - 0.5).abs() < 1e-3);
            let first = std::fs::read(&path).unwrap();
            write_wav(&path, &frames, 48_000, format, dither).unwrap();
            assert!(std::fs::read(&path).unwrap() == first, "export must repeat exactly");
            let r = hound::WavReader::open(&path).unwrap();
            let s = r.spec();
            assert_eq!((s.channels, s.sample_rate, s.bits_per_sample), (2, 48_000, bits));
            assert_eq!(r.duration(), 4_800);
            let step = 2f32.powi(1 - bits as i32) * if dither { 1.6 } else { 0.6 } + 1e-6;
            let back = data(&path);
            let off = |a: &[f32; 2], b: &[f32; 2]| (a[0] - b[0]).abs().max((a[1] - b[1]).abs());
            assert!(back.frames.iter().zip(&frames).all(|(a, b)| off(a, b) <= step + 0.5 * 2f32.powi(1 - bits as i32)));
        }
    }
}

#[test]
fn files_written_in_pieces_are_complete_or_absent() {
    let d = Dir::new("pieces");
    let frames: Vec<[f32; 2]> = (0..5_000).map(|i| [(i as f32 * 0.05).sin() * 1.8, -0.25]).collect();
    // Floating point keeps what is above full scale, bit for bit.
    let path = d.at("f.wav");
    let mut w = WavWriter::create(&path, 96_000, WavFormat::Float, false).unwrap();
    for part in frames.chunks(777) {
        w.write(part).unwrap();
        assert!(!path.exists(), "nothing appears under the final name before it is done");
    }
    let r = w.finish().unwrap();
    assert!(r.clipped == 0 && r.peak > 1.79);
    let back = data(&path);
    assert!(back.rate == 96_000 && back.frames == frames);
    // In pieces or at once, the bytes are the same.
    write_wav(&d.at("a.wav"), &frames, 48_000, WavFormat::Pcm16, true).unwrap();
    let mut w = WavWriter::create(&d.at("b.wav"), 48_000, WavFormat::Pcm16, true).unwrap();
    frames.chunks(100).for_each(|p| w.write(p).unwrap());
    w.finish().unwrap();
    assert!(std::fs::read(d.at("a.wav")).unwrap() == std::fs::read(d.at("b.wav")).unwrap());
    // Giving up leaves nothing behind.
    let mut w = WavWriter::create(&d.at("c.wav"), 48_000, WavFormat::Pcm24, false).unwrap();
    w.write(&frames).unwrap();
    drop(w);
    assert_eq!(std::fs::read_dir(&d).unwrap().count(), 3);
}

#[test]
fn export_clips_safely_and_dither_is_unbiased() {
    let d = Dir::new("clip");
    let path = d.at("a.wav");
    let hot = [[1.0, -1.0], [1.5, -3.0], [f32::NAN, f32::INFINITY], [0.0, 0.0]];
    let r = write_wav(&path, &hot, 44_100, WavFormat::Pcm16, false).unwrap();
    assert_eq!(r, WavReport { peak: 3.0, clipped: 4 });
    let got: Vec<i16> = hound::WavReader::open(&path).unwrap().samples().map(Result::unwrap).collect();
    assert_eq!(got, [32767, -32767, 32767, -32767, 0, 0, 0, 0]);

    // A level between two steps survives as an average only thanks to dither.
    let level = 0.3 / 32767.0;
    write_wav(&path, &vec![[level; 2]; 50_000], 44_100, WavFormat::Pcm16, true).unwrap();
    let got: Vec<i16> = hound::WavReader::open(&path).unwrap().samples().map(Result::unwrap).collect();
    let mean = got.iter().map(|x| *x as f64).sum::<f64>() / got.len() as f64;
    assert!((mean - 0.3).abs() < 0.02, "{mean}");
    assert!(got.iter().all(|x| x.abs() <= 2));
}
