//! Genre knowledge as data. See `Mark` for the characters in rhythm templates:
//! sixteen positions make a bar, thirty-two alternate between two bars.
use pf_model::{DrumModel, Genre};

/// One drum part.
pub(crate) struct Lane {
    pub model: DrumModel,
    pub vel: u8,
    /// Chance that the part is used at all; 1.0 means always.
    pub presence: f32,
    pub takes: &'static [&'static str],
    /// (pulses, steps) alternatives, used instead of `takes` when present.
    pub euclid: &'static [(u32, u32)],
}

/// Rhythm, register and articulation of a melodic part.
#[derive(Clone, Copy)]
pub(crate) struct Phrase {
    pub takes: &'static [&'static str],
    pub range: (u8, u8),
    /// Share of the gap to the next note that sounds.
    pub gate: f32,
    /// Longest note, in sixteenths.
    pub hold: u32,
    pub glide: f32,
    pub accent: f32,
}

pub(crate) struct Bass {
    pub line: Phrase,
    /// Relative weight of root, third, fifth, seventh, octave and scale neighbour.
    pub tones: [f32; 6],
    /// Above zero, optional notes avoid kicks; below zero they gather on them.
    pub dodge: f32,
}

pub(crate) struct Comp {
    pub line: Phrase,
    /// Chord size, see `Chord::voices`.
    pub size: u8,
    pub open: bool,
    /// Ticks between successive voices.
    pub strum: i16,
}

pub(crate) struct Melody {
    pub line: Phrase,
    /// Chance that a weak note moves along the chord instead of by step.
    pub arp: f32,
}

pub(crate) struct Progressions {
    /// Bars per chord.
    pub bars: u32,
    /// Fits two chords into a one-bar loop.
    pub quick: bool,
    /// Zero-based scale degrees; loops shorter than the list use its start.
    pub degrees: &'static [&'static [u8]],
}

pub(crate) struct Profile {
    pub drums: &'static [Lane],
    /// Extra hits for the last bar of a pattern; one is picked by seed.
    pub fills: &'static [(DrumModel, &'static str)],
    pub fill: f32,
    /// Swing the genre leans towards, on the scale of `Swing::permille`.
    pub groove: u16,
    /// Largest random timing offset in ticks.
    pub loose: f32,
    /// How readily decorations are given a live playback chance.
    pub chance: f32,
    /// How readily hats are ratcheted.
    pub ratchet: f32,
    pub harmony: Progressions,
    pub bass: Bass,
    pub chords: Comp,
    pub melody: Melody,
}

const fn lane(model: DrumModel, vel: u8, presence: f32, takes: &'static [&'static str]) -> Lane {
    Lane { model, vel, presence, takes, euclid: &[] }
}
const fn even(model: DrumModel, vel: u8, presence: f32, euclid: &'static [(u32, u32)]) -> Lane {
    Lane { model, vel, presence, takes: &[], euclid }
}
const fn phrase(lo: u8, hi: u8, gate: f32, hold: u32, takes: &'static [&'static str]) -> Phrase {
    Phrase { takes, range: (lo, hi), gate, hold, glide: 0.0, accent: 0.1 }
}
impl Phrase {
    const fn play(self, glide: f32, accent: f32) -> Self {
        Self { glide, accent, ..self }
    }
}
const fn bass(line: Phrase, tones: [f32; 6], dodge: f32) -> Bass {
    Bass { line, tones, dodge }
}
const fn stab(line: Phrase, size: u8) -> Comp {
    Comp { line, size, open: false, strum: 0 }
}
const fn pad(line: Phrase, size: u8) -> Comp {
    Comp { line, size, open: true, strum: 0 }
}
const fn melody(line: Phrase, arp: f32) -> Melody {
    Melody { line, arp }
}
const fn chords(bars: u32, quick: bool, degrees: &'static [&'static [u8]]) -> Progressions {
    Progressions { bars, quick, degrees }
}

use DrumModel::*;

const FOUR: &[&str] = &["X...x...x...x...", "X...x...x...x..2", "X...x...x...x.2."];
const BACKBEAT: &[&str] = &["....X.......X...", "....X.......X..2", "....X..1....X..."];
const OFFBEAT: &[&str] = &["..9...9...9...9.", "..9...9...9..39."];

pub(crate) fn profile(g: Genre) -> &'static Profile {
    match g {
        Genre::DetroitTechno => &DETROIT,
        Genre::AcidTechno => &ACID,
        Genre::ChicagoHouse => &CHICAGO,
        Genre::DeepHouse => &DEEP,
        Genre::Trance => &TRANCE,
        Genre::ProgressiveHouse => &PROGRESSIVE,
        Genre::Electro => &ELECTRO,
        Genre::DrumAndBass => &DNB,
        Genre::Jungle => &JUNGLE,
        Genre::Dubstep => &DUBSTEP,
        Genre::UkGarage => &GARAGE,
        Genre::Breakbeat => &BREAKBEAT,
        Genre::Synthwave => &SYNTHWAVE,
        Genre::Industrial => &INDUSTRIAL,
        Genre::MinimalTechno => &MINIMAL,
        Genre::Idm => &IDM,
        Genre::Ambient => &AMBIENT,
        Genre::Downtempo => &DOWNTEMPO,
        Genre::TripHop => &TRIPHOP,
        Genre::Hardcore => &HARDCORE,
    }
}

