use super::prelude::*;

/// Bm, G, D, A; the second time round it turns through Em to F#m.
pub fn synthwave(g: Genre) -> Score {
    let mut s = new(g, "Coastline Turbo", "B", Scale::Minor, 500);
    s.chords("b=F#3,B3,D4 g=G3,B3,D4 d=F#3,A3,D4 a=E3,A3,C#4 e=G3,B3,E4 f=F#3,A3,C#4");
    s.master(-0.1);
    s.ret(0, &[("size", 0.65), ("decay", 1.9), ("pre_delay", 0.02)]);
    s.ret(1, &[("div", 7.0), ("feedback", 0.45), ("tone", 5000.0)]);
    s.drums("Drums", "Neon Gate")
        .mix(-2.0, 0.0, 0.12, 0.0)
        .pat("A", &["K x... .... x... ....", "H x.o. x.o. x.o. x.o."])
        .pat(
            "B",
            &[
                "K x... .... x.x. .... | x... ..x. x... ....",
                "S .... X... .... X...",
                "H x.o. x.o. x.o. x.oo",
                "O .... .... .... .... | .... .... .... ..x.",
            ],
        )
        .pat(
            "C",
            &[
                "K x... x... x... x... | x... x... x... x... | x... x... x... x... | x... x... x... ....",
                "S .... X... .... X...",
                "O ..x. ..x. ..x. ..x.",
                "Y x... .... .... .... | .... .... .... .... | .... .... .... .... | .... .... .... ....",
                "T .... .... .... .... | .... .... .... .... | .... .... .... .... | .... .... x.xx ....",
                "L .... .... .... .... | .... .... .... .... | .... .... .... .... | .... .... .... .xx.",
            ],
        );
    s.bass("Bass", "Octave Runner")
        .mix(-3.4, 0.0, 0.0, 0.0)
        .pat("A", &[&spread("B1/B2 G1/G2 D2/D3 A1/A2", "* . * . + . * . * . * . + . * .")])
        .pat("B", &[&spread("B1/B2 G1/G2 D2/D3 A1/A2 B1/B2 G1/G2 E2/E3 F#1/F#2", "* * + * * * + * * * + * * * + *")]);
    s.poly("Brass", "Neon Brass")
        .mix(-1.8, 0.0, 0.2, 0.0)
        .pat("A", &[&spread("b g d a", "*:6 . . *:6 . .")])
        .pat("B", &["b:12 . . . . | g:12 . . . . | d:12 . . . . | a:12 . . . . | b:12 . . . . | g:12 . . . . | e:12 . . . . | f:12 . . . ."]);
    s.poly("Pad", "Night Drive")
        .mix(-5.8, 0.0, 0.25, 0.0)
        .pat("A", &["b:16 | g:16 | d:16 | a:16"])
        .pat("B", &["b:16 | g:16 | d:16 | a:16 | b:16 | g:16 | e:16 | f:16"]);
    let arp = |bars: &str| {
        let bar = |c| match c {
            'b' => "B4 F#4 D5 F#4 B4 F#4 E5 F#4 B4 F#4 D5 F#4 C#5 F#4 B4 F#4",
            'g' => "B4 G4 D5 G4 B4 G4 E5 G4 B4 G4 D5 G4 C#5 G4 B4 G4",
            'd' => "A4 F#4 D5 F#4 A4 F#4 E5 F#4 A4 F#4 D5 F#4 B4 F#4 A4 F#4",
            _ => "A4 E4 C#5 E4 A4 E4 E5 E4 A4 E4 C#5 E4 B4 E4 A4 E4",
        };
        bars.chars().map(bar).collect::<Vec<_>>().join(" | ")
    };
    s.poly("Arp", "Bit Runner").mix(-10.2, 0.35, 0.15, 0.35).pat("A", &[&arp("bgda")]).pat("B", &[&arp("bgdabgga")]);
    s.poly("Lead", "Night Lead").mix(3.1, -0.05, 0.25, 0.3).pat(
        "A",
        &["F#5:6 E5:2~ D5:4 C#5:4 | D5:8 B4:4 D5:4 | F#5:6 G5:2~ F#5:4 D5:4 | E5:12~ C#5:4 \
               | F#5:6 E5:2~ D5:4 F#5:4 | G5:8 F#5:4 D5:4 | E5:6 G5:2~ B5:4 G5:4 | F#5:12~ C#5:4"],
    );
    s.scene("Garage door", "A--AA-");
    s.scene("Coast road", "BAAA--");
    s.scene("Overtake", "CBB-BA");
    s.scene("Tunnel", "A--B-A");
    s.song(&[
        (Intro, "Garage door", 4),
        (Main, "Coast road", 8),
        (Main, "Overtake", 8),
        (Breakdown, "Tunnel", 8),
        (Drop, "Overtake", 8),
        (Outro, "Coast road", 4),
    ]);
    s
}

