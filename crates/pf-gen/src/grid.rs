//! Where notes may go: maps rhythm templates onto any grid and meter, and
//! turns a seed into position-based random numbers.
use pf_model::{PPQ, STEP, TimeSig, hash64};

/// Template positions per bar: four beats of four.
pub(crate) const SLOTS: usize = 16;

/// A grid line that at least one template position falls on.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Slot {
    pub tick: u32,
    pub bar: u32,
    /// Sixteenths counted from the pattern start, for Euclidean lanes.
    pub index: u32,
    /// Template positions that land here; several can share a coarse line.
    mask: u16,
}

impl Slot {
    /// Position in the 16-slot template, preferring the strongest one.
    pub fn pos(&self) -> usize {
        let beats = self.mask & 0x1111;
        (if beats != 0 { beats } else { self.mask }).trailing_zeros() as usize
    }
    pub fn on_beat(&self) -> bool {
        self.mask & 0x1111 != 0
    }
    pub fn odd(&self) -> bool {
        self.pos() % 2 == 1
    }
    /// The bar of a template that applies here; templates of 32 characters
    /// alternate between two.
    fn bar_of<'a>(&self, take: &'a str) -> &'a [u8] {
        let bars = take.len() / SLOTS;
        &take.as_bytes()[self.bar as usize % bars * SLOTS..][..SLOTS]
    }
    /// Strongest character the template holds for this grid line.
    fn mark(&self, take: &str) -> Mark {
        let t = self.bar_of(take);
        (0..SLOTS)
            .filter(|i| self.mask >> i & 1 == 1)
            .map(|i| Mark::parse(t[i]))
            .max_by(|a, b| a.rank().total_cmp(&b.rank()))
            .unwrap_or(Mark::Rest)
    }
}

/// One template character: `X` accented anchor, `x` anchor, `1`-`9` weight in
/// tenths, `g` ghost note, `.` rest.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Mark {
    Rest,
    Ghost,
    Weight(f32),
    Anchor { accent: bool },
}

impl Mark {
    fn parse(c: u8) -> Self {
        match c {
            b'X' | b'x' => Mark::Anchor { accent: c == b'X' },
            b'g' => Mark::Ghost,
            b'1'..=b'9' => Mark::Weight((c - b'0') as f32 / 10.0),
            _ => Mark::Rest,
        }
    }
    fn rank(self) -> f32 {
        match self {
            Mark::Rest => 0.0,
            Mark::Ghost => 0.05,
            Mark::Weight(w) => w,
            Mark::Anchor { accent } => 2.0 + f32::from(u8::from(accent)),
        }
    }
}

pub(crate) struct Grid {
    pub slots: Vec<Slot>,
    /// Length of one template bar. Bars shorter than three beats are joined so
    /// that a backbeat or half-time snare still has somewhere to go.
    pub bar: u32,
    pub len: u32,
    pub step: u32,
}

impl Grid {
    pub fn new(len: u32, step: u32, sig: TimeSig) -> Self {
        let compound = sig.beat_ticks() == PPQ * 3 / 2;
        // Odd meters keep quarter-note beats and cut the last one short.
        let beat = if compound { PPQ * 3 / 2 } else { PPQ };
        let subs = if compound { [0, 480, 960, 960] } else { [0, STEP, 2 * STEP, 3 * STEP] };
        let bar = sig.bar_ticks() * (3 * beat).div_ceil(sig.bar_ticks());
        let mut slots: Vec<Slot> = vec![];
        for (b, start) in (0..len).step_by(bar as usize).enumerate() {
            for (n, at) in (0..bar).step_by(beat as usize).enumerate() {
                for (k, sub) in subs.into_iter().enumerate() {
                    let t = start + at + sub;
                    // Nearest grid line, later on a tie, so triplet grids turn
                    // off-beats into a shuffle instead of losing them.
                    let tick = (t + step / 2) / step * step;
                    if at + sub >= bar || tick >= len || tick.abs_diff(t) > PPQ / 6 {
                        continue;
                    }
                    let mask = 1u16 << (n % 4 * 4 + k);
                    let new = Slot { tick, bar: b as u32, index: t / STEP, mask };
                    match slots.last_mut() {
                        Some(s) if s.tick == tick => {
                            let mask = s.mask | mask;
                            if k == 0 {
                                *s = new;
                            }
                            s.mask = mask;
                        }
                        _ => slots.push(new),
                    }
                }
            }
        }
        Self { slots, bar, len, step }
    }
    pub fn bars(&self) -> u32 {
        self.len.div_ceil(self.bar)
    }
}

fn unit(parts: &[u64]) -> f32 {
    (hash64(parts) >> 40) as f32 / (1u64 << 24) as f32
}

