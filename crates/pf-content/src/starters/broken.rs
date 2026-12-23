use super::prelude::*;

/// Machine funk: the kick avoids beats two and four, the bass talks around it.
pub fn electro(g: Genre) -> Score {
    let mut s = new(g, "Circuit Parade", "E", Scale::Phrygian, 500);
    s.chords("e=E3,G3,B3,D4 f=F3,A3,C4,E4 d=D3,F3,A3,C4 g=D3,G3,B3,D4");
    s.master(1.5);
    s.ret(0, &[("size", 0.4), ("decay", 1.2)]);
    s.ret(1, &[("div", 4.0), ("feedback", 0.45)]);
    s.drums("Drums", "Robot Shop")
        .mix(-2.0, 0.0, 0.06, 0.0)
        .eq(0.0, 0.0, 3.0)
        .pat("A", &["K x... ..x. .... .... | x... ..x. ...x ....", "H x.x. x.x. x.x. x.x."])
        .pat(
            "B",
            &[
                "K x..x ..x. ..x. .... | x..x ..x. x... ..x.",
                "S .... x... .... x... | .... x... .... x..g",
                "H x.xx x.xx x.xx x.x2",
                "B ..x. .x.. ..x. x... | .... .x.. ..x. ....",
            ],
        )
        .pat(
            "C",
            &[
                "K x... ..xx ..x. ...x | ..x. ..x. x.x. ....",
                "S .... x... .... x... | .... x... .x.. x.2.",
                "C .... x... .... x...",
                "H xx2x xx2x xx2x xxxx",
                "O .... ..x. .... ..x.",
                "L .... .... .... .... | .... .... ..x. ....",
                "T .... .... .... .... | .... .... ...x ....",
                "Z ...x .... .... .... | .... .... .... ...x",
            ],
        )
        .pat("D", &["R x..x ..x. .x.. x...", "H ..x. ..x. ..x. ..x.", "S .... .... .... .... | .... .... .... x.xx"]);
    s.bass("Bass", "Robot Funk")
        .mix(-3.3, 0.0, 0.0, 0.05)
        .pat("A", &["E1! . E2' E1 . . G1 . . E1' F1 . E1 . D2' . | E1! . E2' E1 . . G1 . . A1' G1 . F1 . E1' ."])
        .pat(
            "B",
            &["E1!*2 . E2' . E1 G1~ . E1' . B1' . A1 G1~ . F1' . | F1!*2 . F2' . F1 A1~ . F1' . C2' . D2 C2~ . B1' . "],
        )
        .lock(inst(synth::CUTOFF), 350.0, 1300.0, "2.7. 4... .5.3 ..8. | 2.7. 4... .5.3 ..9.");
    s.poly("Strings", "Paper Strings")
        .mix(-8.7, 0.15, 0.25, 0.0)
        .pat("A", &["e:32 | f:16 d:16"])
        .pat("B", &["e:16 | f:16"]);
    s.poly("Transmitter", "Robot Lead")
        .mix(2.3, -0.25, 0.12, 0.4)
        .pat("A", &["E4' . . . . . F4' . E4' . . . B3' . . . | . . . . . . G4' . F4' . . . . . . ."])
        .pat("B", &["B4' . E4' . C5' . . B4' . . G4' . F4' . E4' . | C5' . F4' . B4' . . A4' . . F4' . D4' . E4' ."]);
    s.poly("Scanner", "Stutter Haze")
        .mix(-9.2, 0.0, 0.2, 0.1)
        .pat("A", &["g:32 | f:16 d:16"])
        .auto(inst(synth::CUTOFF), &[(0, 400.0), (48, 3500.0), (63, 1000.0)]);
    s.scene("Boot", "AA---");
    s.scene("March", "BA-A-");
    s.scene("Short circuit", "CB-B-");
    s.scene("Standby", "D-AAA");
    s.scene("Parade", "BBBA-");
    s.song(&[
        (Intro, "Boot", 4),
        (Main, "March", 12),
        (Build, "Short circuit", 8),
        (Breakdown, "Standby", 8),
        (Drop, "Parade", 12),
        (Outro, "Boot", 4),
    ]);
    s
}