/// Loops of 7, 14, 20 and 12 triplet steps slide over a slow Lydian progression.
/// Kick and snare keep to the bar, so there is always a beat to hold on to.
pub fn idm(g: Genre) -> Score {
    let mut s = new(g, "Paper Machines", "Eb", Scale::Lydian, 500);
    s.chords("e=G3,Bb3,D4,F4 f=A3,C4,F4,G4 c=G3,Bb3,D4,Eb4 g=F3,Bb3,D4,G4");
    s.master(0.0);
    s.ret(0, &[("size", 0.6), ("decay", 2.4)]);
    s.ret(1, &[("div", 4.0), ("feedback", 0.55)]);
    let triplet = STEP * 2 / 3;
    // Four bars of a loop that is out of step with them.
    let turning = |lane: char, steps: &str| format!("{lane} {}", steps.chars().cycle().take(64).collect::<String>());
    s.drums("Drums", "Shortwave")
        .mix(-2.0, 0.0, 0.08, 0.05)
        .pat("A", &["K x... .... ..x. .... | ...x .... .... ..?.", "R .... x... ...? .... | .... .x.. .... x..."])
        .pat(
            "B",
            &[
                "K x..x .... ..x. .... | x... ...x ..x. ....",
                "S .... x... .... x... | .... x... .... x.3. | .... x... .... x... | .... x... .... x.5.",
                "H x.x. x.x2 x.x. x.x. | x.x. x.x4 x.x. x.3.",
                "Z .... .... ...% .... | .... ..?. .... ....",
            ],
        )
        .lock(
            lane(S, drum::TUNE),
            0.0,
            20.0,
            ".... 3... .... 6... | .... 2... .... 4.9. | .... 3... .... 7... | .... 2... .... 4.9.",
        )
        .grid(
            "C",
            STEP,
            &[
                "K x..x .... ..x. .... | x... .x.. ...x ....",
                "S .... x... .... x... | .... x... .... x..g",
                &turning('H', "xx2.x3.x.xx.4."),
                &turning('T', "............?."),
                &turning('B', "..?......x...."),
            ],
        )
        .lock(lane(K, drum::TUNE), -4.0, 12.0, "2..5 .... ..1. .... | 2... .8.. ...1 ....")
        .grid("D", STEP, &["R ..x..?.", "A g.gg.g."]);
    s.drums("Flicker", "Pinpoint")
        .mix(-1.2, 0.0, 0.15, 0.3)
        .grid("A", triplet, &["H x.gx.gx?gx.2", "Z ....?......%", "R .......?...."])
        .lock(lane(H, drum::PAN), -0.8, 0.8, "0.92.75.38.1");
    s.bass("Bass", "Felt Bass")
        .mix(-0.9, 0.0, 0.0, 0.0)
        .pat("A", &["Eb2:5 . . . Bb1:2 . . . Eb2' . . | F2:4 . . . . . C2:2 . A1:2 . . | C2:5 . . . G1:2 . . . C2' . . | G1:4 . . . . . D2:3 . . . ."])
        .pat("B", &["Eb1:3 . Eb2*3 . . . G1' . Bb1:2 . . . . | F1:3 . . F2' . . A1' . . C2:2 . . ."]);
    s.poly("Bells", "Toy Bell")
        .mix(-0.7, 0.2, 0.3, 0.35)
        .grid("A", STEP, &["Bb4 . . D5 . F5?70 . . G4 . . A4 . . C5?60 . . . . ."])
        .human(14, 10)
        .grid("B", triplet, &["G5'?80 . D5' . . Bb4' F5*2 . . A4' . C5'?50"]);
    s.poly("Choir", "Glass Choir").mix(-6.8, 0.0, 0.3, 0.0).pat("A", &["e:16 | f:16 | c:16 | g:16"]);
    s.poly("Rain", "Metal Rain").mix(-8.9, -0.2, 0.35, 0.2).pat("A", &["G4:20 .:12 | D5:12 .:20"]);
    s.scene("Unfold", "AA-AA-");
    s.scene("Crease", "BAA-A-");
    s.scene("Tessellate", "C-B-AA");
    s.scene("Watermark", "D--BA-");
    s.scene("Origami", "B-BAA-");
    s.song(&[
        (Intro, "Unfold", 8),
        (Main, "Crease", 12),
        (Build, "Tessellate", 8),
        (Breakdown, "Watermark", 8),
        (Main, "Origami", 12),
    ]);
    s
}

