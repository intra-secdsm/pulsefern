use super::prelude::*;

/// Fm9, Fm9, Dbmaj7, Cm7 stepping down in the upper voices over a syncopated
/// bass that answers the kick.
pub fn detroit(g: Genre) -> Score {
    let mut s = new(g, "Assembly at Dawn", "F", Scale::Minor, 530);
    s.chords("a=Ab3,C4,Eb4,G4 b=Ab3,C4,Db4,F4 c=G3,Bb3,C4,Eb4");
    s.chords("p=F4,Ab4,C5 q=F4,Ab4,Db5 r=Eb4,G4,Bb4");
    s.master(0.4);
    s.ret(0, &[("decay", 2.8), ("size", 0.7)]);
    s.ret(1, &[("feedback", 0.5), ("tone", 3200.0)]);
    s.drums("Drums", "Motor Room")
        .mix(-2.0, 0.0, 0.04, 0.0)
        .eq(0.0, 0.0, 4.0)
        .pat("A", &["K x... x... x... x...", "H ..o. ..o. ..o. ..o.", "A gogo gogo gogo gogo"])
        .pat(
            "B",
            &[
                "K x... x... x... x...",
                "C .... x... .... x...",
                "O ..x. ..x. ..x. ..x.",
                "H xg.x xg.x xg.x xg.x",
                "R ...x ..x. .... ...x | .... ..x. .x.. ..x.",
                "A gogo gogo gogo gogo",
            ],
        )
        .pat(
            "C",
            &[
                "K x... x... x... x... | x... x... x... x... | x... x... x... x... | x... x... x... ..x.",
                "C .... x... .... x...",
                "O ..x. ..x. ..x. ..x.",
                "H xgox xgox xgox xgox",
                "Y x... .... .... .... | .... .... .... .... | .... .... .... .... | .... .... .... ....",
                "R ...x ..x. .... ...x | .... ..x. .x.. ..x.",
                "T .... .... .... .... | .... .... .... .... | .... .... .... .... | .... .... ..x. x...",
                "L .... .... .... .... | .... .... .... .... | .... .... .... .... | .... .... ...x .xx.",
            ],
        )
        .pat("D", &["H x.g. x.g. x.g. x.gg", "R ...x ..x. .... ...x | .... ..x. .x.. ..x.", "L .... .... .... ..o."]);
    s.bass("Bass", "Rubber Line")
        .mix(-0.6, 0.0, 0.0, 0.0)
        .pat("A", &["F1! . . F1 . Ab1 . . F1 . . Eb2' . C2' . . | F1! . . F1 . Ab1 . . Bb1 . Ab1 . . F1' . Eb1"])
        .pat(
            "B",
            &["F1! . . F1 . Ab1 . . F1 . . Eb2' . C2' . . | F1! . . F1 . Ab1 . . Bb1 . Ab1 . . F1' . . \
               | Db2! . . Db2 . Ab1 . . Db2 . . F1' . Ab1' . . | C2! . . C2 . G1 . . Bb1 . . G1' . Eb1 . ."],
        );
    s.poly("Stabs", "Motor Stab")
        .mix(-6.3, -0.1, 0.18, 0.3)
        .pat(
            "A",
            &["a! . . a . . a . . . . . . . . . | a . . a . . . . . a . . . . . . \
               | b! . . b . . b . . . . . . . . . | c! . . c . . . . . . c . . . . ."],
        )
        .auto(inst(synth::CUTOFF), &[(0, 350.0), (40, 1100.0), (63, 500.0)])
        .pat(
            "B",
            &["a! . . a . . a . . a' . a' . . a . | a . . a . . a . . . a' . . a . . \
               | b! . . b . . b . . b' . b' . . b . | c! . . c . . c . . . c' . c . c ."],
        )
        .auto(inst(synth::CUTOFF), &[(0, 700.0), (48, 2200.0), (63, 900.0)])
        .lock(
            inst(synth::F_DECAY),
            0.12,
            0.6,
            "4... .... .... .... | .... .... .... .... | 9... .... .... .... | 9... .... .... ....",
        );
    s.poly("Strings", "Motor Strings")
        .mix(-9.3, 0.12, 0.3, 0.0)
        .pat("A", &["p:32 | q:16 r:16"])
        .auto(inst(synth::CUTOFF), &[(0, 900.0), (63, 3200.0)]);
    s.poly("Signal", "Robot Lead")
        .mix(-3.2, 0.3, 0.15, 0.45)
        .pat("A", &[". . . C5' . . G4' . . . . Eb5' . . . . | . . . C5' . . G4' . . Bb4' . . . . F4' ."]);
    s.scene("First shift", "A-AA-");
    s.scene("Line running", "BAA--");
    s.scene("Full output", "CBBAA");
    s.scene("Night window", "D-AAA");
    s.song(&[
        (Intro, "First shift", 8),
        (Main, "Line running", 8),
        (Drop, "Full output", 12),
        (Breakdown, "Night window", 8),
        (Drop, "Full output", 8),
        (Outro, "First shift", 4),
    ]);
    s
}