static DETROIT: Profile = Profile {
    drums: &[
        lane(Kick, 114, 1.0, FOUR),
        lane(Clap, 98, 0.9, BACKBEAT),
        lane(ClosedHat, 78, 1.0, &["7484748474847484", "4.9.4.9.4.9.4.93", "8386838683868386"]),
        lane(OpenHat, 84, 0.95, OFFBEAT),
        even(Rim, 76, 0.6, &[(5, 16), (7, 16)]),
        lane(Cymbal, 70, 0.4, &["9.5.9.5.9.5.9.5."]),
        lane(Tom, 82, 0.3, &["...4..3....4..5.", "......5..4....3."]),
    ],
    fills: &[(Tom, "..........5.7.86"), (Snare, "............4.68")],
    fill: 0.5,
    groove: 530,
    loose: 4.0,
    chance: 0.1,
    ratchet: 0.05,
    harmony: chords(2, false, &[&[0, 0, 3, 0], &[0, 6, 0, 4], &[0, 4, 0, 6], &[0, 2, 0, 3]]),
    bass: bass(
        phrase(31, 52, 0.55, 4, &["x..6..x..7.5..4.", "..x..6..x.4..6.5", "x.5..x..5.x..4.6", "..6x..5.x..6..x."])
            .play(0.08, 0.2),
        [6.0, 1.0, 1.0, 2.0, 2.0, 0.5],
        0.3,
    ),
    chords: stab(
        phrase(50, 77, 0.45, 3, &["...x..5...x....3", "..x....6..5..x..", "x..6..x....5..3.", "...x...5.x....6."])
            .play(0.0, 0.25),
        4,
    ),
    melody: melody(
        phrase(60, 86, 0.6, 4, &["8..7..9..6..8..7", "..8..7.9..7..8..", "9.6.7..89..7.6.."]).play(0.05, 0.2),
        0.45,
    ),
};

static ACID: Profile = Profile {
    drums: &[
        lane(Kick, 118, 1.0, FOUR),
        lane(Clap, 96, 0.7, BACKBEAT),
        lane(ClosedHat, 76, 1.0, &["8686868686868686", "5.9.5.9.5.9.5.9.", "9486948694869486"]),
        lane(OpenHat, 88, 1.0, OFFBEAT),
        lane(Snare, 84, 0.3, &["......3..4....4.", ".......4..3....5"]),
        lane(Cowbell, 72, 0.25, &["...5..5...5..4..", "..4..5....4..5.."]),
    ],
    fills: &[(Snare, "........4.5.6789"), (Clap, "............5.77")],
    fill: 0.6,
    groove: 500,
    loose: 0.0,
    chance: 0.05,
    ratchet: 0.1,
    harmony: chords(4, false, &[&[0, 0], &[0, 5], &[0, 3], &[0, 6]]),
    bass: bass(
        phrase(33, 57, 0.55, 2, &["9796879697968796", "x7.97.96x.79.697", "x.978.79.98.7969", "97.9.79897.98.79"])
            .play(0.3, 0.35),
        [6.0, 1.5, 1.0, 2.0, 3.5, 1.5],
        0.0,
    ),
    chords: stab(
        phrase(50, 76, 0.35, 2, &["..x.....5...6...", "......x...5....4", "...x.....5.x...."]).play(0.0, 0.3),
        3,
    ),
    melody: melody(
        phrase(57, 84, 0.5, 2, &["7.67.6.77.6.76.5", "75.7.76.5.77.6.7", ".7.67.7.67.7.67."]).play(0.25, 0.35),
        0.5,
    ),
};

static CHICAGO: Profile = Profile {
    drums: &[
        lane(Kick, 112, 1.0, FOUR),
        lane(Clap, 106, 1.0, BACKBEAT),
        lane(ClosedHat, 76, 1.0, &["6.5.6.546.5.6.54", "9..79..79..79..7", "7494749474947494"]),
        lane(OpenHat, 90, 1.0, OFFBEAT),
        lane(Shaker, 64, 0.5, &["5757575757575757"]),
        lane(Cowbell, 74, 0.35, &["..5..5...5..5...", "5..5...5..4....."]),
        lane(Tom, 78, 0.3, &[".......4..5....4", "...4......4..4.."]),
    ],
    fills: &[(Clap, ".............6.8"), (Snare, "..........5.6.77")],
    fill: 0.5,
    groove: 565,
    loose: 5.0,
    chance: 0.0,
    ratchet: 0.03,
    harmony: chords(1, true, &[&[0, 3, 0, 4], &[0, 5, 3, 4], &[0, 3, 5, 6], &[3, 0, 4, 0]]),
    bass: bass(
        phrase(31, 52, 0.55, 3, &["x..6..x...7..5..", "x.5...x..x..5.6.", "..x..6..x..6..x.", "x..x..5.x...5.6."]),
        [5.0, 1.0, 2.5, 1.5, 3.0, 1.0],
        0.1,
    ),
    chords: stab(
        phrase(53, 79, 0.5, 4, &["x..x..5...x..5..", "..x...x..5x...x.", "x.....x..6..x...", "..x..x....x..x.."])
            .play(0.0, 0.2),
        3,
    ),
    melody: melody(phrase(60, 84, 0.65, 4, &["9..8..9...8.7...", "..9.8..9..8..7..", "9.7.8...9..7..8."]), 0.3),
};