/// Gm9, Ebmaj7, Cm9, Dm7. The middle section halves the drums and swaps the
/// reese for short, throaty phrases.
pub fn drum_and_bass(g: Genre) -> Score {
    let mut s = new(g, "Glass Horizon", "G", Scale::Minor, 500);
    s.chords("g=Bb3,D4,F4,A4 e=Bb3,D4,Eb4,G4 c=G3,Bb3,D4,Eb4 d=A3,C4,D4,F4");
    s.master(0.7);
    s.ret(0, &[("size", 0.75), ("decay", 2.8)]);
    s.ret(1, &[("feedback", 0.45), ("tone", 4000.0)]);
    s.drums("Drums", "Tight Break")
        .mix(-2.0, 0.0, 0.05, 0.0)
        .pat("A", &["H x.g. x.g. x.g. x.gg", "R .... ..o. .... ...o | .... ..o. .o.. ...."])
        .pat(
            "B",
            &[
                "K x... .... ..x. .... | x... ...x ..x. ....",
                "S .... X..g .g.. X... | .... X..g .g.. X.gg",
                "H x.x. x.x. x.x. x.xg",
                "A gogo gogo gogo gogo",
            ],
        )
        .pat(
            "C",
            &[
                "K x... .... .... ...x | ..x. .... .... .... | x... .... .... ...x | ..x. ...x ..x. ....",
                "S .... .... X... .... | .... .... X..g .g.. | .... .... X... .... | .... .... X... xx2x",
                "H xgxg xgxg xgxg xgx2",
                "O .... ..x. .... .... | .... .... .... ..x.",
            ],
        )
        .pat(
            "D",
            &[
                "K x.x. ...x ..x. .... | x... ..x. ..x. ....",
                "S .... X..g .g.. X..g | .g.. X..g .gg. X.xx",
                "O x... x... x... x...",
                "H ..xg ..xg ..xg ..xg",
                "Y x... .... .... .... | .... .... .... ....",
            ],
        );
    s.bass("Reese", "Wide Reese")
        .mix(1.3, 0.0, 0.0, 0.0)
        .pat("A", &["G1:7 . G1:3 . Bb1:4~ | Eb2:7 . Eb2:3 . D2:4~ | C2:7 . C2:3 . Eb2:4~ | D2:6 . . A1:3 . F1:4~"])
        .auto(inst(synth::CUTOFF), &[(0, 500.0), (24, 1800.0), (32, 700.0), (60, 2600.0), (63, 600.0)])
        .pat("B", &["G1:32 | Eb1:16 F1:16"])
        .auto(inst(synth::CUTOFF), &[(0, 180.0), (63, 900.0)]);
    s.bass("Throat", "Throat Sweep")
        .mix(1.7, 0.0, 0.0, 0.1)
        .pat("A", &["G1:4 . . G1' Bb1' . . F1:3 G1:3~ | G1:4 . . D2' C2' . . Bb1:3 F1:3~"])
        .lock(inst(synth::LFO_DIV), 2.0, 11.0, "6... ..00 ..3. .1.. | 6... ..00 ..4. .0..");
    s.poly("Pad", "Slow Horizon")
        .mix(-6.5, 0.0, 0.35, 0.0)
        .pat("A", &["g:16 | e:16 | c:16 | d:16"])
        .pat("B", &["g:32 | e:16 d:16"]);
    s.poly("Arp", "Crystal Arp").mix(-4.1, 0.3, 0.2, 0.35).pat(
        "A",
        &["Bb4' . . D5' . . F5' . . A4' . . D5' . F5' . | Bb4' . . D5' . . G5' . . Eb5' . . D5' . Bb4' . \
               | G4' . . D5' . . Eb5' . . Bb4' . . D5' . G4' . | A4' . . C5' . . F5' . . D5' . . C5' . A4' ."],
    );
    s.poly("Voice", "Lonely Whistle")
        .mix(-0.4, -0.1, 0.4, 0.35)
        .pat("A", &["D5:12 F5:4~ | G5:10 F5:3~ D5:3~ | C5:12 D5:4~ | A4:10 . . C5:4"]);
    s.scene("Mist", "AB-B--");
    s.scene("Run", "BA--A-");
    s.scene("Undertow", "C-A---");
    s.scene("Clearing", "A--AAA");
    s.scene("Full run", "DA-A-A");
    s.song(&[
        (Intro, "Mist", 8),
        (Drop, "Run", 16),
        (Main, "Undertow", 8),
        (Breakdown, "Clearing", 8),
        (Drop, "Full run", 16),
        (Outro, "Mist", 8),
    ]);
    s
}

