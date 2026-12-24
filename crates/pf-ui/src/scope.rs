//! Oscilloscope and spectrum. The audio thread only leaves copies of its
//! output behind; everything here runs on the interface thread.
use crate::app::*;
use crate::theme::*;
use egui::*;
use pf_engine::SCOPE_FRAMES;
use std::f32::consts::TAU;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Display {
    Off,
    #[default]
    Wave,
    Spectrum,
}

/// Frames in one spectrum.
const FFT: usize = 4096;
/// Lowest level shown, in dB.
const FLOOR: f32 = -90.0;
const LOW: f32 = 20.0;
const HIGH: f32 = 20_000.0;

/// Levels in dB of the frequencies `k * rate / FFT`, for a full-scale sine at
/// 0 dB. `x` holds [`FFT`] samples.
fn spectrum(x: &[f32]) -> Vec<f32> {
    let n = x.len();
    debug_assert!(n.is_power_of_two());
    let bits = n.trailing_zeros();
    let mut a = vec![[0.0f32; 2]; n];
    for (i, v) in x.iter().enumerate() {
        // The Hann window halves a sine's height, and its energy is split
        // between two halves of the result: hence the factor of four.
        let w = 0.5 - 0.5 * (TAU * i as f32 / n as f32).cos();
        a[i.reverse_bits() >> (usize::BITS - bits)] = [v * w * 4.0 / n as f32, 0.0];
    }
    let mut len = 2;
    while len <= n {
        let half = len / 2;
        for k in 0..half {
            let (s, c) = (-TAU * k as f32 / len as f32).sin_cos();
            for i in (k..n).step_by(len) {
                let (p, q) = (a[i], a[i + half]);
                let t = [q[0] * c - q[1] * s, q[0] * s + q[1] * c];
                a[i] = [p[0] + t[0], p[1] + t[1]];
                a[i + half] = [p[0] - t[0], p[1] - t[1]];
            }
        }
        len *= 2;
    }
    a[..n / 2].iter().map(|z| 10.0 * (z[0] * z[0] + z[1] * z[1]).max(1e-12).log10()).collect()
}

/// Loudest level in each of `n` columns spaced evenly by pitch.
fn columns(levels: &[f32], rate: u32, n: usize) -> Vec<f32> {
    let bin = |f: f32| f * levels.len() as f32 * 2.0 / rate as f32;
    let edge = |i: usize| bin(LOW * (HIGH / LOW).powf(i as f32 / n as f32));
    (0..n)
        .map(|i| {
            let (a, b) = (edge(i), edge(i + 1));
            let (first, last) = (a.ceil() as usize, (b.ceil() as usize).min(levels.len()));
            if first < last {
                return levels[first..last].iter().fold(FLOOR, |m, v| m.max(*v));
            }
            // Low columns are narrower than the resolution: draw between.
            let (i, t) = (a as usize, a.fract());
            let at = |i: usize| levels.get(i).copied().unwrap_or(FLOOR);
            (at(i) * (1.0 - t) + at(i + 1) * t).max(FLOOR)
        })
        .collect()
}

/// Where to start drawing so that a steady tone stands still: the first rise
/// through zero with `width` frames left after it.
fn trigger(x: &[f32], width: usize) -> usize {
    let last = x.len().saturating_sub(width);
    (1..last).rev().find(|&i| x[i - 1] < 0.0 && x[i] >= 0.0).unwrap_or(last)
}

