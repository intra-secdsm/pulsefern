//! Two wavetable oscillators with unison, over a library computed once.
use crate::keys::{CONTROL, Keys, Source};
use crate::matrix::Values;
use pf_dsp::*;
use pf_model::wavetable::*;
use pf_model::{Instrument, InstrumentKind, TABLES, pitch_hz, voice};
use std::f64::consts::{PI, TAU};
use std::sync::OnceLock;

const FRAMES: usize = 16;
/// Harmonics in the fullest version of a frame; each further one has half.
const HARMONICS: usize = 512;
const LEVELS: usize = 10;
/// Points per cycle of the highest harmonic, for clean interpolation.
const OVERSAMPLE: usize = 8;
const MAX_UNISON: usize = 5;

const fn len_of(level: usize) -> usize {
    let n = (HARMONICS >> level) * OVERSAMPLE;
    if n < 256 { 256 } else { n }
}
/// Copies of the neighbouring points around each cycle, so that four points in
/// a row can be read anywhere.
const GUARD: usize = 3;
const OFFSETS: [usize; LEVELS + 1] = {
    let mut o = [0; LEVELS + 1];
    let mut i = 0;
    while i < LEVELS {
        o[i + 1] = o[i] + len_of(i) + GUARD;
        i += 1;
    }
    o
};
const FRAME_SIZE: usize = OFFSETS[LEVELS];

/// All tables with their band-limited versions, one after another.
pub struct Library(Vec<f32>);

type Spectrum = [(f64, f64); HARMONICS + 1];