static DEEP: Profile = Profile {
    drums: &[
        lane(Kick, 100, 1.0, FOUR),
        lane(Clap, 86, 0.75, BACKBEAT),
        lane(Rim, 74, 0.7, &["...5..4....5..4.", "....x..4....x..3", "..4...5..4....5."]),
        lane(ClosedHat, 66, 1.0, &["3.8.3.8.3.8.3.83", ".5.8.5.8.5.8.5.8", "4.854.854.854.85"]),
        lane(OpenHat, 74, 0.85, OFFBEAT),
        lane(Shaker, 58, 0.7, &["3646364636463646"]),
    ],
    fills: &[(Rim, "...........5.6.5"), (Tom, "............4..6")],
    fill: 0.3,
    groove: 570,
    loose: 7.0,
    chance: 0.1,
    ratchet: 0.02,
    harmony: chords(2, true, &[&[0, 3], &[0, 5, 3, 4], &[3, 0, 3, 4], &[0, 2, 5, 3]]),
    bass: bass(
        phrase(28, 48, 0.85, 6, &["x.....5x..5...4.", "..x..x....x..6..", "x..5....x.x...5.", "x......x..5..x.."]),
        [6.0, 0.8, 2.0, 2.0, 1.0, 0.6],
        0.4,
    ),
    chords: Comp {
        line: phrase(
            52,
            79,
            0.85,
            8,
            &["x.....x....4....", "..x....x........", "x......x..4.....", "...x......x....."],
        ),
        size: 5,
        open: false,
        strum: 5,
    },
    melody: melody(phrase(62, 84, 0.8, 6, &["7...6...8..6....", "..7....8....7...", "8.....7...6.7..."]), 0.25),
};

static TRANCE: Profile = Profile {
    drums: &[
        lane(Kick, 116, 1.0, FOUR),
        lane(Clap, 100, 1.0, BACKBEAT),
        lane(Snare, 80, 0.3, &["....8.......8..."]),
        lane(ClosedHat, 72, 1.0, &["9797979797979797", "8.988.988.988.98"]),
        lane(OpenHat, 94, 1.0, &["..x...x...x...x."]),
        lane(Cymbal, 72, 0.4, &["8...6...8...6...", "9..............."]),
    ],
    fills: &[(Snare, "....5.5.6.6.7888"), (Snare, "........8.8.8888")],
    fill: 0.7,
    groove: 500,
    loose: 0.0,
    chance: 0.0,
    ratchet: 0.02,
    harmony: chords(1, false, &[&[0, 5, 2, 6], &[0, 5, 3, 4], &[5, 6, 0, 0], &[0, 2, 6, 3]]),
    bass: bass(
        phrase(31, 52, 0.7, 1, &[".xxx.xxx.xxx.xxx", "..xx..xx..xx..xx", ".7xx.7xx.7xx.7xx"]).play(0.0, 0.15),
        [9.0, 0.1, 0.4, 0.2, 2.5, 0.0],
        1.0,
    ),
    chords: stab(
        phrase(55, 81, 0.7, 2, &["x.xx.xx.x.xx.xx.", "x..x..x.x..x..x.", "xxx.xxx.xxx.xx7."]).play(0.0, 0.2),
        3,
    ),
    melody: melody(
        phrase(64, 90, 0.6, 2, &["x7879787x7879787", "9.79.79.9.79.7.8", "x.78x.78x.78x787"]).play(0.0, 0.2),
        0.85,
    ),
};

static PROGRESSIVE: Profile = Profile {
    drums: &[
        lane(Kick, 108, 1.0, FOUR),
        lane(Clap, 94, 0.95, BACKBEAT),
        lane(ClosedHat, 70, 1.0, &["4.9.4.9.4.9.4.9.", "7485748574857485"]),
        lane(OpenHat, 80, 0.9, OFFBEAT),
        lane(Shaker, 62, 0.8, &["4636463646364636", "5.7.5.7.5.7.5.75"]),
        even(Rim, 66, 0.4, &[(3, 8), (5, 16)]),
        lane(Tom, 74, 0.3, &[".....3....4....4"]),
    ],
    fills: &[(Snare, "............4.6."), (Tom, "..........4..5.6")],
    fill: 0.4,
    groove: 520,
    loose: 3.0,
    chance: 0.05,
    ratchet: 0.0,
    harmony: chords(2, false, &[&[0, 5, 2, 6], &[5, 3, 0, 4], &[0, 2, 5, 3], &[0, 6, 5, 6]]),
    bass: bass(
        phrase(31, 52, 0.75, 4, &["..x...x...x...x.", "x..x..x.x..x..x.", "..x..5x...x..5x.", "x.....x.x..5..x."]),
        [7.0, 0.5, 1.5, 1.0, 1.5, 0.3],
        0.6,
    ),
    chords: pad(
        phrase(
            50,
            79,
            1.0,
            32,
            &[
                "x...............",
                "x.......5.......",
                "x.....4...4.....",
                "x.........5...3.",
                "x...............................",
            ],
        ),
        5,
    ),
    melody: melody(phrase(62, 86, 0.75, 4, &["9..8..8.9..8..7.", "8.8..8..8.8..8..", "9...8..7..8...7."]), 0.6),
};

