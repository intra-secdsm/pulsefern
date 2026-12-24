//! Connects the engine to an output device, or to a silent clock when there is
//! none, and measures how the callback behaves.
mod stats;

pub use stats::{Report, Stats};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, ErrorKind, FromSample, SampleFormat, SizedSample, StreamConfig, SupportedBufferSize};
use pf_engine::{Due, Engine};
use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};

pub const BUFFER_CHOICES: [u32; 6] = [64, 128, 256, 512, 1024, 2048];
/// Largest slice rendered at once; longer device buffers are split.
const CHUNK: usize = 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceInfo {
    /// Stable identifier, suitable for storing in settings.
    pub id: String,
    pub name: String,
    pub host: String,
    pub is_default: bool,
}

/// What to open. `None` leaves the choice to the system.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AudioConfig {
    pub device: Option<String>,
    pub rate: Option<u32>,
    pub buffer: Option<u32>,
}

#[derive(Debug)]
pub struct AudioError(pub String);

impl fmt::Display for AudioError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for AudioError {}

impl From<cpal::Error> for AudioError {
    fn from(e: cpal::Error) -> Self {
        Self(match e.kind() {
            ErrorKind::DeviceBusy => "The audio device is in use by another program.".into(),
            ErrorKind::DeviceNotAvailable => "The audio device is no longer connected.".into(),
            ErrorKind::PermissionDenied => "The system refused access to the audio device.".into(),
            ErrorKind::UnsupportedConfig => "The device does not support this sample rate or buffer size.".into(),
            _ => e.to_string(),
        })
    }
}

/// Hosts in order of preference; a server is preferred to raw hardware access
/// because it lets other programs keep playing.
fn hosts() -> Vec<cpal::Host> {
    let mut ids = cpal::available_hosts();
    ids.sort_by_key(|h| match h.name().to_ascii_lowercase().as_str() {
        "pipewire" => 0,
        _ => 1,
    });
    ids.into_iter().filter_map(|h| cpal::host_from_id(h).ok()).collect()
}

/// ALSA offers a dozen aliases per card. Keep the defaults and one converting
/// device per output, addressed by card name because card numbers can change.
fn worth_listing(alsa: &str) -> bool {
    match alsa.strip_prefix("plughw:CARD=") {
        Some(card) => !card.starts_with(|c: char| c.is_ascii_digit()),
        None => matches!(alsa, "default" | "pipewire" | "pulse" | "jack"),
    }
}

/// Every output device on every available host. May take a moment.
pub fn list_devices() -> Vec<DeviceInfo> {
    let mut out: Vec<DeviceInfo> = vec![];
    for (n, h) in hosts().into_iter().enumerate() {
        let default = h.default_output_device().and_then(|d| d.id().ok());
        let Ok(devices) = h.output_devices() else { continue };
        for d in devices {
            let Ok(id) = d.id() else { continue };
            if h.id().name() == "ALSA" && !worth_listing(id.id()) {
                continue;
            }
            let name = d.description().map_or_else(|_| id.id().to_string(), |x| x.name().to_string());
            let info = DeviceInfo {
                is_default: n == 0 && default.as_ref() == Some(&id),
                id: id.to_string(),
                name,
                host: h.id().name().to_string(),
            };
            if !out.iter().any(|o| o.id == info.id) {
                out.push(info);
            }
        }
    }
    out
}