/// One resonant line keeps mutating; a second, twelve steps long, drifts
/// against it.
pub fn acid(g: Genre) -> Score {
    let mut s = new(g, "Solvent Bloom", "A", Scale::Phrygian, 500);
    s.chords("a=A3,C4,E4 b=Bb3,D4,F4 p=A2,E3,A3,C4 q=Bb2,F3,A3,D4");
    s.master(0.9);
    s.ret(0, &[("size", 0.6), ("decay", 2.0)]);
    s.ret(1, &[("div", 5.0), ("feedback", 0.45), ("tone", 2800.0)]);
    s.drums("Drums", "Warehouse")
        .mix(-2.0, 0.0, 0.03, 0.0)
        .eq(0.0, 0.0, 3.0)
        .pat("A", &["K x... x... x... x...", "H ..x. ..x. ..x. ..xg"])
        .pat(
            "B",
            &[
                "K x... x... x... x...",
                "C .... x... .... x...",
                "O ..x. ..x. ..x. ..x.",
                "H xxgx xxgx xxgx xxg2",
                "R .... .... .... .... | .... ...x ..x. .x..",
            ],
        )
        .pat(
            "C",
            &[
                "K x... x... x... x... | x... x... x... x..x",
                "C .... x... .... x... | .... x... .... x.2.",
                "O ..x. ..x. ..x. ..x.",
                "H xx.x xx.x xx.x xx.x",
                "T ..o. .o.. o..o .... | ..o. .o.. o..o .o..",
                "R ...x .... .x.. ..x. | ...x .... .x.. ....",
                "Y x... .... .... .... | .... .... .... ....",
                "Z .... .... .... .... | .... .... .... x...",
            ],
        )
        .pat(
            "D",
            &[
                "H ..g. ..g. ..g. ..g.",
                "S .... .... .... .... | .... .... .... .... | x... x... x... x... | x.x. x.x. xxxx 2222",
                "L .... .... .... ..x. | .... .... .... ..x. | .... .... .... .... | .... .... .... ....",
            ],
        )
        .lock(
            lane(S, drum::LEVEL),
            -16.0,
            -2.0,
            ".... .... .... .... | .... .... .... .... | 0... 1... 2... 3... | 4.4. 5.5. 6677 8899",
        );
    s.bass("Acid", "Acid Saw")
        .mix(-6.6, 0.0, 0.05, 0.12)
        .fx(Distortion, &[("drive", 13.0), ("tone", 7000.0), ("output", -7.0)])
        .pat("A", &["A1! A1' . C2 A1~ . A2! G2~ A1' . A1 Bb1~ A1 . G1 A1~", ".:64"])
        .auto(inst(synth::CUTOFF), &[(0, 160.0), (56, 420.0), (63, 260.0)])
        .pat(
            "B",
            &["A1! A1' . C2 A1~ . A2! G2~ A1' . A1 Bb1~ A1 . G1 A1~ \
               | A1! A1*2 . C2 A1~ . A2! G2~ A1' D2 E2~ Bb1~ A1 . G2! A1~ \
               | A1! A1' . C2 A1~ A2! . G2 A1~ . A1 Bb1~ A1 E2'! G1 A1~ \
               | A1! A2~ A1~ C2 A1~ . A2! G2~ A1' . F2! E2~ C2~ Bb1~ G1 A1~"],
        )
        .auto(inst(synth::CUTOFF), &[(0, 260.0), (32, 520.0), (60, 900.0), (63, 300.0)])
        .pat(
            "C",
            &["A1!*2 A2~ A1 A1 C3!~ A1 Bb1 A1~ A2! A1 G2~ A1 E2! F2~ E2~ A1 \
               | A1! A1 A2~ A1*3 C2 A2!~ A1 Bb2~ A2~ A1 G2! A1~ D2 E2~ G2~ A1"],
        )
        .lock(inst(synth::RESONANCE), 0.55, 0.92, "5... 7... 9.7. 8... | 5... .9.. 7... 9...");
    s.bass("Counter acid", "Acid Square")
        .mix(-11.2, 0.35, 0.1, 0.3)
        .set(inst(synth::CUTOFF), 700.0)
        .grid("A", STEP, &["E3' . . A3! G3~ . C3' . Bb2'?60 . . E3'"])
        .grid("B", STEP, &["A3!' E3' . C4 A3~ . G3' . . Bb3! A3~ E3'"]);
    s.poly("Stab", "Dub Chord").mix(-9.4, -0.25, 0.3, 0.5).pat(
        "A",
        &[". . . a' . . . . . . . . . . . . | . . . . . . a' . . . a' . . . . . | . . . b' . . . . . . . . . . . . | . . . . . . . . . . a'! . . a' . ."],
    );
    s.poly("Fumes", "Dark Matter").mix(-10.5, 0.0, 0.35, 0.0).pat("A", &["p:32 | q:16 p:16"]);
    s.scene("Drip", "AA---");
    s.scene("Reaction", "BB-A-");
    s.scene("Corrosion", "CC-A-");
    s.scene("Vapour", "DAAAA");
    s.scene("Boiling point", "CAB--");
    s.song(&[
        (Intro, "Drip", 8),
        (Main, "Reaction", 12),
        (Drop, "Boiling point", 8),
        (Breakdown, "Vapour", 8),
        (Drop, "Corrosion", 12),
        (Outro, "Drip", 4),
    ]);
    s
}