/// Eight slow bars of Dbmaj9, Bbm11, Gbmaj9 and Absus4 under bells whose
/// loop lengths never line up.
pub fn ambient(g: Genre) -> Score {
    let mut s = new(g, "Tidewater Archive", "Db", Scale::Major, 500);
    s.chords("d=F3,Ab3,C4,Eb4 b=F3,Ab3,Db4,Eb4 g=F3,Bb3,Db4,Ab4 a=Eb3,Ab3,Db4,Eb4 h=Ab4,Eb5 i=Ab4,F5 j=Ab4,Db5");
    s.master(-0.9);
    s.ret(0, &[("size", 1.0), ("decay", 9.0), ("damp", 4200.0), ("pre_delay", 0.05)]);
    s.ret(1, &[("div", 9.0), ("feedback", 0.65), ("tone", 2600.0)]);
    s.poly("Horizon", "Slow Horizon")
        .mix(-5.0, 0.0, 0.4, 0.0)
        .pat("A", &["d:32 | b:32 | g:32 | a:32"])
        .auto(inst(synth::CUTOFF), &[(0, 450.0), (64, 1300.0), (127, 500.0)])
        .pat("B", &["g:32 | a:32"])
        .auto(inst(synth::CUTOFF), &[(0, 700.0), (32, 1800.0), (63, 800.0)]);
    s.bass("Depth", "Deep Sine")
        .mix(-6.5, 0.0, 0.1, 0.0)
        .set(inst(synth::A_ATTACK), 0.6)
        .set(inst(synth::A_RELEASE), 1.8)
        .pat("A", &["Db2:28 .:4 | Bb1:28 .:4 | Gb1:28 .:4 | Ab1:28 .:4"])
        .pat("B", &["Gb1:28 .:4 | Ab1:28 .:4"]);
    s.poly("Air", "Frozen Air")
        .mix(-14.0, 0.0, 0.5, 0.15)
        .eq(0.0, 0.0, 4.0)
        .pat("A", &["h:32 | j:32 | i:32 | h:32"])
        .auto(strip(VOLUME), &[(0, -20.0), (72, -11.0), (127, -20.0)])
        .pat("B", &["i:32 | h:32"]);
    s.poly("Bells", "Toy Bell")
        .mix(3.0, 0.0, 0.5, 0.5)
        .grid("A", STEP, &["Ab4v70 . . . . . . Eb5v60?70 . . . . . . . . . Db5v75 . . . . . . . . . ."])
        .grid("B", STEP, &["F5v60 . . . . Eb5v70 . . . . . . Ab5v50?60 . . . . . . Bb4v65 . . . . . . ."]);
    s.poly("Wood", "Thumb Wood").mix(0.4, -0.35, 0.4, 0.45).grid(
        "A",
        STEP,
        &[". . . Db4v60 . . Ab4v70?80 . . . . . Eb4v60 . . . . Ab3v70 ."],
    );
    s.drums("Far drums", "Fog")
        .mix(1.8, 0.0, 0.5, 0.2)
        .pat(
            "A",
            &[
                "K o... .... .... .... | .... .... .... ....",
                "L .... .... .... .... | .... .... ..g. ....",
                "A .... .... g... .... | .... g... .... ....",
            ],
        )
        .pat(
            "B",
            &[
                "K o... .... ..g. .... | .... ..o. .... ....",
                "S .... .... o... .... | .... .... o... ....",
                "H ..g. ..g. ..g. ..g.",
                "Y o... .... .... .... | .... .... .... .... | .... .... .... .... | .... .... .... ....",
            ],
        );
    s.sampler("Surface", "Vinyl Bed").mix(-6.8, 0.0, 0.1, 0.0).pat("A", &["C4:64"]);
    s.scene("Low water", "A--A--A");
    s.scene("Current", "AAA-A-A");
    s.scene("Lantern boats", "BBBBAB-");
    s.scene("Undersea", "-AA--A-");
    s.scene("Shoreline", "A-ABA--");
    s.song(&[
        (Intro, "Low water", 8),
        (Main, "Current", 8),
        (Main, "Lantern boats", 4),
        (Breakdown, "Undersea", 8),
        (Outro, "Shoreline", 8),
    ]);
    s
}