static ELECTRO: Profile = Profile {
    drums: &[
        lane(Kick, 116, 1.0, &["X..5..x...x..3..", "X.....x..5x.....", "X..x......x..5..", "X.....x....x..4."]),
        lane(Snare, 108, 1.0, BACKBEAT),
        lane(Clap, 88, 0.5, BACKBEAT),
        lane(ClosedHat, 76, 1.0, &["9686968696869686", "9.879.879.879.87", "8788878887888788"]),
        lane(OpenHat, 78, 0.5, &["......6.......6.", "..5.......5....."]),
        lane(Cowbell, 82, 0.6, &["..5..5.5..5..5..", "5..5..5...5.5..."]),
        lane(Zap, 78, 0.5, &["...4.......5....", ".......5......4."]),
    ],
    fills: &[(Snare, "..........6.7.67"), (Tom, "........6.6.66.6")],
    fill: 0.4,
    groove: 500,
    loose: 0.0,
    chance: 0.05,
    ratchet: 0.15,
    harmony: chords(4, false, &[&[0, 5], &[0, 3], &[0, 6], &[0, 0]]),
    bass: bass(
        phrase(33, 55, 0.45, 2, &["x.x..x.6x..7x.5.", "x..x..xx..6.x..6", "x.6x..x...x7..x.", "xx..x..6.x..x.6."])
            .play(0.05, 0.25),
        [6.0, 1.5, 0.8, 2.0, 3.5, 1.0],
        -0.4,
    ),
    chords: stab(
        phrase(52, 77, 0.4, 3, &["......x......3..", "...x......x..3..", "x.........5..4..", "..x..x........4."])
            .play(0.0, 0.3),
        3,
    ),
    melody: melody(
        phrase(62, 86, 0.4, 2, &["8...7.8....7....", "..8..8....7...8.", "7.7....8.7......"]).play(0.0, 0.25),
        0.4,
    ),
};

static DNB: Profile = Profile {
    drums: &[
        lane(Kick, 114, 1.0, &["X.........x.....", "X.........x..3..", "X.4.......x.....", "X......3..x....."]),
        lane(Snare, 114, 1.0, &["....X.......X...", "....X..g....X..g", "....X..g.g..X...", "....X....g..X.g."]),
        lane(ClosedHat, 80, 1.0, &["9.9.9.9.9.9.9.9.", "9684968496849684", "9.989.989.989.98"]),
        lane(Cymbal, 72, 0.5, &["8...8...8...8...", "8.6.8.6.8.6.8.6."]),
        lane(OpenHat, 74, 0.4, &["..............7.", "......6........."]),
        lane(Shaker, 58, 0.4, &["5555555555555555"]),
    ],
    fills: &[(Snare, "........5.6.x.77"), (Kick, "............4.6.")],
    fill: 0.5,
    groove: 510,
    loose: 4.0,
    chance: 0.05,
    ratchet: 0.1,
    harmony: chords(2, false, &[&[0, 5, 3, 6], &[0, 0, 5, 4], &[0, 2, 3, 0], &[0, 6, 5, 0]]),
    bass: bass(
        phrase(26, 46, 0.95, 12, &["x.........5..4..", "x.....x...x.....", "x..x......x...5.", "x.......5.x....."])
            .play(0.2, 0.15),
        [6.0, 0.8, 1.8, 1.8, 0.8, 0.8],
        -0.3,
    ),
    chords: pad(
        phrase(
            52,
            81,
            0.95,
            32,
            &[
                "x...............",
                "x.........4..3..",
                "x......x....3...",
                "....x.....4.....",
                "x...............................",
            ],
        ),
        4,
    ),
    melody: melody(phrase(62, 86, 0.8, 6, &["8.....7...7.....", "..8...7.....8...", "8..7......7..6.."]), 0.3),
};

static JUNGLE: Profile = Profile {
    drums: &[
        lane(
            Kick,
            110,
            1.0,
            &[
                "X.....x...x..5..X..x......x.....",
                "X..x......x.....X.....x..x...4..",
                "X.......5.x..3..X.x.......x..5..",
            ],
        ),
        lane(
            Snare,
            108,
            1.0,
            &[
                "....X..g.g..X.......X..g.g....X.",
                "....X.g....gX..g....X..x..g.X..g",
                "....X....g..X.gg....X.g..x....X.",
            ],
        ),
        lane(ClosedHat, 78, 1.0, &["9.9.9.9.9.9.9.9.", "9.949.949.949.94", "8687868786878687"]),
        lane(OpenHat, 76, 0.5, &["......5.......5.", "..............7."]),
        lane(Rim, 78, 0.5, &["...4...4..5....4", ".4....4...4..4.."]),
        lane(Cymbal, 78, 0.4, &["9...............................", "6...6...6...6..."]),
    ],
    fills: &[(Snare, "........66.76.88"), (Kick, "............66..")],
    fill: 0.7,
    groove: 535,
    loose: 8.0,
    chance: 0.1,
    ratchet: 0.2,
    harmony: chords(2, false, &[&[0, 3, 0, 6], &[0, 5, 0, 4], &[0, 0, 3, 5], &[0, 6, 3, 0]]),
    bass: bass(
        phrase(24, 43, 0.9, 8, &["x..x...5..x..5..", "x.....x....x....", "x...5..x..x.....", "x..5......x..x.."])
            .play(0.1, 0.1),
        [6.0, 0.8, 2.5, 1.2, 1.5, 0.4],
        -0.2,
    ),
    chords: stab(
        phrase(53, 79, 0.6, 6, &["x..x............", "......x..x......", "x.........x..4..", "..x....x........"]),
        4,
    ),
    melody: melody(phrase(60, 84, 0.7, 4, &["7..7...6..7.....", "..7..7....7..6..", "8......7..6..7.."]), 0.35),
};