/// Few sounds, all on different loop lengths, so the groove never quite repeats.
pub fn minimal(g: Genre) -> Score {
    let mut s = new(g, "Paperclip Logic", "G", Scale::Dorian, 545);
    s.chords("g=G3,Bb3,D4,F4 c=G3,Bb3,C4,E4 v=G4,D5");
    s.master(1.4);
    s.ret(0, &[("size", 0.35), ("decay", 0.9), ("damp", 4000.0)]);
    s.ret(1, &[("div", 7.0), ("feedback", 0.58), ("tone", 2200.0)]);
    s.drums("Drums", "Pinpoint")
        .mix(-2.0, 0.0, 0.05, 0.0)
        .pat("A", &["K x... x... x... x...", "H .... ..o. .... ..o."])
        .pat(
            "B",
            &[
                "K x... x... x... x... | x... x... x... x.g.",
                "C .... x... .... x...",
                "H ..x. ..x. ..x. ..x.",
                "O .... .... .... .... | .... .... .... ..?.",
                "A g.g. ggg. g.g. gg?.",
            ],
        )
        .lock(lane(H, drum::DECAY), 0.012, 0.07, "..1. ..3. ..1. ..7. | ..1. ..2. ..5. ..0.")
        .pat(
            "C",
            &[
                "K x... x... x... x... | x... x... x.x. x...",
                "S .... .... .... .... | .... .... .... ...x",
                "C .... x... .... x...",
                "H ..x. .gx. ..x. .gx.",
                "A gogo gogo gogo gogo",
                "O .... .... ..x. ....",
            ],
        )
        .pat("D", &["H ..o. ...g ..o. ....", "A g.g. ggg. g.g. gg?."]);
    s.drums("Ticks", "Pinpoint")
        .mix(-3.8, 0.0, 0.12, 0.2)
        .grid("A", STEP, &["R ..x..o."])
        .grid("B", STEP, &["R ..x..o. ..x..?. ", "Z .......  ...x..?", "B ....... x......"])
        .lock(lane(R, drum::PAN), -0.7, 0.7, "..0..9. ..3..6.")
        // Six beats long: it turns against the bar but stays on the off-beats.
        .grid("C", STEP, &["T ..o. .... ..x. .... ..g. ....", "Z .... ...? .... ...x .... ...."]);
    s.bass("Bass", "Pin Drop")
        .mix(-5.5, 0.0, 0.0, 0.0)
        .pat("A", &["G1 . . . . . G1' . . . Bb1 . . . . . | G1 . . . . . G1' . . F1 . . . . D2'?70 ."])
        .pat("B", &["G1 . . G1' . . Bb1 . . . D2' . . C2 . . | G1 . . G1' . . E2' . . F1 . . F1' . . ."]);
    s.poly("Blip", "Pin Pluck")
        .mix(-7.9, -0.3, 0.1, 0.35)
        .grid("A", STEP, &["D4' . . G4'?70 . . F4' . . D4'?50 . ."])
        .grid("B", STEP, &["D4' . G4' . . E4'?60 . D5' . . F4*2 . . . Bb3' . . . ."])
        .lock(inst(synth::CUTOFF), 700.0, 3500.0, "2.6..4.9..3...1....");
    s.poly("Echo chord", "Dub Chord")
        .mix(-6.7, 0.15, 0.2, 0.6)
        .pat(
            "A",
            &[". . . . . . g' . . . . . . . . . | .:16 | . . . . . . . . . . . c' . . . . | . . . g'v60 . . . . . . . . . . . ."],
        )
        .auto(inst(synth::CUTOFF), &[(0, 400.0), (48, 1500.0), (63, 500.0)]);
    s.poly("Air", "Vapor")
        .mix(-19.1, 0.0, 0.3, 0.0)
        .pat("A", &["v:64"])
        .auto(inst(synth::CUTOFF), &[(0, 500.0), (40, 3000.0), (63, 700.0)]);
    s.scene("Desk", "AAA---");
    s.scene("Folded", "BBAA--");
    s.scene("Interlock", "CCB-A-");
    s.scene("Loose sheet", "DA-BAA");
    s.scene("Restack", "BCBAA-");
    s.song(&[
        (Intro, "Desk", 8),
        (Main, "Folded", 8),
        (Main, "Interlock", 12),
        (Breakdown, "Loose sheet", 8),
        (Main, "Restack", 8),
        (Outro, "Desk", 4),
    ]);
    s
}