/// In-place radix-2 transform with positive exponent, unscaled.
fn transform(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    let bits = n.trailing_zeros();
    for i in 0..n {
        let j = i.reverse_bits() >> (usize::BITS - bits);
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut size = 2;
    while size <= n {
        let half = size / 2;
        for k in 0..half {
            let (s, c) = (TAU * k as f64 / size as f64).sin_cos();
            for a in (k..n).step_by(size) {
                let b = a + half;
                let (x, y) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                (re[b], im[b]) = (re[a] - x, im[a] - y);
                (re[a], im[a]) = (re[a] + x, im[a] + y);
            }
        }
        size *= 2;
    }
}

/// Cosine and sine amplitude of each harmonic of a frame; `t` runs 0..1.
fn spectrum(table: usize, t: f64) -> Spectrum {
    let mut s = [(0.0, 0.0); HARMONICS + 1];
    let bump = |x: f64, at: f64, w: f64| (-((x - at) / w).powi(2)).exp();
    let hash = |a: u64, b: u64| pf_model::hash64(&[a, b]) as f64 / u64::MAX as f64 * 2.0 - 1.0;
    if table == 6 {
        // A sine folded back on itself more and more often.
        let n = HARMONICS * OVERSAMPLE;
        let gain = 0.5 * 24f64.powf(t);
        let mut re: Vec<f64> = (0..n).map(|i| (gain * (TAU * i as f64 / n as f64).sin() + 0.3 * t).sin()).collect();
        let mut im = vec![0.0; n];
        transform(&mut re, &mut im);
        for k in 1..=HARMONICS {
            s[k] = (re[k] * 2.0 / n as f64, im[k] * 2.0 / n as f64);
        }
        return s;
    }
    for (k, s) in s.iter_mut().enumerate().skip(1) {
        let n = k as f64;
        *s = match table {
            // Harmonics enter from the bottom.
            0 => {
                let top = 512f64.powf(t);
                (0.0, (1.0 / n) * (-((n - 1.0) / top).powi(2)).exp())
            }
            1 => {
                let w = 0.5 * 0.05f64.powf(t);
                ((PI * n * w).sin() / n * 2.0, 0.0)
            }
            // Formants of ah, eh, ee, oh, oo, in harmonics of a low voice.
            2 => {
                const V: [[f64; 3]; 5] =
                    [[7.3, 11.0, 24.0], [5.3, 18.0, 25.0], [2.7, 23.0, 30.0], [5.0, 8.0, 24.0], [2.9, 7.0, 22.0]];
                let x = t * 4.0;
                let i = (x as usize).min(3);
                let f = |j: usize| V[i][j] + (V[i + 1][j] - V[i][j]) * (x - i as f64);
                let a = bump(n, f(0), 1.6) + 0.55 * bump(n, f(1), 2.2) + 0.3 * bump(n, f(2), 3.2);
                (0.0, a + 0.25 * bump(n, 1.0, 1.0) + 0.02 / n)
            }
            3 => (0.0, n.powf(-0.8) * (PI * (n - 1.0) * (0.03 + 0.45 * t)).cos()),
            // A few far-apart partials trading places.
            4 => {
                const P: [f64; 9] = [1.0, 3.0, 4.0, 7.0, 11.0, 16.0, 23.0, 31.0, 42.0];
                match P.iter().position(|p| *p == n) {
                    Some(i) => (0.0, bump(i as f64, t * 6.0, 1.8) * 0.8 + 0.5 / (1.0 + i as f64 * 2.0)),
                    None => (0.0, 0.0),
                }
            }
            // One harmonic after another over a constant fundamental.
            5 => (0.0, bump(n, 1.0 + t * 15.0, 0.75) + if k == 1 { 0.6 } else { 0.0 }),
            _ => {
                let x = t * 5.0;
                let (i, f) = (x.floor(), x.fract());
                let at =
                    |c: u64| hash(k as u64 * 2 + c, i as u64) * (1.0 - f) + hash(k as u64 * 2 + c, i as u64 + 1) * f;
                (at(0) * n.powf(-0.75), at(1) * n.powf(-0.75))
            }
        };
    }
    s
}

impl Library {
    fn build() -> Self {
        let mut all = Vec::with_capacity(TABLES.len() * FRAMES * FRAME_SIZE);
        for table in 0..TABLES.len() {
            for frame in 0..FRAMES {
                let s = spectrum(table, frame as f64 / (FRAMES - 1) as f64);
                let start = all.len();
                for level in 0..LEVELS {
                    let n = len_of(level);
                    let (mut re, mut im) = (vec![0.0; n], vec![0.0; n]);
                    for k in 1..=HARMONICS >> level {
                        // cos and sin parts of a real wave, from its positive half.
                        (re[k], im[k]) = (s[k].0, -s[k].1);
                    }
                    transform(&mut re, &mut im);
                    let point = |i: usize| re[i % n] as f32;
                    all.extend((n - 1..n + n + 2).map(point));
                }
                // Equal loudness, but no frame may peak far above the others.
                let full = &all[start + 1..=start + len_of(0)];
                let rms = (full.iter().map(|x| x * x).sum::<f32>() / full.len() as f32).sqrt();
                let peak = full.iter().fold(0.0f32, |a, x| a.max(x.abs()));
                let gain = (0.5 / rms).min(1.4 / peak);
                all[start..].iter_mut().for_each(|x| *x *= gain);
            }
        }
        Self(all)
    }
    /// The shared library. The first call computes it, so make it off the audio thread.
    pub fn get() -> &'static Library {
        static LIBRARY: OnceLock<Library> = OnceLock::new();
        LIBRARY.get_or_init(Library::build)
    }
    /// One cycle of a table at a position of 0..1, for display.
    pub fn cycle(&self, table: usize, pos: f32, points: usize) -> Vec<f32> {
        let look = Look::new(2.0 / HARMONICS as f32);
        (0..points).map(|i| self.read(table, pos * (FRAMES - 1) as f32, i as f32 / points as f32, look)).collect()
    }
    /// `pos` in frames, `phase` in 0..1.
    #[inline]
    fn read(&self, table: usize, pos: f32, phase: f32, look: Look) -> f32 {
        let frame = (pos as u32 as usize).min(FRAMES - 2);
        let f = pos - frame as f32;
        let base = (table * FRAMES + frame) * FRAME_SIZE;
        let at = |level: usize| {
            let x = phase * len_of(level) as f32;
            let i = x as u32 as usize;
            let t = x - i as f32;
            let start = base + OFFSETS[level] + i;
            let four = |start: usize| self.0.get(start..start + 4).and_then(|w| w.first_chunk::<4>()).copied();
            let (a, b) = (four(start).unwrap_or_default(), four(start + FRAME_SIZE).unwrap_or_default());
            let p: [f32; 4] = std::array::from_fn(|k| a[k] + (b[k] - a[k]) * f);
            // Hermite interpolation through the two middle points.
            let m = 0.5 * (p[2] - p[0]);
            let c3 = 1.5 * (p[1] - p[2]) + 0.5 * (p[3] - p[0]);
            let c2 = p[0] - 2.5 * p[1] + 2.0 * p[2] - 0.5 * p[3];
            ((c3 * t + c2) * t + m) * t + p[1]
        };
        let a = at(look.level);
        if look.fade == 0.0 { a } else { a + (at(look.level + 1) - a) * look.fade }
    }
}