impl App {
    pub fn scope(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            for (d, n) in [(Display::Wave, "Waveform"), (Display::Spectrum, "Spectrum"), (Display::Off, "Off")] {
                ui.selectable_value(&mut self.view.display, d, n);
            }
        });
        let (rect, r) = ui.allocate_exact_size(vec2(300.0, 132.0), Sense::hover());
        let p = ui.painter().with_clip_rect(rect);
        p.rect_filled(rect, 4.0, WELL);
        r.widget_info(|| WidgetInfo::labeled(Role::Image, true, "Display of the output"));
        if self.view.display == Display::Off {
            return;
        }
        let mut buf = vec![[0.0; 2]; SCOPE_FRAMES];
        let Some(rate) = self.audio.scope(&mut buf) else { return };
        self.view.scope_shown = true;
        let small = FontId::proportional(9.5);
        if self.view.display == Display::Wave {
            let mono: Vec<f32> = buf.iter().map(|x| (x[0] + x[1]) * 0.5).collect();
            let width = (rate as usize / 50).min(SCOPE_FRAMES / 2);
            let at = trigger(&mono, width);
            for db in [0.0f32, -12.0] {
                let y = 10f32.powf(db / 20.0) * rect.height() * 0.47;
                for y in [rect.center().y - y, rect.center().y + y] {
                    p.hline(rect.x_range(), y, Stroke::new(1.0, LINE.gamma_multiply(0.6)));
                }
            }
            for (c, color) in [(1, Color32::from_rgb(120, 170, 255)), (0, GOOD)] {
                let line = buf[at..(at + width).min(buf.len())].iter().enumerate().map(|(i, x)| {
                    let x_at = rect.left() + rect.width() * i as f32 / width as f32;
                    pos2(x_at, rect.center().y - x[c].clamp(-1.2, 1.2) * rect.height() * 0.47)
                });
                p.add(Shape::line(line.collect(), Stroke::new(1.2, color)));
            }
            let text = "20 ms, left green and right blue";
            p.text(rect.left_bottom() + vec2(5.0, -3.0), Align2::LEFT_BOTTOM, text, small, DIM);
        } else {
            let mono: Vec<f32> = buf[SCOPE_FRAMES - FFT..].iter().map(|x| (x[0] + x[1]) * 0.5).collect();
            let levels = columns(&spectrum(&mono), rate, rect.width() as usize);
            // Fall slowly, so that short sounds can be read.
            let dt = ui.input(|i| i.stable_dt).min(0.1);
            let held = &mut self.view.spectrum;
            held.resize(levels.len(), FLOOR);
            held.iter_mut().zip(&levels).for_each(|(h, l)| *h = l.max(*h - 45.0 * dt));
            let y = |db: f32| rect.top() + rect.height() * (db / FLOOR).clamp(0.0, 1.0);
            for (f, n) in [(100.0f32, "100"), (1_000.0, "1k"), (10_000.0, "10k")] {
                let x = rect.left() + rect.width() * (f / LOW).ln() / (HIGH / LOW).ln();
                p.vline(x, rect.y_range(), Stroke::new(1.0, LINE.gamma_multiply(0.6)));
                p.text(pos2(x + 3.0, rect.top() + 2.0), Align2::LEFT_TOP, n, small.clone(), DIM);
            }
            for db in [-24.0, -48.0, -72.0] {
                p.hline(rect.x_range(), y(db), Stroke::new(1.0, LINE.gamma_multiply(0.6)));
            }
            for (i, v) in held.iter().enumerate().filter(|x| *x.1 > FLOOR) {
                p.vline(
                    rect.left() + i as f32 + 0.5,
                    y(*v)..=rect.bottom(),
                    Stroke::new(1.0, ACCENT.gamma_multiply(0.8)),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sine_shows_its_frequency_and_level() {
        for (f, amp) in [(100.0f32, 1.0f32), (1_000.0, 0.5), (10_000.0, 0.01)] {
            let x: Vec<f32> = (0..FFT).map(|i| amp * (TAU * f * i as f32 / 48_000.0).sin()).collect();
            let l = spectrum(&x);
            let top = (0..l.len()).max_by(|a, b| l[*a].total_cmp(&l[*b])).unwrap();
            assert!((top as f32 * 48_000.0 / FFT as f32 - f).abs() < 12.0, "{f}: bin {top}");
            let db = 20.0 * amp.log10();
            assert!((l[top] - db).abs() < 1.5, "{f}: {} instead of {db}", l[top]);
            let c = columns(&l, 48_000, 300);
            let col = (0..300).max_by(|a, b| c[*a].total_cmp(&c[*b])).unwrap();
            let shown = LOW * (HIGH / LOW).powf(col as f32 / 300.0);
            assert!((shown / f).ln().abs() < 0.12, "{f} is drawn at {shown}");
        }
        assert!(spectrum(&[0.0; FFT]).iter().all(|v| *v < -100.0));
    }

    #[test]
    fn a_steady_tone_stands_still() {
        let tone = |shift: usize| -> Vec<f32> { (0..8192).map(|i| ((i + shift) as f32 * 0.05).sin()).collect() };
        for s in [0, 13, 57, 400] {
            let x = tone(s);
            let at = trigger(&x, 960);
            assert!(at + 960 <= x.len() && x[at] >= 0.0 && x[at] < 0.06 && x[at + 1] > x[at]);
        }
        assert_eq!(trigger(&[0.5; 100], 40), 60, "without a crossing the latest part is shown");
    }
}