static DUBSTEP: Profile = Profile {
    drums: &[
        lane(Kick, 116, 1.0, &["X.....4...3..5..", "X..5.......4....", "X.........5..4..", "X.4...5......5.."]),
        lane(Snare, 116, 1.0, &["........X.......", "........X......g", "........X..g....", "..g.....X....g.."]),
        lane(Clap, 92, 0.6, &["........x......."]),
        lane(ClosedHat, 70, 1.0, &["9..7..9..7..9.6.", "6.4.9.4.6.4.9.45", "9..8..9..8..9.8."]),
        lane(OpenHat, 72, 0.4, &["......5.......5.", "...........6...."]),
        lane(Rim, 76, 0.5, &["...4..4......4.5", ".....4.....4..4."]),
        lane(Zap, 74, 0.3, &["..............5.", ".....4.........."]),
    ],
    fills: &[(Snare, "............4.66"), (Tom, "..........5..5.6")],
    fill: 0.4,
    groove: 535,
    loose: 4.0,
    chance: 0.1,
    ratchet: 0.35,
    harmony: chords(2, false, &[&[0, 0, 5, 4], &[0, 1, 0, 6], &[0, 5, 0, 3], &[0, 3, 5, 0]]),
    bass: bass(
        phrase(24, 43, 0.95, 8, &["x.....5.x..5....", "x..x....x...5...", "x.......5.x..5..", "x...5.x.....x..5"])
            .play(0.3, 0.25),
        [7.0, 0.8, 1.0, 1.2, 1.5, 1.5],
        -0.3,
    ),
    chords: pad(
        phrase(
            50,
            79,
            0.9,
            16,
            &[
                "x...............",
                "........x....3..",
                "x.....x....4....",
                "x..x............",
                "x...............................",
            ],
        ),
        4,
    ),
    melody: melody(
        phrase(60, 84, 0.7, 6, &["7.....7.....6...", "...7.....7..6...", "8..6......7....."]).play(0.1, 0.1),
        0.3,
    ),
};

static GARAGE: Profile = Profile {
    drums: &[
        lane(Kick, 112, 1.0, &["X.........x.....", "X.........x..4..", "X..4......x.....", "X......3..x....4"]),
        lane(Snare, 104, 1.0, &["....X.......X...", "....X..g....X..g", "....X.....g.X..."]),
        lane(Clap, 90, 0.5, BACKBEAT),
        lane(ClosedHat, 76, 1.0, &["7.9.7.975.9.7.96", "..98..98..98..98", "6.8.68.86.8.68.8"]),
        lane(OpenHat, 80, 0.8, &["..7...7...7...7.", "..6.......6..5.."]),
        lane(Rim, 80, 0.8, &["...5..5..4.....5", ".......5.5....4.", ".5....5....5..5."]),
        lane(Shaker, 60, 0.6, &["4646464646464646"]),
    ],
    fills: &[(Snare, "..........4..5.6"), (Rim, "........5.55..55")],
    fill: 0.35,
    groove: 595,
    loose: 5.0,
    chance: 0.05,
    ratchet: 0.1,
    harmony: chords(1, true, &[&[0, 3, 5, 4], &[5, 3, 0, 4], &[0, 5, 3, 6], &[3, 4, 0, 0]]),
    bass: bass(
        phrase(28, 50, 0.55, 3, &["..x..x.6..x..57.", "x..x..5....x..6.", "..xx...6.x...x..", "x.5....x.6x..x.."])
            .play(0.12, 0.15),
        [5.0, 1.0, 2.0, 1.5, 3.0, 0.8],
        0.4,
    ),
    chords: stab(
        phrase(53, 79, 0.4, 3, &["..x..x....x....5", "x..x...x..x..5..", "...x..x..5...x..", "..x...x....x..x."])
            .play(0.0, 0.2),
        5,
    ),
    melody: melody(phrase(62, 86, 0.55, 3, &["8..8...7..8..7..", "..8..8.7...8..7.", "7.8...8..7.8...."]), 0.35),
};

