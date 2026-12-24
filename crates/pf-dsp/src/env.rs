#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
enum Stage {
    #[default]
    Idle,
    Attack,
    Decay,
    Release,
}

/// Linear attack, exponential decay and release.
///
/// Attack reaches full level in exactly the set time. Decay and release cover
/// 99.9 % (-60 dB) of their distance in the set time, then settle.
#[derive(Clone, Copy, Debug, Default)]
pub struct Adsr {
    stage: Stage,
    level: f32,
    a: f32,
    d: f32,
    s: f32,
    r: f32,
    /// Times and rate the coefficients were made for.
    made: [f32; 4],
}

fn coef(seconds: f32, rate: f32) -> f32 {
    (-6.907_755 / (seconds.max(1e-4) * rate)).exp()
}

impl Adsr {
    pub fn set(&mut self, a: f32, d: f32, s: f32, r: f32, rate: f32) {
        self.s = s;
        // Called at control rate, mostly with nothing changed.
        let made = [a, d, r, rate];
        if self.made != made {
            self.made = made;
            self.a = 1.0 / (a * rate).max(1.0);
            self.d = coef(d, rate);
            self.r = coef(r, rate);
        }
    }
    /// Start from the current level, so retriggering does not click.
    pub fn trigger(&mut self) {
        self.stage = Stage::Attack;
    }
    pub fn release(&mut self) {
        if self.stage != Stage::Idle {
            self.stage = Stage::Release;
        }
    }
    /// Undo a release that has not sounded yet, for tied notes.
    pub fn resume(&mut self) {
        if self.stage == Stage::Release {
            self.stage = Stage::Decay;
        }
    }
    pub fn reset(&mut self) {
        self.stage = Stage::Idle;
        self.level = 0.0;
    }
    pub fn active(&self) -> bool {
        self.stage != Stage::Idle
    }
    pub fn releasing(&self) -> bool {
        self.stage == Stage::Release
    }
    pub fn level(&self) -> f32 {
        self.level
    }
    #[inline]
    pub fn next(&mut self) -> f32 {
        match self.stage {
            Stage::Idle => return 0.0,
            Stage::Attack => {
                self.level += self.a;
                if self.level >= 1.0 {
                    self.level = 1.0;
                    self.stage = Stage::Decay;
                }
            }
            Stage::Decay => {
                self.level = self.s + (self.level - self.s) * self.d;
                if self.s < 1e-4 && self.level < 1e-4 {
                    self.reset();
                }
            }
            Stage::Release => {
                self.level *= self.r;
                if self.level < 1e-4 {
                    self.reset();
                }
            }
        }
        self.level
    }
}

/// One-shot exponential decay used by drum voices; -60 dB at the set time.
#[derive(Clone, Copy, Debug, Default)]
pub struct Decay {
    pub level: f32,
    k: f32,
}

impl Decay {
    pub fn start(seconds: f32, rate: f32) -> Self {
        Self { level: 1.0, k: coef(seconds, rate) }
    }
    #[inline]
    pub fn next(&mut self) -> f32 {
        let v = self.level;
        self.level *= self.k;
        v
    }
}