/// Cmaj9, Bm7, Am9, Gmaj9: the chords walk down with the bass.
pub fn downtempo(g: Genre) -> Score {
    let mut s = new(g, "Balcony Weather", "G", Scale::Major, 575);
    s.chords("c=B3,D4,E4,G4 b=A3,B3,D4,F#4 a=G3,B3,C4,E4 g=F#3,A3,B3,D4 d=F#3,A3,C4,E4");
    s.master(2.3);
    s.ret(0, &[("size", 0.65), ("decay", 2.4), ("damp", 3800.0)]);
    s.ret(1, &[("feedback", 0.45), ("tone", 2500.0)]);
    s.drums("Drums", "Dust Room")
        .mix(-2.0, 0.0, 0.08, 0.0)
        .pat("A", &["R .... o... .... o... | .... o... ...g o...", "A g.go g.go g.go g.go"])
        .pat(
            "B",
            &[
                "K x... .... ..x. .... | x..o .... ..x. ....",
                "S .... >x... .... >x... | .... >x... .g.. >x..g",
                "H x.o. x.og x.o. x.o.",
            ],
        )
        .human(6, 7)
        .pat(
            "C",
            &[
                "K x... ...x .... x... | .... ..x. x... ....",
                "S .... >x..g .... >x... | .g.. >x... .... >x.oo",
                "H xgog xgog xgog xgog",
                "O .... .... .... ..o. | .... .... .... ....",
                "B .... ..o. .... .... | .... ..o. ..o. ....",
            ],
        )
        .human(6, 7);
    s.bass("Bass", "Felt Bass")
        .mix(-3.4, 0.0, 0.0, 0.0)
        .pat("A", &["C2:6 . . . . C2' . G1:2 . . | B1:6 . . . . B1' . F#1:2 . . | A1:6 . . . . A1' . E2:2 . . | G1:6 . . G1' . . . B1' . D2' ."])
        .pat("B", &["C2:3 . . E2' . G2' . . C2:2 . . B1' . | B1:3 . . D2' . F#2' . . B1:2 . . A1' . | A1:3 . . C2' . E2' . . A1:2 . . G1' . | D2:3 . . F#2' . A2' . . D2:2 . . B1' ."]);
    s.poly("Keys", "Dusty Keys")
        .mix(-4.7, -0.1, 0.18, 0.12)
        .pat("A", &["c:7 . . . c:4 . . | b:7 . . . . . b:3 . | a:7 . . . a:4 . . | g:10 . . . . . ."])
        .human(9, 8)
        .pat("B", &["c:3 . . c' . . c:3 . . . . . | b:3 . . b' . . b:3 . . . . . | a:3 . . a' . . a:3 . . . . . | d:3 . . d' . . d:5 . . ."])
        .human(9, 8);
    s.poly("Pad", "Tape Haze").mix(-11.5, 0.0, 0.3, 0.0).pat("A", &["c:16 | b:16 | a:16 | g:16"]);
    s.poly("Kalimba", "Thumb Wood")
        .mix(-2.3, 0.3, 0.25, 0.35)
        .pat("A", &["G4 . . B4 . . D5 . . . B4 . . . . . | F#4 . . A4 . . D5 . . . . . B4 . A4 . | E4 . . G4 . . B4 . . . C5 . . . . . | D4 . . F#4 . . B4 . . . A4 . . . . ."])
        .human(10, 9);
    s.poly("Whistle", "Lonely Whistle")
        .mix(-4.4, -0.25, 0.4, 0.35)
        .pat("A", &["B4:6 D5:2~ E5:4~ . . . . | D5:8 . . . . A4:4 | C5:6 B4:2~ G4:4~ . . . . | A4:10 . . . . . ."]);
    s.scene("Open doors", "A-AA--");
    s.scene("Balcony", "BAA---");
    s.scene("Warm front", "CBBA--");
    s.scene("Overcast", "A--AAA");
    s.scene("Clearing", "CAAA-A");
    s.song(&[
        (Intro, "Open doors", 4),
        (Main, "Balcony", 8),
        (Main, "Warm front", 8),
        (Breakdown, "Overcast", 8),
        (Main, "Clearing", 8),
        (Outro, "Open doors", 4),
    ]);
    s
}