/// Which band-limited versions suit a pitch.
#[derive(Clone, Copy, Debug, Default)]
struct Look {
    level: usize,
    fade: f32,
}

impl Look {
    fn new(dt: f32) -> Self {
        Self::of((2.0 * HARMONICS as f32 * dt).max(1e-6).log2())
    }
    /// `x` counts octaves above the pitch at which the fullest version just
    /// fits below half the sample rate. Takes the first version that fits, and
    /// over the last third of its octave blends into the next, so that gliding
    /// never drops an octave of harmonics at once.
    fn of(x: f32) -> Self {
        let level = x.ceil().max(0.0);
        if level as usize >= LEVELS - 1 {
            return Self { level: LEVELS - 1, fade: 0.0 };
        }
        Self { level: level as usize, fade: (1.0 - 3.0 * (level - x)).clamp(0.0, 1.0) }
    }
}

#[derive(Clone)]
pub struct WaveVoice {
    phase: [[f32; 2]; MAX_UNISON],
    dt: [[f32; 2]; MAX_UNISON],
    look: [[Look; 2]; MAX_UNISON],
    pan: [[(f32, f32); 2]; MAX_UNISON],
    /// Pitch of each oscillator against the note, in octaves and as a ratio.
    ratio: [[(f32, f32); 2]; MAX_UNISON],
    /// Unison, spread, width, second pitch and mix that `pan` and `ratio` are for.
    made: [f32; 5],
    uni: usize,
    table: [usize; 2],
    pos: [f32; 2],
    pos_step: [f32; 2],
    /// Levels of both oscillators, sub and noise.
    level: [f32; 4],
    step: [f32; 4],
    sub: Osc,
    sub_dt: f32,
    noise: Noise,
    fresh: bool,
}

pub type WaveSynth = Keys<WaveVoice>;

impl WaveSynth {
    pub fn new(i: &Instrument, rate: f32) -> Self {
        Self::with_data(i, Library::get(), rate)
    }
}

impl Source for WaveVoice {
    const KIND: InstrumentKind = InstrumentKind::Wavetable;
    const VOICES: usize = 12;
    type Data = &'static Library;

