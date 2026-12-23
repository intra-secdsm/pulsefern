use super::prelude::*;

/// Cm9 to F9, turned around through Dm7 and Ebmaj7, on a swung machine.
pub fn chicago(g: Genre) -> Score {
    let mut s = new(g, "Basement Permit", "C", Scale::Dorian, 580);
    s.chords("c=Bb3,D4,Eb4,G4 f=A3,C4,Eb4,G4 d=A3,C4,D4,F4 e=G3,Bb3,D4,Eb4");
    s.master(0.5);
    s.ret(0, &[("size", 0.45), ("decay", 1.4)]);
    s.ret(1, &[("div", 5.0), ("feedback", 0.35)]);
    s.drums("Drums", "Jack Works")
        .mix(-2.0, 0.0, 0.05, 0.0)
        .eq(0.0, 0.0, 3.0)
        .pat("A", &["K x... x... x... x...", "O ..x. ..x. ..x. ..x.", "A g.gg g.gg g.gg g.gg"])
        .pat(
            "B",
            &[
                "K x... x... x... x... | x... x... x... x..o",
                "C .... x... .... x...",
                "O ..x. ..x. ..x. ..x.",
                "H xgxg xgxo xgxg xgxx",
                "S .... .... ...g .... | .... ...g .g.. ..g.",
            ],
        )
        .pat(
            "C",
            &[
                "K x... x... x... x... | x... x... x... x... | x... x... x... x... | x... x... ..x. ....",
                "C .... x... .... x... | .... x... .... x..x",
                "O ..x. ..x. ..x. ..x.",
                "H xgxx xgxx xgxx xgxx",
                "B ..x. .x.. x... x... | ..x. .x.. .x.. ....",
                "L .... .... .... .... | .... .... .... .... | .... .... .... .... | .... .... ..x. .xx.",
                "T .... .... .... .... | .... .... .... .... | .... .... .... .... | .... .... x..x x...",
            ],
        )
        .pat("D", &["C .... x... .... x...", "H xgxg xgxo xgxg xgxx", "R ..x. .x.. ..x. .x.. | ..x. .x.. x..x ...."]);
    s.bass("Bass", "Jack Bass")
        .mix(-4.5, 0.0, 0.0, 0.0)
        .pat(
            "A",
            &["C2 . . C2' . . Eb2 . . C2' . . G1 . Bb1 . | F1 . . F1' . . A1 . . F1' . . C2 . Eb2 . \
               | C2 . . C2' . . Eb2 . . C2' . . G1 . Bb1 . | D2 . . D2' . . A1 . Eb2 . . Eb2' . . Bb1 ."],
        )
        .pat("B", &["C2! . C3' . . C2' . Bb1 C2 . . G1' . Bb1 . C2' | F1! . F2' . . F1' . Eb1 F1 . . A1' . C2 . Eb2'"]);
    s.poly("Piano", "Jack Piano")
        .mix(-5.5, -0.1, 0.12, 0.05)
        .pat(
            "A",
            &["c! . . c . . c . . . c . . . . . | f! . . f . . f . . . f . . f . . \
               | c! . . c . . c . . . c . . . . . | d! . . d . . d . e! . . e . . e ."],
        )
        .pat("B", &["c!:6 . . c' . c' . . . . . | f!:6 . . f' . f' . f:3 ."])
        .human(6, 6);
    s.poly("Organ", "Drawbar Organ").mix(-2.3, 0.25, 0.1, 0.1).pat(
        "A",
        &[". . c' . . . c' . . . c' . . c' . . | . . f' . . . f' . . . f' . . f' . . \
           | . . c' . . . c' . . . c' . . c' . . | . . d' . . . d' . . . e' . . e' . ."],
    );
    s.poly("Clavinet", "Soft Clav")
        .mix(-6.0, -0.35, 0.1, 0.25)
        .pat("A", &["G4' . . Bb4' . . C5' . . . G4' . F4' . Eb4' . | . . . F4' . . G4' . . Eb4' . . C4' . . ."]);
    s.scene("Door", "ABB--");
    s.scene("Jack", "BAA--");
    s.scene("Sweat", "CB-AA");
    s.scene("Lights up", "D-A-A");
    s.scene("Peak", "CAAA-");
    s.song(&[
        (Intro, "Door", 8),
        (Main, "Jack", 12),
        (Build, "Sweat", 8),
        (Breakdown, "Lights up", 8),
        (Drop, "Peak", 12),
        (Outro, "Door", 4),
    ]);
    s
}