/// The drums are one synthesized two-bar break, re-ordered slice by slice.
pub fn jungle(g: Genre) -> Score {
    let mut s = new(g, "Canopy Static", "F", Scale::Dorian, 500);
    s.chords("f=Ab3,C4,Eb4,G4 b=Ab3,Bb3,D4,F4 c=G3,Bb3,C4,Eb4 e=G3,Bb3,D4,Eb4");
    s.master(3.1);
    s.ret(0, &[("size", 0.7), ("decay", 2.4)]);
    s.ret(1, &[("div", 7.0), ("feedback", 0.55), ("tone", 2600.0)]);
    s.sampler("Break", "Cellar Chops")
        .mix(-2.0, 0.0, 0.05, 0.0)
        .pat("A", &["0:4 4:4 10:2 9:2 12:4 | 16:4 4:2 19:2 10:2 6:2 28:4"])
        .pat(
            "B",
            &["0:2 0:2 4:3 7 10 10 6:2 12*2:2 14:2 | 19:2 22 23 4:2 4v60 7 0 10 9:2 28:2 12r:2 \
               | 0:3 19 4:2 6:2 10:2 4:2 28 29 30 31 | 16:2 4*3:2 20:2 26:2 0 19 4 4 12*4:4"],
        )
        .pat(
            "C",
            &["0:3 0:3 10:2 4:3 7 12:2 6:2 | 10:3 19:3 4:2 9 10 4 4 28:2 31 31 | 0:3 0:3 10:2 4:3 7 12:2 6:2 \
               | 4*2 4*2 6 7 28:2 12:2 4r:2 20r:2 28*6:4"],
        )
        .lock(
            inst(sampler::TUNE),
            -5.0,
            7.0,
            ".... .... .... .... | .... .... .... .... | .... .... .... .... | 45.. .... .... 9...",
        )
        .pat("D", &[".:12 28:4 | .:14 30 31"]);
    s.drums("Kit", "Tight Break")
        .mix(-7.9, 0.0, 0.08, 0.0)
        .pat("A", &["H x.x. x.x. x.x. x.x."])
        .pat(
            "B",
            &[
                "K x... .... ..x. .... | .... ..x. .... ....",
                "Y x... .... .... .... | .... .... .... .... | .... .... .... .... | .... .... .... ....",
                "A gogo gogo gogo gogo",
            ],
        )
        .pat(
            "C",
            &[
                "K x... .... ..x. .... | .... ..x. .... ....",
                "Y x... .... .... .... | .... .... .... ....",
                "O ..x. ..x. ..x. ..x.",
                "H xgxg xgxg xgxg xgx2",
                "B .... ..o. ...o .... | .... ..o. .o.. ....",
            ],
        );
    s.bass("Sub", "Deep Sine")
        .mix(-1.8, 0.0, 0.0, 0.0)
        .pat("A", &["F1:5 . . F1:3 . Ab1:2 . C2:2 | Bb1:5 . . Bb1:2 . Ab1:3~ . G1:2"])
        .pat("B", &["F1:3 . . F1' . F2' . . F1:3 . Eb1:2 | F1:3 . . Ab1:2 . Bb1:3~ . C2:2 Bb1'_12 ."]);
    s.sampler("Stab", "Rain Stab")
        .mix(-9.4, 0.2, 0.25, 0.45)
        .pat("A", &["F4 . . F4' . . . . . . . . . . . . | . . . . . . C4 . . . . . . . . ."])
        .pat("B", &[". . . . . . F4' . . F4' . . . . . . | . . G4' . . . . . F4' . . C4' . . . ."]);
    s.poly("Pad", "Tape Haze").mix(-9.2, 0.0, 0.35, 0.0).pat("A", &["f:32 | b:16 e:8 c:8"]).pat("B", &["f:16 | b:16"]);
    s.poly("Bird", "Lonely Whistle")
        .mix(-3.3, -0.3, 0.35, 0.5)
        .pat("A", &[". . . . C5:2 Eb5~ . . . . D5'^3 . . . . | .:16 | . . . . G5:3 F5:2~ C5:3~ . . . . | .:16"]);
    s.scene("Ferns", "DA--A-");
    s.scene("Chase", "ABAA--");
    s.scene("Splinter", "BBBB--");
    s.scene("Rain break", "D--AAA");
    s.scene("Canopy", "CCABB-");
    s.song(&[
        (Intro, "Ferns", 8),
        (Main, "Chase", 12),
        (Drop, "Splinter", 12),
        (Breakdown, "Rain break", 8),
        (Drop, "Canopy", 16),
        (Outro, "Ferns", 4),
    ]);
    s
}