    fn new(seed: u32) -> Self {
        Self {
            phase: Default::default(),
            dt: Default::default(),
            look: Default::default(),
            pan: [[(1.0, 1.0); 2]; MAX_UNISON],
            ratio: [[(0.0, 1.0); 2]; MAX_UNISON],
            made: [f32::NAN; 5],
            uni: 1,
            table: [0; 2],
            pos: [0.0; 2],
            pos_step: [0.0; 2],
            level: [0.0; 4],
            step: [0.0; 4],
            sub: Osc::default(),
            sub_dt: 0.0,
            noise: Noise::new(seed + 401),
            fresh: true,
        }
    }
    fn start(&mut self, p: &Values, _: &&'static Library, fresh: bool) {
        if fresh {
            let random = p.get(PHASE) >= 0.5;
            for (u, pair) in self.phase.iter_mut().enumerate() {
                for x in pair {
                    // Unison copies need scattered phases in any case.
                    *x = if random || u > 0 { (self.noise.next() + 1.0) * 0.499 } else { 0.0 };
                }
            }
            self.sub = Osc::default();
            self.fresh = true;
        }
    }
    fn control(&mut self, p: &Values, pitch: f32, _: u8, _: &&'static Library, rate: f32) {
        self.uni = (p.get(UNISON) as usize).clamp(1, MAX_UNISON);
        let (spread, width) = (p.get(SPREAD), p.get(voice::WIDTH));
        let semi = p.get(B_SEMI) + p.get(B_FINE) * 0.01;
        let mix = p.get(MIX);
        let made = [self.uni as f32, spread, width, semi, mix];
        if self.made != made {
            self.made = made;
            for u in 0..self.uni {
                let x = if self.uni == 1 { 0.0 } else { 2.0 * u as f32 / (self.uni - 1) as f32 - 1.0 };
                let det = x * spread * 0.4;
                self.ratio[u] = [det, det + semi].map(|s| (s / 12.0, 2f32.powf(s / 12.0)));
                let side = |s: f32| pan_gains((s * width).clamp(-1.0, 1.0));
                self.pan[u] = [side(x), side(-x)];
            }
            if self.uni == 1 {
                // A single pair spreads only as far as both are heard.
                let lean = (mix * (1.0 - mix) * 4.0).min(1.0) * 0.5 * width;
                self.pan[0] = [pan_gains(-lean), pan_gains(lean)];
            }
        }
        let dt = pitch_hz(pitch) / rate;
        let octave = (2.0 * HARMONICS as f32 * dt).max(1e-6).log2();
        for u in 0..self.uni {
            self.dt[u] = self.ratio[u].map(|r| (dt * r.1).min(0.49));
            self.look[u] = self.ratio[u].map(|r| Look::of(octave + r.0));
        }
        self.sub_dt = dt * 0.5;
        self.table = [TABLE_A, TABLE_B].map(|i| (p.get(i) as usize).min(TABLES.len() - 1));
        let norm = 0.9 / (self.uni as f32).sqrt();
        let level = [(1.0 - mix) * norm, mix * norm, p.get(SUB) * 0.8, p.get(NOISE) * 0.45];
        let pos = [POS_A, POS_B].map(|i| p.get(i) * (FRAMES - 1) as f32);
        if std::mem::take(&mut self.fresh) {
            (self.level, self.pos) = (level, pos);
        }
        self.step = std::array::from_fn(|i| (level[i] - self.level[i]) / CONTROL as f32);
        self.pos_step = std::array::from_fn(|i| (pos[i] - self.pos[i]) / CONTROL as f32);
    }
    #[inline]
    fn next(&mut self, d: &&'static Library) -> [f32; 2] {
        for i in 0..4 {
            self.level[i] = (self.level[i] + self.step[i]).max(0.0);
        }
        for i in 0..2 {
            self.pos[i] = (self.pos[i] + self.pos_step[i]).clamp(0.0, (FRAMES - 1) as f32);
        }
        let mut out = [0.0; 2];
        for u in 0..self.uni {
            for o in 0..2 {
                if self.level[o] > 1e-5 {
                    let y = d.read(self.table[o], self.pos[o], self.phase[u][o], self.look[u][o]) * self.level[o];
                    out[0] += y * self.pan[u][o].0;
                    out[1] += y * self.pan[u][o].1;
                }
                let next = self.phase[u][o] + self.dt[u][o];
                self.phase[u][o] = if next >= 1.0 { next - 1.0 } else { next };
            }
        }
        let mut c = 0.0;
        if self.level[2] > 1e-5 {
            c += self.sub.next(Wave::Sine, self.sub_dt, 0.5) * self.level[2];
        }
        if self.level[3] > 1e-5 {
            c += self.noise.next() * self.level[3];
        }
        out.map(|x| x + c)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_are_level_centred_and_smooth_to_scan() {
        let lib = Library::get();
        assert_eq!(lib.0.len(), TABLES.len() * FRAMES * FRAME_SIZE);
        for (t, name) in TABLES.iter().enumerate() {
            let cycles: Vec<_> = (0..=60).map(|i| lib.cycle(t, i as f32 / 60.0, 512)).collect();
            for c in &cycles {
                let rms = (c.iter().map(|x| x * x).sum::<f32>() / 512.0).sqrt();
                let mean = c.iter().sum::<f32>() / 512.0;
                let peak = c.iter().fold(0.0f32, |a, x| a.max(x.abs()));
                assert!((0.1..0.6).contains(&rms) && mean.abs() < 0.03 && peak < 1.8, "{name}: {rms} {mean} {peak}");
            }
            // Moving the position changes the sound, and never abruptly.
            let far =
                |a: &[f32], b: &[f32]| (a.iter().zip(b).map(|(x, y)| (x - y).powi(2)).sum::<f32>() / 512.0).sqrt();
            assert!(far(&cycles[0], &cycles[60]) > 0.1, "{name} does not change");
            let jump = cycles.windows(2).map(|w| far(&w[0], &w[1])).fold(0.0, f32::max);
            assert!(jump < 0.3, "{name} jumps by {jump}");
        }
    }
    #[test]
    fn no_level_reaches_past_half_the_sample_rate() {
        for i in 1..4_900 {
            let dt = i as f32 / 10_000.0;
            let l = Look::new(dt);
            assert!((HARMONICS >> l.level) as f32 * dt <= 0.5001, "{dt} {l:?}");
        }
    }
}