/// Flags raised by the stream's error callback for the interface to act on.
#[derive(Default)]
struct Signals {
    lost: AtomicBool,
    rebuild: AtomicBool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Health {
    Running,
    /// The device disappeared; the engine is gone and must be reopened.
    Lost,
    /// The stream needs rebuilding on the same device.
    Rebuild,
}

enum Backend {
    Device(#[allow(dead_code)] cpal::Stream),
    Silent { stop: Arc<AtomicBool>, thread: Option<std::thread::JoinHandle<()>> },
}

/// A running output. Dropping it stops the callback.
pub struct Output {
    backend: Backend,
    signals: Arc<Signals>,
    pub stats: Arc<Stats>,
    pub device: String,
    pub host: String,
    pub rate: u32,
    pub channels: u16,
    pub format: String,
    pub requested_buffer: Option<u32>,
}

impl Output {
    /// Open a device and start it. `make` builds the engine once the actual
    /// sample rate is known.
    pub fn open(cfg: &AudioConfig, make: impl FnOnce(u32) -> Engine) -> Result<Self, AudioError> {
        let hosts = hosts();
        let device = match &cfg.device {
            Some(id) => {
                let id: cpal::DeviceId = id.parse().map_err(|_| AudioError("Unknown audio device.".into()))?;
                hosts.iter().filter(|h| h.id() == id.host()).find_map(|h| h.device_by_id(&id))
            }
            None => hosts.iter().find_map(|h| h.default_output_device()),
        }
        .ok_or_else(|| AudioError("No audio output device was found.".into()))?;
        let default = device.default_output_config()?;
        let supported = match cfg.rate {
            Some(r) if r != default.sample_rate() => {
                let mut fits: Vec<_> =
                    device.supported_output_configs()?.filter(|c| c.contains_rate(r) && c.channels() >= 1).collect();
                // Stereo first, then the device's preferred sample format.
                fits.sort_by_key(|c| (c.channels() != 2, c.sample_format() != default.sample_format()));
                let best = fits.into_iter().next().and_then(|c| c.try_with_sample_rate(r));
                best.ok_or_else(|| AudioError(format!("The device does not support {r} Hz.")))?
            }
            _ => default,
        };
        let buffer = cfg.buffer.map(|b| match *supported.buffer_size() {
            SupportedBufferSize::Range { min, max } if min <= max => b.clamp(min.max(1), max.max(1)),
            _ => b,
        });
        let config = StreamConfig {
            channels: supported.channels(),
            sample_rate: supported.sample_rate(),
            buffer_size: buffer.map_or(BufferSize::Default, BufferSize::Fixed),
        };
        let stats = Arc::new(Stats::default());
        let signals = Arc::new(Signals::default());
        let cb = Callback::new(make(config.sample_rate), stats.clone(), config.channels, config.sample_rate);
        let format = supported.sample_format();
        let stream = match format {
            SampleFormat::F32 => start::<f32>(&device, config, cb, &signals),
            SampleFormat::F64 => start::<f64>(&device, config, cb, &signals),
            SampleFormat::I8 => start::<i8>(&device, config, cb, &signals),
            SampleFormat::I16 => start::<i16>(&device, config, cb, &signals),
            SampleFormat::I24 => start::<cpal::I24>(&device, config, cb, &signals),
            SampleFormat::I32 => start::<i32>(&device, config, cb, &signals),
            SampleFormat::U8 => start::<u8>(&device, config, cb, &signals),
            SampleFormat::U16 => start::<u16>(&device, config, cb, &signals),
            SampleFormat::U32 => start::<u32>(&device, config, cb, &signals),
            f => return Err(AudioError(format!("The device uses an unsupported sample format ({f})."))),
        }?;
        stream.play()?;
        Ok(Self {
            backend: Backend::Device(stream),
            signals,
            stats,
            device: device.description().map_or_else(|_| "Audio device".into(), |d| d.name().to_string()),
            host: device.id().map_or_else(|_| String::new(), |i| i.host().name().to_string()),
            rate: config.sample_rate,
            channels: config.channels,
            format: format.to_string(),
            requested_buffer: buffer,
        })
    }

    /// Keep the sequencer running without a device, discarding the audio.
    pub fn silent(engine: Engine) -> Self {
        let rate = engine.rate();
        let stats = Arc::new(Stats::default());
        let stop = Arc::new(AtomicBool::new(false));
        let mut cb = Callback::new(engine, stats.clone(), 2, rate);
        let quit = stop.clone();
        let thread = std::thread::spawn(move || {
            let mut buf = vec![0.0f32; 2 * 512];
            let start = Instant::now();
            let mut done = 0u64;
            while !quit.load(Relaxed) {
                let due = (start.elapsed().as_secs_f64() * rate as f64) as u64;
                // After a long suspend, skip ahead instead of racing to catch up.
                if due > done + rate as u64 {
                    done = due;
                }
                while done < due {
                    cb.fill(&mut buf);
                    done += 512;
                }
                std::thread::sleep(Duration::from_millis(4));
            }
        });
        Self {
            backend: Backend::Silent { stop, thread: Some(thread) },
            signals: Arc::default(),
            stats,
            device: "No audio device".into(),
            host: "silent".into(),
            rate,
            channels: 2,
            format: "f32".into(),
            requested_buffer: None,
        }
    }

    pub fn is_silent(&self) -> bool {
        matches!(self.backend, Backend::Silent { .. })
    }
    pub fn health(&self) -> Health {
        if self.signals.lost.load(Relaxed) {
            Health::Lost
        } else if self.signals.rebuild.load(Relaxed) {
            Health::Rebuild
        } else {
            Health::Running
        }
    }
    /// Pretend the device was unplugged, to exercise recovery.
    pub fn simulate_loss(&self) {
        self.signals.lost.store(true, Relaxed);
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        if let Backend::Silent { stop, thread } = &mut self.backend {
            stop.store(true, Relaxed);
            if let Some(t) = thread.take() {
                let _ = t.join();
            }
        }
    }
}

struct Callback {
    engine: Engine,
    stats: Arc<Stats>,
    channels: usize,
    rate: u32,
    scratch: Box<[f32; CHUNK * 2]>,
}

impl Callback {
    fn new(engine: Engine, stats: Arc<Stats>, channels: u16, rate: u32) -> Self {
        Self { engine, stats, channels: channels.max(1) as usize, rate, scratch: Box::new([0.0; CHUNK * 2]) }
    }