/// The grid runs at 140 but only one snare falls in each bar, on beat three.
/// Digits lock the wobble speed: 0 is 1/16, 3 is 1/8, 6 is 1/4, 8 is 1/2.
pub fn dubstep(g: Genre) -> Score {
    let mut s = new(g, "Tidal Machinery", "F", Scale::Phrygian, 520);
    s.chords("f=Ab3,C4,F4,Ab4 g=Gb3,Bb3,Db4,F4 e=Gb3,Bb3,Db4,Eb4 d=F3,Ab3,Db4,F4");
    s.master(3.1);
    s.ret(0, &[("size", 0.85), ("decay", 3.0), ("low_cut", 250.0)]);
    s.ret(1, &[("div", 7.0), ("feedback", 0.6), ("tone", 2200.0)]);
    s.drums("Drums", "Concrete")
        .mix(-2.0, 0.0, 0.08, 0.0)
        .pat("A", &["R .... .... x... .... | .... .... x... ..o.", "H ..o. ..o. ..o. .og."])
        .pat(
            "B",
            &[
                "K x... .... .... ..x. | .... ..x. .... ....",
                "S .... .... X... ....",
                "H ..x. .gx. ..x. .gx3 | ..x. .gx. ..x. x.gg",
                "R .... ...o .... .o.. | ...o .... .... ....",
            ],
        )
        .pat(
            "C",
            &[
                "K x..x .... .... .x.. | x... ..x. ...x ....",
                "S .... .... X... .... | .... .... X... ..g3",
                "C .... .... x... ....",
                "H xg3g xgxg .gxg x3xg",
                "Y x... .... .... .... | .... .... .... ....",
                "L .... .... .... .... | .... .... .... x...",
            ],
        )
        .pat(
            "D",
            &[
                "Y o... .... .... .... | .... .... .... ....",
                "Z .... .... .... .... | .... .... x... ....",
                "L x... .... .... ..o. | .... .... .... ....",
            ],
        );
    let row = "F1:8 F1:4 Ab1:4 | F1:6 . . Gb1:8 | F1:8 C2:4~ Ab1:4~ | Gb1:4 Eb1:4 F1:8~";
    s.bass("Wobble", "Wobble Eighth")
        .mix(-1.2, 0.0, 0.04, 0.0)
        .pat("A", &[row])
        .lock(
            inst(synth::LFO_DIV),
            2.0,
            11.0,
            "6... .... 3... 1... | 3... .... 6... .... | 8... .... 1... 0... | 3... 3... 6... ....",
        )
        .pat(
            "B",
            &["F1:3 F2' . F1:3 . . F1:2 Gb1:2 Ab1:2 | F1:3 F2' . F1:3 . . Eb2:2 Db2:2~ Gb1:2~ \
               | F1:3 F2' . F1:3 . . F1:2 Gb1:2 Ab1:2 | C2:4 Db2:4~ Gb1:4 F1*3:4"],
        )
        .lock(
            inst(synth::LFO_DIV),
            2.0,
            11.0,
            "1... .6.. ..0. 0.3. | 1... .6.. ..3. 0.0. | 1... .6.. ..0. 0.3. | 1... 0... 6... 9...",
        );
    s.bass("Sub", "Deep Sine").mix(-3.1, 0.0, 0.0, 0.0).pat("A", &[row]).pat("B", &["F1:32 | Gb1:16 Eb1:16"]);
    s.poly("Haze", "Dark Matter").mix(-9.9, 0.0, 0.4, 0.0).pat("A", &["f:32 | g:16 e:16"]);
    s.poly("Stab", "Dub Chord")
        .mix(-7.5, -0.2, 0.3, 0.5)
        .pat("A", &[". . . . . . f' . . . . . . . . . | .:16 | . . . d' . . . . . . . . . . f' . | .:16"]);
    s.poly("Bell", "Toy Bell")
        .mix(-3.1, 0.25, 0.4, 0.45)
        .pat("A", &["C5:3 . . . Ab4:2 . . . . . . . . | Db5:3 . . . C5:2 . . . . . . . . | C5:3 . . . F5:2 . . Eb5:2 . . . . | Db5:3 . . . Bb4:2 . . . . . . . ."]);
    s.scene("Low tide", "A-BA--");
    s.scene("Weight", "BAA-A-");
    s.scene("Grind", "CBB---");
    s.scene("Hollow", "D--AAA");
    s.song(&[
        (Intro, "Low tide", 8),
        (Drop, "Weight", 16),
        (Breakdown, "Hollow", 8),
        (Drop, "Grind", 16),
        (Outro, "Low tide", 8),
    ]);
    s
}