/// Dm9, Gm9, Bbmaj9, Am7 voiced so that each hand position moves mostly by step.
pub fn deep(g: Genre) -> Score {
    let mut s = new(g, "Harbour Lamps", "D", Scale::Minor, 565);
    s.chords("d=F3,A3,C4,E4 g=F3,A3,Bb3,D4 b=F3,A3,C4,D4 a=E3,G3,C4,E4");
    s.master(1.8);
    s.ret(0, &[("size", 0.7), ("decay", 2.6), ("damp", 3500.0)]);
    s.ret(1, &[("feedback", 0.5), ("tone", 2400.0)]);
    s.drums("Drums", "Velvet Floor")
        .mix(-2.0, 0.0, 0.05, 0.0)
        .eq(0.0, 0.0, 2.0)
        .pat("A", &["H ..o. ..o. ..o. ..o.", "A g.go g.go g.go g.go", "R .... .... ...o .... | .... ..o. ...o ...."])
        .pat(
            "B",
            &[
                "K x... x... x... x...",
                "C .... o... .... o...",
                "H ..x. ..x. ..x. ..x.",
                "A gogg gogg gogg gogo",
                "R .... ...o ..o. .... | ...o ...o .... ..o.",
            ],
        )
        .pat(
            "C",
            &[
                "K x... x... x... x... | x... x... x... x..g",
                "S .... o... .... o.g.",
                "O ..o. ..o. ..o. ..o.",
                "H g.gg g.gg g.gg g.g2",
                "R ...o ..o. .o.. o... | ...o ..o. .... o..?",
                "T .... .... .... .... | .... .... .... .o..",
            ],
        )
        .human(5, 5);
    s.bass("Sub", "Round Sub")
        .mix(-0.8, 0.0, 0.0, 0.0)
        .pat(
            "A",
            &["D2:3 . . . D2' . . A1:2 . . C2:2 . | G1:3 . . . G1' . . D2:2 . . F2' . F1' \
               | Bb1:3 . . . Bb1' . . F1:2 . . A1:2 . | A1:3 . . . A1' . . E2:2 . . C2' . C2'"],
        )
        .pat(
            "B",
            &[". . D2:2 . . D2:2 . . F2' D2' . . C2' . | . . G1:2 . . G1:2 . . Bb1' G1' . . F1' . \
               | . . Bb1:2 . . Bb1:2 . . D2' Bb1' . . A1' . | . . A1:2 . . A1:2 . . C2' E2' . . C2' ."],
        );
    s.poly("Tines", "Warm Tines")
        .mix(-6.0, 0.0, 0.2, 0.15)
        .pat("A", &["d:6 . . d:3 . . . . . | g:6 . . . . g:3 . . . | b:6 . . b:3 . . . . . | a:6 . . . . a' . a:3 ."])
        .human(8, 8);
    s.poly("Organ stab", "Skip Organ")
        .mix(-10.0, -0.2, 0.15, 0.4)
        .pat("A", &[&spread("d g b a", ". . . *' . . *' . . . . . . *' . .")]);
    s.poly("Pad", "Deep Water")
        .mix(-14.4, 0.0, 0.3, 0.0)
        .pat("A", &["d:16 | g:16 | b:16 | a:16"])
        .auto(inst(synth::CUTOFF), &[(0, 420.0), (48, 1100.0), (63, 500.0)]);
    s.poly("Bell", "Toy Bell").mix(-6.6, 0.3, 0.35, 0.4).pat(
        "A",
        &[". . . . . . A4:2 . . C5:2 . . . . | . . D5:3 . . . . . . . . . . . | . . . . . . C5:2 . . D5:2 . . . . | . . E5:3 . . . . C5:3 . . . ."],
    );
    s.scene("Dusk", "A-A-A-");
    s.scene("Quay", "BAA---");
    s.scene("Undertow", "CB-AA-");
    s.scene("Drift", "A---AA");
    s.scene("Late ferry", "CAAA-A");
    s.song(&[
        (Intro, "Dusk", 8),
        (Main, "Quay", 8),
        (Main, "Undertow", 8),
        (Breakdown, "Drift", 8),
        (Main, "Late ferry", 12),
        (Outro, "Dusk", 4),
    ]);
    s
}

const GATE: &str = "* . * * . * . * * . * * . * * .";
const ROLL: &str = ". * * * . * * * . * * * . * * *";