/// An insistent sixteenth-note bass that grinds against the flat second.
pub fn industrial(g: Genre) -> Score {
    let mut s = new(g, "Rivet Season", "C", Scale::Phrygian, 500);
    s.chords("a=C3,G3,C4,Eb4 b=Db3,Ab3,Db4,F4 c=Bb2,F3,Bb3,Db4");
    s.master(-0.3);
    s.ret(0, &[("size", 0.45), ("decay", 1.3), ("damp", 7000.0)]);
    s.ret(1, &[("div", 2.0), ("feedback", 0.35)]);
    s.drums("Drums", "Foundry")
        .mix(-2.0, 0.0, 0.08, 0.0)
        .pat("A", &["K x... x... x... x...", "B .... .... .... ..x. | .... .... .x.. ...."])
        .pat(
            "B",
            &[
                "K x... x... x... x... | x... x... x... x.x.",
                "S .... X... .... X...",
                "H x.x. x.x. x.x. x.xx",
                "R ...x .... ..x. .... | ...x .... ..x. .x..",
            ],
        )
        .pat(
            "C",
            &[
                "K x... x... x... x.x. | x... x... x..x x...",
                "S .... X... .... X...",
                "C .... x... .... x...",
                "O .... ..x. .... ..x.",
                "H x.xx x.xx x.xx x.xx",
                "L .... .... .... .... | .... .... .... .xx.",
            ],
        )
        .pat(
            "D",
            &[
                "L x... ..x. .... x... | x... ..x. ...x ..x.",
                "H .... x... .... x...",
                "Y x... .... .... .... | .... .... .... ....",
            ],
        );
    s.sampler("Metal", "Anvil")
        .mix(-7.2, 0.3, 0.25, 0.15)
        .pat("A", &["C4 . . . . . . . . . . G3 . . . . | . . . . . . C4 . . . . . . C4v60 . ."])
        .pat("B", &[". . C4 . . . . G3 . . C4v70 . . . . . | . . C4 . . . . G3 . . C4v70 . . Eb4*2 . ."]);
    s.bass("Bass", "Iron Ostinato")
        .mix(-5.2, 0.0, 0.0, 0.0)
        .pat("A", &["C2! C2 C2 C3' C2 C2 Bb1 C2 C2! C2 C2 C3' Db2 Db2 Bb1 Bb1"])
        .pat(
            "B",
            &["C2! C2 C2 C3' C2 C2 Bb1 C2 C2! C2 C2 C3' Db2 Db2 Bb1 Bb1 \
               | C2! C2 C2 C3' C2 C2 Bb1 C2 C2! C2 C2 C3' Eb2 Eb2 Db2 Db2 \
               | Ab1! Ab1 Ab1 Ab2' Ab1 Ab1 G1 Ab1 Ab1! Ab1 Ab1 Ab2' Ab1 Ab1 Bb1 Bb1 \
               | Db2! Db2 Db2 Db3' Db2 Db2 C2 Db2 Bb1! Bb1 Bb1 Bb2' Bb1 Bb1 Bb1 Bb1"],
        )
        .lock(inst(synth::CUTOFF), 700.0, 2600.0, "2..5 ..2. 3..7 5.2.")
        .pat("C", &["C2:6 . . C2:4 . . Bb1:2 | C2:6 . . G1:4 . . C2:2 | Db2:6 . . Db2:4 . . Ab1:2 | Bb1:6 . . Bb1:4 . . Db2:2"]);
    s.poly("Siren", "Burnt Lead")
        .mix(-0.9, -0.2, 0.2, 0.2)
        .pat("A", &["C4:3 Db4:3 C4:2 . . . . Bb3:2 Ab3:2 | C4:3 Db4:3 Eb4:2 . . . . Db4:2 Bb3:2 | C4:3 Db4:3 C4:2 . . . . Ab3:2 Eb4:2 | F4:4~ Db4:4~ . . . . Bb3*4:4"]);
    s.poly("Hall", "Cold Section").mix(-9.8, 0.0, 0.4, 0.0).pat("A", &["a:32 | b:16 c:16"]);
    s.scene("Gate", "AA---");
    s.scene("Press", "BBA--");
    s.scene("Overtime", "CABA-");
    s.scene("Furnace", "DAC-A");
    s.song(&[
        (Intro, "Gate", 4),
        (Build, "Press", 8),
        (Main, "Overtime", 16),
        (Breakdown, "Furnace", 8),
        (Drop, "Overtime", 8),
        (Outro, "Press", 4),
    ]);
    s
}