/// Kicks leave beat three empty until the four-to-the-floor finale; the hats
/// and rims carry the shuffle.
pub fn uk_garage(g: Genre) -> Score {
    let mut s = new(g, "Corner Shop Sunrise", "C", Scale::Minor, 630);
    s.chords("c=Bb3,D4,Eb4,G4 a=Ab3,C4,Eb4,G4 f=Ab3,C4,Eb4,F4 g=Bb3,D4,F4,G4");
    s.master(1.0);
    s.ret(0, &[("size", 0.4), ("decay", 1.3)]);
    s.ret(1, &[("div", 5.0), ("feedback", 0.4), ("tone", 3500.0)]);
    s.drums("Drums", "Two-Step")
        .mix(-2.0, 0.0, 0.06, 0.0)
        .eq(0.0, 0.0, 3.0)
        .pat("A", &["C .... x... .... x...", "H ..x. ..xg ..x. .gx.", "R ...o .... .o.. ...."])
        .pat(
            "B",
            &[
                "K x... .... ..x. .... | x... ...x ..x. ....",
                "S .... x... .... x... | .... x..g .... x...",
                "H ..xg ..x. .gx. ..xg",
                "O .... .... .... .... | .... .... .... ..x.",
                "R ...o ..o. .... .o.. | ...o .... .o.. .o.o",
                "A gogo gogo gogo gogo",
            ],
        )
        .pat(
            "C",
            &[
                "K x..x .... ..x. ...x | x... ..x. .x.. ....",
                "C .... x... .... x... | .... x... .... x.g.",
                "S .... ...g .g.. ..g. | .... ...g .... .x.2",
                "H .gxg .gx2 .gxg .gxg",
                "B ...o .... ..o. .... | .... .o.. .... o...",
            ],
        )
        .pat("D", &["R ..oo .... .o.o .... | ..oo ..o. .o.o ....", "A gogo gogo gogo gogo"])
        .pat(
            "E",
            &[
                "K x... x... x... x... | x... x... x... x..x",
                "C .... x... .... x...",
                "O ..x. ..x. ..x. ..x.",
                "H .g.g .g.x .g.g .g.x",
                "R ...o ..o. .... .o.. | ...o .... .o.. .o.o",
            ],
        );
    s.bass("Bass", "Organ Floor")
        .mix(-2.1, 0.0, 0.0, 0.0)
        .pat(
            "A",
            &["C2:3 . . . C2' . . G1 . Bb1:2 C2~ . . | Ab1:3 . . . Ab1' . . Eb2 . C2:2 Ab1~ . . \
               | F1:3 . . . F1' . . C2 . Eb2:2 F2~ . . | G1:3 . . . G1' . . D2 . F2:2 D2~ . Bb1'"],
        )
        .pat(
            "B",
            &[". . . C2' . . C3' C2:2 . . G2' . Bb1' C2' . | . . . Ab1' . . Ab2' Ab1:2 . . Eb2' . G1' Ab1' . \
               | . . . F1' . . F2' F1:2 . . C2' . Eb2' F1' . | . . . G1' . . G2' G1:2 . . F2' . D2' Bb1' ."],
        );
    s.poly("Stabs", "Skip Organ")
        .mix(-6.2, 0.1, 0.12, 0.25)
        .pat("A", &[&spread("c a f g", ". . . *' . . *:2 . . *' . . *' . .")])
        .pat("B", &[&spread("c a f g", "*' . . *' . . . . . *' . . *:2 . .")]);
    s.poly("Voice", "Square Voice").mix(-0.8, -0.15, 0.2, 0.35).pat(
        "A",
        &["G4:2 Bb4:3~ . . . C5' . Bb4' G4:3 . . | . . . Eb5' . . D5:2 C5:2~ G4' . . . . . \
               | F4:2 Ab4:3~ . . . C5' . Ab4' F4:3 . . | . . . D5' . . Bb4:2 D5:2~ F5'_2 . . . . ."],
    );
    s.poly("Pad", "Night Drive").mix(-11.5, 0.0, 0.3, 0.0).pat("A", &["c:16 | a:16 | f:16 | g:16"]);
    s.scene("Shutters", "A-A-A");
    s.scene("Two-step", "BAA--");
    s.scene("Skipping", "CBBA-");
    s.scene("Kettle", "D-BAA");
    s.scene("Sunrise", "EABAA");
    s.song(&[
        (Intro, "Shutters", 8),
        (Main, "Two-step", 12),
        (Drop, "Skipping", 12),
        (Breakdown, "Kettle", 8),
        (Drop, "Sunrise", 12),
        (Outro, "Shutters", 4),
    ]);
    s
}