    fn fill<T: SizedSample + FromSample<f32>>(&mut self, out: &mut [T]) {
        let t = Instant::now();
        let frames = out.len() / self.channels;
        pf_rtcheck::section(|| {
            let gain = self.stats.monitor();
            let mut done = 0;
            for part in out.chunks_mut(CHUNK * self.channels) {
                let n = part.len() / self.channels;
                let buf = &mut self.scratch[..n * 2];
                // When the part is due, for matching received MIDI.
                let at = t + Duration::from_secs_f64(done as f64 / self.rate as f64);
                self.engine.process_at(buf, Some(Due { at, block: frames as u32 }));
                done += n;
                for (o, s) in part.chunks_exact_mut(self.channels).zip(buf.as_chunks::<2>().0) {
                    let [l, r] = s.map(|x| (x * gain).clamp(-1.0, 1.0));
                    if let [mono] = o {
                        *mono = T::from_sample((l + r) * 0.5);
                    } else {
                        o.fill(T::EQUILIBRIUM);
                        o[0] = T::from_sample(l);
                        o[1] = T::from_sample(r);
                    }
                }
            }
        });
        self.stats.record(frames as u32, self.rate, t.elapsed());
    }
}

fn start<T: SizedSample + FromSample<f32> + Send + 'static>(
    device: &cpal::Device,
    config: StreamConfig,
    mut cb: Callback,
    signals: &Arc<Signals>,
) -> Result<cpal::Stream, AudioError> {
    let (signals, stats) = (signals.clone(), cb.stats.clone());
    let on_error = move |e: cpal::Error| match e.kind() {
        ErrorKind::Xrun => stats.xrun(),
        ErrorKind::RealtimeDenied => stats.deny_realtime(),
        ErrorKind::DeviceChanged => {}
        ErrorKind::StreamInvalidated => signals.rebuild.store(true, Relaxed),
        ErrorKind::DeviceNotAvailable | ErrorKind::HostUnavailable => signals.lost.store(true, Relaxed),
        _ => stats.other_error(),
    };
    let timeout = Some(Duration::from_secs(5));
    Ok(device.build_output_stream(config, move |d: &mut [T], _: &_| cb.fill(d), on_error, timeout)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pf_model::*;

    fn engine() -> (Engine, pf_engine::Remote) {
        let mut p = Project::empty();
        let t = p.add_track("d", Instrument::new(InstrumentKind::Drum)).unwrap();
        let pid = p.tracks[0].patterns[0].id;
        p.add_note(t, pid, Note::new(0, STEP, 0)).unwrap();
        let (mut e, r) = Engine::new(&p, 48_000);
        e.handle(pf_engine::Command::Play { tick: 0, count_in: 0 });
        (e, r)
    }

    #[test]
    fn channel_layouts_and_formats() {
        fn go<T: SizedSample + FromSample<f32>>(ch: u16) -> Vec<T> {
            let mut cb = Callback::new(engine().0, Arc::default(), ch, 48_000);
            let mut out = vec![T::EQUILIBRIUM; 5_000 * ch as usize];
            cb.fill(&mut out);
            out
        }
        let s = go::<f32>(2);
        assert!(s.iter().any(|x| x.abs() > 0.1));
        let m = go::<f32>(1);
        assert!((m[300] - (s[600] + s[601]) * 0.5).abs() < 1e-6);
        let six = go::<i16>(6);
        assert!(six.chunks(6).all(|f| f[2..] == [0; 4]));
        assert!((six[6 * 300] as f32 / 32_768.0 - s[600]).abs() < 1e-3);
        assert!(go::<u8>(2).iter().any(|x| *x != 128));
    }

    #[test]
    fn silent_output_keeps_time() {
        let (e, r) = engine();
        let o = Output::silent(e);
        std::thread::sleep(Duration::from_millis(300));
        assert!(r.telemetry.playing.load(Relaxed));
        let ticks = r.telemetry.tick.load(Relaxed);
        assert!((400..900).contains(&ticks), "{ticks}");
        assert_eq!(o.health(), Health::Running);
        o.simulate_loss();
        assert_eq!(o.health(), Health::Lost);
    }

    #[test]
    fn alsa_aliases_are_hidden() {
        let ids = [
            "default",
            "hw:CARD=0,DEV=3",
            "plughw:CARD=0,DEV=3",
            "plughw:CARD=Generic,DEV=0",
            "surround51:CARD=Generic",
        ];
        let kept: Vec<_> = ids.into_iter().filter(|i| worth_listing(i)).collect();
        assert_eq!(kept, ["default", "plughw:CARD=Generic,DEV=0"]);
    }

    #[test]
    fn unknown_device_is_an_error() {
        let cfg = AudioConfig { device: Some("nonsense".into()), ..Default::default() };
        assert!(Output::open(&cfg, |_| engine().0).is_err());
    }
}