/// Eight bars, the second half replacing C-G with Dm-E and its raised third.
pub fn trance(g: Genre) -> Score {
    let mut s = new(g, "Meridian Lights", "A", Scale::Minor, 500);
    s.chords("a=A3,C4,E4,A4 f=A3,C4,F4,A4 c=G3,C4,E4,G4 g=G3,B3,D4,G4 d=A3,D4,F4,A4 e=G#3n,B3,E4,G#4n");
    let chords = "a f c g a f d e";
    let roots = "A1 F1 C2 G1 A1 F1 D2 E2";
    s.master(-0.4);
    s.ret(0, &[("size", 0.85), ("decay", 3.6), ("pre_delay", 0.03), ("low_cut", 250.0)]);
    s.ret(1, &[("feedback", 0.5), ("tone", 5000.0)]);
    s.drums("Drums", "Skyline")
        .mix(-2.0, 0.0, 0.03, 0.0)
        .eq(0.0, 0.0, 3.0)
        .pat("A", &["K x... x... x... x...", "H ..o. ..o. ..o. ..o."])
        .pat(
            "B",
            &[
                "K x... x... x... x...",
                "C .... x... .... x...",
                "O ..x. ..x. ..x. ..x.",
                "H xgxg xgxg xgxg xgxg",
                "A .... .... .... .... | .... .... .... x.xx",
            ],
        )
        .pat(
            "C",
            &[
                "H ..g. ..g. ..g. ..g.",
                "Y x... .... .... .... | .... .... .... .... | .... .... .... .... | .... .... .... ....",
            ],
        )
        .pat(
            "D",
            &[
                "K x... x... x... x... | x... x... x... x... | x... x... x... x... | x... x... .... ....",
                "S x... x... x... x... | x.x. x.x. x.x. x.x. | xxxx xxxx xxxx xxxx | 2222 2222 2222 ....",
                "O ..x. ..x. ..x. ..x.",
            ],
        )
        .lock(
            lane(S, drum::LEVEL),
            -20.0,
            -4.0,
            "0... 1... 1... 2... | 2.3. 3.3. 4.4. 4.4. | 5555 5566 6666 7777 | 7777 8888 9999 ....",
        )
        .pat(
            "E",
            &[
                "K x... x... x... x... | x... x... x... x... | x... x... x... x... | x... x... x... x.xx",
                "C .... x... .... x...",
                "S .... o... .... o..g",
                "O ..x. ..x. ..x. ..x.",
                "A xgxx xgxx xgxx xgxx",
                "Y x... .... x... .... | .... .... x... ....",
                "T .... .... .... .... | .... .... .... .... | .... .... .... .... | .... .... .xx. ....",
            ],
        );
    s.bass("Bass", "Rolling Sixteen")
        .mix(-4.4, 0.0, 0.0, 0.0)
        .pat("A", &[&spread(roots, ROLL)])
        .pat("B", &[&spread("A1 F1 C2 G1", ". . * . . . * . . . * . . . * .")]);
    s.poly("Gate", "Gated Sky")
        .mix(-4.0, 0.0, 0.2, 0.15)
        .pat("A", &[&spread(chords, GATE)])
        .pat("B", &[&spread("a f c g", GATE)])
        .auto(inst(synth::CUTOFF), &[(0, 500.0), (63, 6500.0)]);
    s.poly("Arp", "Dawn Pluck")
        .mix(-6.4, 0.2, 0.15, 0.3)
        .arp(ArpMode::UpDown, STEP, 2, 55)
        .pat("A", &[&spread(chords, "*:16")])
        .auto(inst(synth::CUTOFF), &[(0, 600.0), (96, 1900.0), (127, 900.0)])
        .pat("B", &[&spread("a f c g", "*:16")])
        .auto(inst(synth::CUTOFF), &[(0, 500.0), (63, 1500.0)]);
    s.poly("Pad", "Motor Strings").mix(-5.2, 0.0, 0.35, 0.0).pat("A", &[&spread(chords, "*:16")]);
    s.poly("Lead", "Super Dawn").mix(2.4, 0.0, 0.25, 0.3).pat(
        "A",
        &["E5:3 A5:3 G5:2 E5:4 C5:4 | C5:3 F5:3 E5:2 C5:4 A4:4 | G4:3 C5:3 D5:2 E5:4 G5:4 | D5:6 B4:6 D5:4 \
           | E5:3 A5:3 B5:2 C6:4 A5:4 | A5:3 F5:3 E5:2 F5:4 A5:4 | F5:3 D5:3 F5:2 A5:4 F5:4 | E5:6 G#5n:6 B5:4"],
    );
    s.scene("Runway", "AB-B--");
    s.scene("Cruise", "BA-A--");
    s.scene("Stratosphere", "C---AA");
    s.scene("Climb", "D-BB--");
    s.scene("Meridian", "EAAA-A");
    s.song(&[
        (Intro, "Runway", 8),
        (Main, "Cruise", 8),
        (Breakdown, "Stratosphere", 16),
        (Build, "Climb", 4),
        (Drop, "Meridian", 16),
        (Outro, "Runway", 4),
    ]);
    s
}