static BREAKBEAT: Profile = Profile {
    drums: &[
        lane(
            Kick,
            114,
            1.0,
            &["X.x....x..x.....", "X..x...x...x....X.x....x..x..4..", "X......x.xx.....", "X.x...5....x..4."],
        ),
        lane(Snare, 110, 1.0, &["....X..g....X...", "....X.......X.g.", "....X..g.g..X..g"]),
        lane(ClosedHat, 78, 1.0, &["9.9.9.9.9.9.9.9.", "9.959.959.959.95"]),
        lane(OpenHat, 84, 0.7, &["..........7.....", "......6.......7.", "..7............."]),
        lane(Clap, 86, 0.3, BACKBEAT),
        lane(Cowbell, 70, 0.25, &["5...5.5...5.5..."]),
        lane(Tom, 80, 0.3, &["..............45", ".........4.4...."]),
    ],
    fills: &[(Snare, "..........66.7.8"), (Tom, "........55..66.6")],
    fill: 0.6,
    groove: 540,
    loose: 6.0,
    chance: 0.05,
    ratchet: 0.08,
    harmony: chords(2, true, &[&[0, 6, 0, 3], &[0, 3, 0, 4], &[0, 0, 5, 6], &[0, 2, 3, 0]]),
    bass: bass(
        phrase(31, 52, 0.65, 4, &["x.5..x.5..x..5..", "x..x...x..6x....", "x.x....x.x...6..", "x....x.x...5.x.."])
            .play(0.12, 0.25),
        [5.0, 1.5, 1.5, 2.5, 2.0, 1.2],
        -0.5,
    ),
    chords: stab(
        phrase(52, 78, 0.45, 3, &["x.....x......4..", "...x......x..x..", "x......x..5.....", "..x..x....4....."])
            .play(0.0, 0.3),
        3,
    ),
    melody: melody(
        phrase(60, 84, 0.55, 3, &["8.8..7..8..7....", "..8..8.8....7.7.", "9..7.8....7..7.."]).play(0.05, 0.2),
        0.25,
    ),
};

static SYNTHWAVE: Profile = Profile {
    drums: &[
        lane(Kick, 112, 1.0, &["X.......x.......", "X.......x.3.....", "X.....5.x.......", "X...x...x...x..."]),
        lane(Snare, 118, 1.0, &["....X.......X..."]),
        lane(Clap, 82, 0.3, BACKBEAT),
        lane(ClosedHat, 72, 1.0, &["9.9.9.9.9.9.9.9.", "9594959495949594"]),
        lane(OpenHat, 72, 0.4, &["..............7.", "......5.......5."]),
        lane(Tom, 90, 0.4, &["..............56", ".......4......5."]),
        lane(Cymbal, 74, 0.4, &["9..............................."]),
    ],
    fills: &[(Tom, "........7.7.7788"), (Snare, "............x.xx"), (Tom, "..........77.777")],
    fill: 0.8,
    groove: 500,
    loose: 2.0,
    chance: 0.0,
    ratchet: 0.0,
    harmony: chords(1, false, &[&[0, 5, 6, 6], &[5, 6, 0, 2], &[0, 2, 5, 6], &[0, 3, 5, 4], &[5, 4, 0, 0]]),
    bass: bass(
        phrase(31, 52, 0.75, 2, &["x.x.x.x.x.x.x.x.", "x.xxx.xxx.xxx.xx", "xxxxxxxxxxxxxxxx", "x.x7x.x7x.x7x.x7"])
            .play(0.0, 0.15),
        [8.0, 0.2, 0.8, 0.4, 3.0, 0.2],
        0.0,
    ),
    chords: pad(
        phrase(50, 79, 0.95, 16, &["x...............", "x.....x...4.....", "x.......x.....4.", "x..x..x...3....."]),
        3,
    ),
    melody: melody(
        phrase(64, 88, 0.9, 8, &["x.....8.9...8...", "9..9..8...8.8...", "x...8.8.x......7"]).play(0.12, 0.1),
        0.35,
    ),
};

static INDUSTRIAL: Profile = Profile {
    drums: &[
        lane(Kick, 120, 1.0, FOUR),
        lane(Snare, 112, 1.0, BACKBEAT),
        lane(ClosedHat, 74, 0.9, &["..9...9...9...9.", "7.9.7.9.7.9.7.9."]),
        lane(Zap, 86, 0.7, &["...6..6....6..5.", "......7..5....7."]),
        lane(Tom, 90, 0.6, &["..5..5.5..5..5.5", "...6..6...6...66"]),
        lane(Cowbell, 82, 0.5, &["......6.......6.", "...5.......5...."]),
        lane(Rim, 80, 0.4, &["..6..6....6..6.."]),
    ],
    fills: &[(Snare, "............x.xx"), (Tom, "........6.667.77")],
    fill: 0.5,
    groove: 500,
    loose: 0.0,
    chance: 0.0,
    ratchet: 0.1,
    harmony: chords(4, false, &[&[0, 1], &[0, 0], &[0, 5], &[0, 3]]),
    bass: bass(
        phrase(31, 50, 0.45, 1, &["x.xxx.xxx.xxx.xx", ".xxx.xxx.xxx.xxx", "xx.xx.xxxx.xx.x.", "x.xx.xx.x.xx.xx."])
            .play(0.0, 0.3),
        [9.0, 1.2, 0.8, 0.8, 1.5, 1.5],
        0.0,
    ),
    chords: stab(
        phrase(45, 71, 0.35, 2, &["x.........x..4..", "......x..4....x.", "x..x..x.....3...", "....x..x....x..4"])
            .play(0.0, 0.5),
        2,
    ),
    melody: melody(
        phrase(55, 79, 0.45, 2, &["8.8...8.8.8...7.", "8..8..8.8..8....", "..88...8..88...7"]).play(0.0, 0.3),
        0.1,
    ),
};