/// The melody waits for the break and returns in the finale; the drops before
/// it are carried by the distorted kick and an off-beat bass.
pub fn hardcore(g: Genre) -> Score {
    let mut s = new(g, "Redline Choir", "E", Scale::Minor, 500);
    s.chords("e=G3,B3,E4 c=G3,C4,E4 a=A3,C4,E4 b=A3,B3,D#4n,F#4");
    s.master(0.5);
    s.ret(0, &[("size", 0.55), ("decay", 1.8), ("low_cut", 300.0)]);
    s.ret(1, &[("div", 5.0), ("feedback", 0.35)]);
    s.drums("Drums", "Overdrive")
        .mix(-2.0, 0.0, 0.03, 0.0)
        .eq(0.0, 0.0, 3.0)
        .pat("A", &["K x... x... x... x...", "H ..o. ..o. ..o. ..o."])
        .pat(
            "B",
            &[
                "K x... x... x... x... | x... x... x... x... | x... x... x... x... | x... x... x.x. xxxx",
                "C .... x... .... x...",
                "O ..x. ..x. ..x. ..x.",
                "H x.g. x.g. x.g. x.gg",
            ],
        )
        .pat(
            "C",
            &[
                "K x... x... x... x... | x... x... x..x ..x.",
                "S .... x..g .... x.g. | .... x..g ..x. x.xx",
                "O ..x. ..x. ..x. ..x.",
                "H xxxx xxxx xxxx xxxx",
                "Z .... .... .... ..x. | .... .... .... ....",
            ],
        )
        .pat(
            "D",
            &[
                "Y x... .... .... .... | .... .... .... .... | .... .... .... .... | .... .... .... ....",
                "S .... .... .... .... | .... .... .... .... | x... x... x... x... | x.x. x.x. xxxx 2222",
                "H .... ..o. .... ..o.",
            ],
        )
        .lock(
            lane(S, drum::LEVEL),
            -18.0,
            -3.0,
            ".... .... .... .... | .... .... .... .... | 0... 1... 2... 3... | 4.4. 5.5. 6677 8899",
        );
    s.bass("Bass", "Machine Hammer")
        .mix(-7.7, 0.0, 0.0, 0.0)
        .pat("A", &[&spread("E2 C2 A1 B1", ". . * . . . * . . . * . . . * .")])
        .pat("B", &[&spread("E2/E3 C2/C3 A1/A2 B1/B2", ". . * *' . . * +' . . * *' . + *' .")]);
    s.poly("Stabs", "Rave Stab")
        .mix(-5.7, 0.0, 0.15, 0.1)
        .pat("A", &[&spread("e c a b", "* . . * . . * . . . * . * . . .")])
        .pat("B", &[&spread("e c a b", "*:12 . . . .")])
        .auto(inst(synth::CUTOFF), &[(0, 500.0), (63, 4500.0)]);
    s.poly("Hoover", "Hoover Cry").mix(1.7, 0.15, 0.15, 0.1).pat(
        "A",
        &["E4:3 G4:3~ E4:2~ . . D4:2 E4:4~ | E4:3 G4:3~ C4:2~ . . B3:2 C4:4~ \
           | A3:3 C4:3~ E4:2~ . . G4:2 A4:4~ | B3:3 F#4:3~ B4:2~ . . A4:2 F#4:4~"],
    );
    s.poly("Anthem", "Super Dawn").mix(1.8, 0.0, 0.3, 0.2).pat(
        "A",
        &["B4:3 E5:3 G5:2 F#5:4 E5:4 | E5:3 D5:3 C5:2 G4:4 C5:4 | C5:3 B4:3 A4:2 E5:4 C5:4 | B4:6 D#5n:6 F#5:4"],
    );
    s.scene("Ignition", "A-A--");
    s.scene("Redline", "BA-A-");
    s.scene("Overrev", "CB-A-");
    s.scene("Choir", "D-B-A");
    s.scene("Finale", "BBB-A");
    s.song(&[
        (Intro, "Ignition", 8),
        (Drop, "Redline", 12),
        (Main, "Overrev", 12),
        (Breakdown, "Choir", 12),
        (Drop, "Finale", 16),
        (Outro, "Redline", 8),
    ]);
    s
}