/// Weight scaled so that 0.5 leaves it alone, 0 silences it and 1 makes it
/// certain unless it has no weight at all. Hits only ever get added as the amount rises.
pub(crate) fn scale(w: f32, amount: f32) -> f32 {
    if w <= 0.0 {
        0.0
    } else if amount <= 0.5 {
        w * 2.0 * amount
    } else {
        1.0 - (1.0 - w) * 2.0 * (1.0 - amount)
    }
}

/// Every random number is a hash of the seed, a purpose tag and a position, so
/// protecting or changing one place never disturbs another.
#[derive(Clone, Copy)]
pub(crate) struct Dice {
    pub seed: u64,
    pub density: f32,
    pub complexity: f32,
    pub variation: f32,
}

impl Dice {
    /// One number for the whole pattern.
    pub fn once(&self, tag: u64) -> f32 {
        unit(&[self.seed, tag])
    }
    pub fn pick<'a, T>(&self, tag: u64, items: &'a [T]) -> &'a T {
        &items[(self.once(tag) * items.len() as f32) as usize]
    }
    /// Which bar's decisions apply at `pos`: normally those of the first, but
    /// `variation` lets bars of a four-bar phrase depart from it.
    fn source(&self, tag: u64, pos: u64, bar: u32) -> u64 {
        let drift = self.variation * [0.0, 0.35, 0.15, 0.7][bar as usize % 4];
        if unit(&[self.seed, tag, pos, bar as u64, 1]) < drift { bar as u64 + 1 } else { 0 }
    }
    /// One number per position, repeating in every bar that has not departed.
    pub fn roll(&self, tag: u64, s: &Slot) -> f32 {
        let pos = s.pos() as u64;
        unit(&[self.seed, tag, pos, self.source(tag, pos, s.bar), 2])
    }
    /// Like `roll`, repeating every `cycle` positions and spread so that
    /// successive options of `take` differ: independent rolls would now and
    /// then leave a bar empty or fill it completely.
    fn spread(&self, tag: u64, s: &Slot, cycle: usize, take: &str) -> f32 {
        const GOLDEN: f32 = 0.618_034;
        let pos = s.pos() % cycle;
        let bar = self.source(tag, pos as u64, s.bar);
        let rank = s.bar_of(take)[..pos].iter().filter(|c| !b".xX".contains(c)).count();
        let own = unit(&[self.seed, tag, pos as u64, bar, 2]);
        (unit(&[self.seed, tag, bar, 3]) + rank as f32 * GOLDEN + own * 0.4).fract()
    }
    /// Positions of `take` that sound. Decisions repeat every `cycle`
    /// positions, and `adjust` may reweight optional hits.
    pub fn hits(
        &self,
        grid: &Grid,
        take: &str,
        tag: u64,
        cycle: usize,
        adjust: impl Fn(&Slot, f32) -> f32,
    ) -> Vec<(Slot, Mark)> {
        let sounds = |s: &Slot, m: Mark| {
            let p = match m {
                Mark::Rest => return false,
                Mark::Anchor { .. } => return true,
                Mark::Ghost => scale(0.5, self.complexity) * (self.density * 2.0).min(1.0),
                Mark::Weight(w) => {
                    let syncopation = if s.odd() { 0.6 + 0.8 * self.complexity } else { 1.0 };
                    scale(adjust(s, w * syncopation).clamp(0.0, 0.97), self.density)
                }
            };
            self.spread(tag, s, cycle, take) < p
        };
        grid.slots.iter().map(|s| (*s, s.mark(take))).filter(|(s, m)| sounds(s, *m)).collect()
    }
}

/// `pulses` hits spread as evenly as possible over `steps` (Bjorklund's
/// algorithm, starting on a hit). Positive rotation moves the pattern later.
pub fn euclid(pulses: u32, steps: u32, rotation: i32) -> Vec<bool> {
    let (n, k) = (steps as usize, pulses.min(steps) as usize);
    if k == 0 || k == n {
        return vec![k > 0; n];
    }
    let mut heads = vec![vec![true]; k];
    let mut tails = vec![vec![false]; n - k];
    loop {
        let pairs = heads.len().min(tails.len());
        let rest = if heads.len() > pairs { heads.split_off(pairs) } else { tails.split_off(pairs) };
        for (h, t) in heads.iter_mut().zip(tails) {
            h.extend(t);
        }
        tails = rest;
        if tails.len() <= 1 {
            break;
        }
    }
    let mut out: Vec<bool> = heads.into_iter().chain(tails).flatten().collect();
    out.rotate_right(rotation.rem_euclid(steps.min(i32::MAX as u32) as i32) as usize);
    out
}