/// A sampled break and a drum machine trade places; many kicks land just off
/// the grid.
pub fn breakbeat(g: Genre) -> Score {
    let mut s = new(g, "Brick Dust Radio", "E", Scale::Minor, 535);
    s.chords("e=G3,B3,D4,E4 a=G3,A3,C4,E4 c=G3,B3,C4,E4 d=F#3,A3,D4,E4");
    s.master(2.9);
    s.ret(0, &[("size", 0.5), ("decay", 1.5)]);
    s.ret(1, &[("div", 5.0), ("feedback", 0.4)]);
    s.sampler("Break", "Kiln Chops")
        .mix(-4.0, 0.0, 0.05, 0.0)
        .pat("A", &["0:4 4:4 8:2 10:2 12:4 | 16:4 20:2 22:2 8:2 27:2 28:4"])
        .pat("B", &["0:3 3 4:4 10:2 3 7 12:4 | 0 3 25:2 4:3 24 10:2 27:2 12*2:2 30 31"])
        .pat("C", &["4:2 7:2 4r:2 7:2 12:4 28:4 | 4:2 7:2 12r:4 28*4:4 30 31 30 31"]);
    s.drums("Kit", "Dust Room")
        .mix(-7.1, 0.0, 0.05, 0.0)
        .pat("A", &["H x.x. x.x. x.x. x.x.", "S .... x... .... x..."])
        .pat(
            "B",
            &[
                "K x..>x .... ..>x. .... | ..>x. .... x..>x ....",
                "S .... X... .... X... | .... X..g .... X...",
                "H x.x. x.x. x.x. x.xx",
                "O .... .... .... ..x. | .... .... .... ....",
            ],
        )
        .pat(
            "C",
            &[
                "K x... ...>x ..x. .>x.. | x..>x .... .>x.. ....",
                "S .... X... .g.. X..g | .g.. X... .... X.xx",
                "B x.x. .x.x .x.x x.x.",
                "H xxxx xxxx xxxx xxxx",
                "Y x... .... .... .... | .... .... .... ....",
            ],
        );
    s.bass("Bass", "Rubber Squelch")
        .mix(-5.2, 0.0, 0.0, 0.0)
        .pat("A", &["E1! . . E1' . G1 . . A1 . E1' . . D2' E2' . | E1! . . E1' . G1 . B1 . A1 . G1~ . D1' . D1'"])
        .pat(
            "B",
            &["E1! . E2' . . E1' G1 . . . A1~ . B1' . D2' E2~ | A1! . A2' . . A1' C2 . . . B1~ . A1' . G1' A1~ \
               | C2! . C3' . . C2' B1 . . . G1~ . A1' . B1' C2~ | D2! . D3' . . D2' C2 . . . A1~ . F#1' . D1' D1~"],
        );
    s.poly("Stabs", "Rave Stab")
        .mix(-8.2, 0.15, 0.15, 0.25)
        .pat("A", &["e' . . . . . . . . . . . . . . . | . . . . . . e' . . . e' . . . . ."])
        .pat("B", &[&spread("e a c d", "*' . . *' . . *' . . . . *' . . *' .")]);
    s.poly("Siren", "Burnt Lead")
        .mix(-2.8, -0.3, 0.2, 0.35)
        .pat("A", &["B4:2 . D5' . . E5:3~ . . . . . . . | . . . . G5' . E5:2~ D5:2~ B4:3~ . . ."]);
    s.poly("Pad", "Night Drive").mix(-10.3, 0.0, 0.3, 0.0).pat("A", &["e:16 | a:16 | c:16 | d:16"]);
    s.scene("Tuning in", "A--A-A");
    s.scene("On air", "ABAA--");
    s.scene("Rubble", "BCBBA-");
    s.scene("Static", "CA--AA");
    s.scene("Rooftop", "ABBB-A");
    s.song(&[
        (Intro, "Tuning in", 8),
        (Main, "On air", 12),
        (Drop, "Rubble", 12),
        (Breakdown, "Static", 8),
        (Drop, "Rooftop", 12),
        (Outro, "Tuning in", 4),
    ]);
    s
}