/// Two bars per chord, layers added one at a time and slow filter movement.
pub fn progressive(g: Genre) -> Score {
    let mut s = new(g, "Slow Aperture", "F#", Scale::Minor, 510);
    s.chords("f=A3,C#4,E4,G#4 d=A3,C#4,D4,F#4 a=A3,C#4,E4,B4 e=G#3,B3,E4,F#4");
    let two_bars = "f:32 | d:32 | a:32 | e:32";
    s.master(0.3);
    s.ret(0, &[("size", 0.8), ("decay", 3.2)]);
    s.ret(1, &[("feedback", 0.55), ("tone", 3800.0)]);
    s.drums("Drums", "Motor Room")
        .mix(-2.0, 0.0, 0.04, 0.0)
        .eq(0.0, 0.0, 5.0)
        .pat("A", &["H ..g. ..g. ..g. ..g.", "A g.gg g.gg g.gg g.gg"])
        .pat("B", &["K x... x... x... x...", "H ..x. ..x. ..x. ..x.", "A ggog ggog ggog ggog"])
        .pat(
            "C",
            &[
                "K x... x... x... x... | x... x... x... x... | x... x... x... x... | x... x... x... x.g.",
                "C .... x... .... x...",
                "O ..x. ..x. ..x. ..x.",
                "H g.go g.go g.go g.go",
                "A ggog ggog ggog ggog",
                "T .... .... .... .... | .... .... .... .... | .... .... .... .... | .... .... ...o ..o.",
                "R .... .... .... .... | ...o .... ..o. ....",
            ],
        )
        .pat(
            "D",
            &[
                "K x... x... x... x... | x... x... x... x... | x... x... x... x... | x... x... x... x..x",
                "C .... x... .... x... | .... x... .... x..o",
                "O ..x. ..x. ..x. ..x.",
                "H xgxg xgxg xgxg xgxg",
                "Y x... .... .... .... | .... .... .... .... | .... .... .... .... | .... .... .... ....",
                "R ..o. .o.. ..o. .... | ..o. .o.. .o.. o...",
            ],
        );
    s.bass("Bass", "Warm Floor")
        .mix(0.0, 0.0, 0.0, 0.0)
        .pat("A", &[&spread("F#1 F#1 D2 D2 A1 A1 E1 E1", ". . *:2 . . *:2 . . *:2 . . *:2")])
        .pat(
            "B",
            &["F#1:3 . . F#1' . F#1:2 . . C#2' . E2' . F#1' | F#1:3 . . F#1' . F#1:2 . . E2' . C#2' . A1' \
               | D2:3 . . D2' . D2:2 . . A1' . C#2' . D2' | D2:3 . . D2' . D2:2 . . F#2' . E2' . D2' \
               | A1:3 . . A1' . A1:2 . . E2' . C#2' . A1' | A1:3 . . A1' . A1:2 . . B1' . C#2' . A1' \
               | E1:3 . . E1' . E1:2 . . B1' . G#1' . E1' | E1:3 . . E1' . E1:2 . . B1' . E2' . G#1'"],
        );
    s.poly("Pad", "Slow Horizon")
        .mix(-7.7, 0.0, 0.25, 0.0)
        .pat("A", &[two_bars])
        .auto(inst(synth::CUTOFF), &[(0, 380.0), (96, 1500.0), (127, 700.0)]);
    s.poly("Pluck", "Dew Pluck")
        .mix(-4.3, -0.3, 0.2, 0.4)
        .grid("A", STEP, &["C#5' . . F#5' . . E5' . . A4' . ."])
        .grid("B", STEP, &["C#5' . F#4' . E5' . . C#5' . A4' . B4'?60", ". . . . . . . . . . . ."]);
    s.poly("Arp", "Crystal Arp")
        .mix(-8.1, 0.3, 0.2, 0.25)
        .arp(ArpMode::Up, STEP, 2, 50)
        .pat("A", &[two_bars])
        .auto(inst(synth::CUTOFF), &[(0, 500.0), (112, 3200.0), (127, 1200.0)]);
    s.poly("Lead", "Night Lead")
        .mix(-1.2, 0.1, 0.35, 0.35)
        .pat("A", &["C#5:20 B4:4~ A4:8~ | F#4:24 A4:8 | E5:20 C#5:4~ B4:8~ | G#4:32"]);
    s.scene("First light", "A-AA--");
    s.scene("Rolling", "BAAA--");
    s.scene("Open", "CB-BA-");
    s.scene("Float", "A-A-AA");
    s.scene("Full sun", "DBAAAA");
    s.song(&[
        (Intro, "First light", 8),
        (Main, "Rolling", 8),
        (Build, "Open", 8),
        (Breakdown, "Float", 8),
        (Drop, "Full sun", 16),
        (Outro, "Rolling", 8),
    ]);
    s
}