static MINIMAL: Profile = Profile {
    drums: &[
        lane(Kick, 106, 1.0, &["X...x...x...x..."]),
        lane(Clap, 82, 0.5, &["............x...", "....x.......x..."]),
        lane(ClosedHat, 66, 0.9, &["..9...9...9...9.", "...7..8....7..8.", "..8..3..8..3..8."]),
        even(Rim, 70, 0.8, &[(3, 8), (5, 16), (3, 16), (5, 12)]),
        lane(Shaker, 54, 0.5, &[".3.5.3.5.3.5.3.5"]),
        lane(Tom, 72, 0.4, &[".......4........", "..........4..3.."]),
        lane(Zap, 62, 0.4, &[".............4..", ".....4.........."]),
    ],
    fills: &[(Rim, "...........4..4.")],
    fill: 0.2,
    groove: 545,
    loose: 3.0,
    chance: 0.45,
    ratchet: 0.08,
    harmony: chords(4, false, &[&[0, 0], &[0, 3], &[0, 6]]),
    bass: bass(
        phrase(31, 50, 0.4, 2, &["..6x..4...x..5..", "...x..x......5..", "..x.......x..4..", "......x..5....x."]),
        [8.0, 0.8, 0.8, 1.2, 1.5, 0.5],
        0.8,
    ),
    chords: stab(
        phrase(53, 77, 0.3, 2, &["......x.....3...", "...x.......4....", "..3.......x...3.", ".......x..4....."]),
        3,
    ),
    melody: melody(phrase(64, 86, 0.35, 2, &["...7.......6....", "......7..6......", "..6.......7....."]), 0.3),
};

static IDM: Profile = Profile {
    drums: &[
        lane(
            Kick,
            108,
            1.0,
            &["X..5.47..6.4..5.", "X....7..5..6.4..7..5....6.7...4.", "X.4..6.5...7...6", "X......6.5..74.."],
        ),
        lane(
            Snare,
            100,
            1.0,
            &["....8..4.6..7..5", "...6....8....6.5", "......8..4..6...", "....7...4..8...4.....8.4..7..5.6"],
        ),
        lane(ClosedHat, 72, 1.0, &["8594738567483846", "9.66.85.7.96.58.", "7875.6876.87.567"]),
        lane(Rim, 72, 0.6, &["g.g..g.gg..g.g.g"]),
        even(Zap, 72, 0.6, &[(5, 13), (3, 7), (4, 11)]),
        even(Shaker, 60, 0.5, &[(7, 15), (5, 9)]),
        lane(OpenHat, 70, 0.4, &[".....4.....5...."]),
    ],
    fills: &[(Snare, "........45565677"), (Zap, "..........5656.6")],
    fill: 0.6,
    groove: 515,
    loose: 9.0,
    chance: 0.6,
    ratchet: 0.5,
    harmony: chords(1, true, &[&[0, 2, 5, 1], &[0, 4, 2, 3], &[5, 0, 6, 2], &[0, 3, 2, 6]]),
    bass: bass(
        phrase(28, 52, 0.7, 6, &["x..5.4..6..3.5.4", "x....5.4..6....5", "x.4..6......5.5.", "6..5...6.4..5..3"])
            .play(0.2, 0.2),
        [3.5, 1.5, 1.8, 1.8, 1.8, 1.5],
        0.0,
    ),
    chords: pad(phrase(50, 81, 0.75, 8, &["x....5....4..5..", "5..6.....5..5...", "x......5...6...."]), 5),
    melody: melody(
        phrase(60, 90, 0.6, 5, &["8.67..8.57..8.6.", "7..86..7.8..67..", "86..7.86...7.68."]).play(0.1, 0.2),
        0.35,
    ),
};

static AMBIENT: Profile = Profile {
    drums: &[
        lane(Cymbal, 48, 0.3, &["4...............................", "........3......................."]),
        lane(Shaker, 40, 0.25, &["2.3.2.3.2.3.2.3."]),
        lane(Rim, 44, 0.25, &["......2......2..", "...2......2....."]),
        lane(Tom, 50, 0.25, &["3.........2.....", "......3........."]),
    ],
    fills: &[],
    fill: 0.0,
    groove: 500,
    loose: 14.0,
    chance: 0.6,
    ratchet: 0.0,
    harmony: chords(2, true, &[&[0, 3, 5, 3], &[0, 5], &[5, 2, 0, 4], &[0, 4, 3, 0]]),
    bass: bass(
        phrase(
            26,
            45,
            1.0,
            64,
            &["x...............................", "x.......5...3...", "x.....4.....4...", "x...4.....5...3."],
        ),
        [8.0, 0.4, 2.5, 0.5, 0.8, 0.0],
        0.0,
    ),
    chords: Comp {
        line: phrase(
            48,
            81,
            1.0,
            64,
            &[
                "x...............................",
                "x...............",
                "x.......3...2...",
                "x...........3...",
                "x.....2...3.....",
            ],
        ),
        size: 5,
        open: true,
        strum: 18,
    },
    melody: melody(
        phrase(64, 91, 1.0, 16, &["6.......5.......", "....6.......5...", "5.....6.....4...", "..5.....5......."]),
        0.5,
    ),
};