/// Cm(add9), Cm(add9), Fm9, G7b9. The leading note B leans back into C.
pub fn trip_hop(g: Genre) -> Score {
    let mut s = new(g, "Ashtray Constellations", "C", Scale::Minor, 570);
    s.chords("c=G3,C4,D4,Eb4 f=Ab3,C4,Eb4,G4 g=F3,Ab3,B3n,D4 a=Ab3,C4,Eb4,F4");
    s.master(1.6);
    s.ret(0, &[("size", 0.6), ("decay", 2.2), ("damp", 2800.0)]);
    s.ret(1, &[("div", 7.0), ("feedback", 0.5), ("tone", 1800.0)]);
    s.sampler("Break", "Porch Chops")
        .mix(-2.0, 0.0, 0.06, 0.0)
        .pat("A", &["0:7 7:3 10:2 12:4 | 16:2 18:2 20:4 24:4 28:4"])
        .pat("B", &["0:4 4:3 7 10:2 0:2 12:3 15 | 16:2 18:2 4:4 7:2 25:2 28:2 12r:2"])
        .pat("C", &["0:4 4:4 8:4 12:4 | 0:4 20:4 24:4 28:2 28:2"]);
    s.drums("Kit", "Dust Room")
        .mix(-4.6, 0.0, 0.1, 0.1)
        .pat("A", &["K x... .... ..x. .... | x.x. .... .... ....", "S .... .... .... .... | .... .... .... ..g."])
        .pat(
            "B",
            &[
                "O .... .... .... ..o. | .... .... .... ....",
                "R .... ...o ..o. .... | ...o .... .o.. ....",
                "K x... .... ..x. ....",
            ],
        )
        .pat("C", &["Y o... .... o... ....", "H ..o. ..o. ..o. ..og", "B .... .... .... .... | .... .... ..o. ...."]);
    s.bass("Bass", "Smoke Upright")
        .mix(-2.3, 0.0, 0.0, 0.0)
        .pat(
            "A",
            &["C2:3 . . Eb2' . . G1:2 . . Bb1' C2' . . | C2:3 . . Eb2' . . G2:2~ . . F2' Eb2' . . \
               | F1:3 . . Ab1' . . C2:2 . . Eb2' F2' . . | G1:3 . . B1n' . . D2:2 . . F2' D2' . B1n'"],
        )
        .human(8, 6)
        .pat("B", &["C2:10 . . . G1:3 | Ab1:10 . . . C2:3 | F1:10 . . . Ab1:3 | G1:10 . . . B1n:3"]);
    s.poly("Strings", "Paper Strings")
        .mix(-8.8, 0.0, 0.3, 0.0)
        .set(inst(synth::CUTOFF), 1500.0)
        .pat("A", &["c:32 | f:16 g:16"]);
    s.poly("Keys", "Dusty Keys")
        .mix(-3.4, -0.2, 0.2, 0.3)
        .pat("A", &["c:5 . . . c' . . . . . . . | . . . . . . Eb5' . D5' . C5:2 . . . . | f:5 . . . f' . . . . . . . | g:5 . . . Ab4' . G4' . F4:2 . ."])
        .human(10, 8)
        .pat("B", &["c:14 . . | a:14 . . | f:14 . . | g:14 . ."]);
    s.poly("Lament", "Square Voice")
        .mix(-3.5, 0.25, 0.4, 0.4)
        .pat("A", &["G4:8 Ab4:2~ G4:6~ | . . . . Eb4:4 D4:4~ C4:4~ | C5:8 Bb4:4~ Ab4:4~ | G4:6 F4:4~ D4:6~"]);
    s.sampler("Surface", "Vinyl Bed").mix(-12.0, 0.0, 0.0, 0.0).pat("A", &["C4:64"]);
    s.scene("Needle down", "-C-A--A");
    s.scene("Smoke", "AAA-A-A");
    s.scene("Alley", "BBAA--A");
    s.scene("Ember", "--B-BAA");
    s.scene("Last bus", "CCAA-AA");
    s.song(&[
        (Intro, "Needle down", 4),
        (Main, "Smoke", 8),
        (Main, "Alley", 8),
        (Breakdown, "Ember", 8),
        (Main, "Last bus", 8),
        (Outro, "Needle down", 4),
    ]);
    s
}