static DOWNTEMPO: Profile = Profile {
    drums: &[
        lane(Kick, 104, 1.0, &["X......4..x..3..", "X.....x...x.....", "X.4.....x..4....", "X......x..5....."]),
        lane(Snare, 98, 1.0, &["....x.......x...", "....x..g....x...", "....x.......x.g."]),
        lane(Rim, 76, 0.4, &["...4......4.....", ".......4......4."]),
        lane(ClosedHat, 66, 1.0, &["9.7.9.7.9.7.9.7.", "8.658.658.658.65"]),
        lane(OpenHat, 66, 0.5, &["......6.........", "..............6."]),
        lane(Shaker, 56, 0.6, &["5353535353535353"]),
    ],
    fills: &[(Snare, "...........4..5."), (Tom, "............5..5")],
    fill: 0.35,
    groove: 570,
    loose: 11.0,
    chance: 0.1,
    ratchet: 0.03,
    harmony: chords(1, true, &[&[0, 3, 5, 4], &[0, 5, 1, 4], &[3, 4, 0, 5], &[0, 2, 3, 3]]),
    bass: bass(
        phrase(28, 48, 0.8, 6, &["x.....6.x..5..4.", "x......x..5..5..", "x..5..x...x...4.", "x...5...x.....6."])
            .play(0.08, 0.1),
        [5.0, 1.2, 2.5, 1.2, 1.0, 1.2],
        -0.3,
    ),
    chords: Comp {
        line: phrase(
            50,
            78,
            0.9,
            12,
            &["x...............", "x......x........", "x.........5.....", "..x.......x.....", "x.......x...4..."],
        ),
        size: 5,
        open: false,
        strum: 12,
    },
    melody: melody(
        phrase(60, 84, 0.8, 6, &["8...7..7....7...", "..8..7....8..6..", "9.....7.7...6..."]).play(0.05, 0.1),
        0.2,
    ),
};

static TRIPHOP: Profile = Profile {
    drums: &[
        lane(
            Kick,
            110,
            1.0,
            &["X.4....5..x.....", "X......x.x......X..x......x.....", "X.x.......x..4..", "X......x..xx...."],
        ),
        lane(Snare, 108, 1.0, &["....X..g....X...", "....X....g..X..g", "....X..g.g..X..."]),
        lane(ClosedHat, 68, 1.0, &["9.8.9.8.9.8.9.8.", "9.8.9.849.8.9.84", "9...8.6.9...8.6."]),
        lane(OpenHat, 72, 0.5, &["......6.........", "..............6."]),
        lane(Cymbal, 62, 0.2, &["6...6...6...6..."]),
        lane(Rim, 70, 0.25, &["..........4....4"]),
    ],
    fills: &[(Snare, "..........5..5.5"), (Kick, "............4.5.")],
    fill: 0.35,
    groove: 590,
    loose: 12.0,
    chance: 0.05,
    ratchet: 0.05,
    harmony: chords(1, true, &[&[0, 0, 5, 4], &[0, 5, 0, 3], &[0, 3, 1, 4], &[0, 6, 5, 4]]),
    bass: bass(
        phrase(26, 45, 0.9, 8, &["x.....5..5x...4.", "x..5......x.....", "x......x.x......", "x.5.......x..5.."])
            .play(0.15, 0.1),
        [6.0, 1.5, 1.8, 1.8, 0.5, 1.5],
        -0.5,
    ),
    chords: Comp {
        line: phrase(
            48,
            75,
            0.85,
            12,
            &["x...............", "x.........x.....", "....x.......5...", "x.....5........."],
        ),
        size: 4,
        open: false,
        strum: 14,
    },
    melody: melody(
        phrase(57, 81, 0.75, 6, &["7....7....7.....", "...7..7......6..", "8.....6..7......"]).play(0.12, 0.05),
        0.1,
    ),
};

static HARDCORE: Profile = Profile {
    drums: &[
        lane(Kick, 124, 1.0, &["X...X...X...X...", "X...X...X...X.4.", "X...X...X..3X..4"]),
        lane(Clap, 104, 0.8, BACKBEAT),
        lane(Snare, 96, 0.5, &["..4...4...4...4.", "....7.......7.66"]),
        lane(ClosedHat, 80, 0.8, &["9897989798979897", "..9...9...9...9."]),
        lane(OpenHat, 96, 1.0, &["..x...x...x...x."]),
        lane(Cymbal, 86, 0.6, &["8...8...8...8...", "9..............."]),
        lane(Zap, 84, 0.3, &["..............6.", "......5......5.."]),
    ],
    fills: &[(Kick, "........7.7.7777"), (Snare, "........x.x.xxxx")],
    fill: 0.8,
    groove: 500,
    loose: 0.0,
    chance: 0.0,
    ratchet: 0.15,
    harmony: chords(2, false, &[&[0, 5, 6, 0], &[0, 0, 5, 6], &[0, 3, 5, 4], &[0, 6, 0, 5]]),
    bass: bass(
        phrase(31, 50, 0.6, 2, &["..x...x...x...x.", "..xx..xx..xx..xx", "..x...x...x..6x6"]).play(0.0, 0.35),
        [8.0, 0.5, 1.0, 0.8, 2.0, 0.4],
        1.0,
    ),
    chords: stab(
        phrase(53, 79, 0.55, 3, &["x..x..x.x..x..x.", "x...x..x..x.....", "..x...x...x...x."]).play(0.0, 0.5),
        3,
    ),
    melody: melody(
        phrase(62, 88, 0.6, 3, &["x.7.x.7.x.77x.7.", "x..7..7.x..7..7.", "7.77.77.7.77.77."]).play(0.0, 0.35),
        0.5,
    ),
};
