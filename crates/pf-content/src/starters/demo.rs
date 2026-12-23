use super::prelude::*;

/// Em9, Cmaj9, Gadd9, Dadd9: a melodic half-house, half-garage piece that
/// touches every instrument type.
pub fn demo() -> Score {
    let mut s = Score::new("Fernlight", "", 122.0, "E", Scale::Minor, 555);
    s.p.notes = "The first scene is the full groove; launch the others to take it apart, or play the song.".into();
    s.chords("e=G3,B3,D4,F#4 c=G3,B3,D4,E4 g=G3,A3,B3,D4 d=F#3,A3,D4,E4");
    let chords = "e c g d";
    s.master(3.9);
    s.ret(0, &[("size", 0.75), ("decay", 2.8), ("low_cut", 220.0)]);
    s.ret(1, &[("feedback", 0.5), ("tone", 4200.0)]);
    s.drums("Drums", "Jack Works")
        .mix(-5.4, 0.0, 0.05, 0.0)
        .eq(0.0, 0.0, 3.0)
        .pat(
            "A",
            &[
                "K x... x... x... x... | x... x... x... x... | x... x... x... x... | x... x... x..x ..x.",
                "C .... x... .... x...",
                "O ..x. ..x. ..x. ..x.",
                "H xgog xgog xgog xgo2",
                "R ...o ..o. .... .o.. | ...o .... .o.. o...",
                "Y x... .... .... .... | .... .... .... .... | .... .... .... .... | .... .... .... ....",
            ],
        )
        .pat("B", &["H ..o. ..o. ..o. .go.", "A gogo gogo gogo gogo", "R ...o ..o. .... .o.. | ...o .... .o.. o..."])
        .pat(
            "C",
            &[
                "K x... ...x ..x. .... | x..x .... ..x. ....",
                "S .... X... .... X..g | .... X..g .g.. X...",
                "H x.xg x.xg x.xg x.x3",
                "B ...o .... ..o. .... | .... .o.. .... ....",
            ],
        )
        .pat(
            "D",
            &[
                "K x... x... x... x... | x... x... x... x... | x... x... x... x... | x... x... .... ....",
                "S x... x... x... x... | x... x... x... x... | x.x. x.x. x.x. x.x. | xxxx xxxx 2222 ....",
                "H ..x. ..x. ..x. ..x.",
            ],
        )
        .lock(
            lane(S, drum::LEVEL),
            -20.0,
            -4.0,
            "0... 1... 1... 2... | 2... 3... 3... 4... | 4.4. 5.5. 6.6. 7.7. | 7788 8899 9999 ....",
        );
    s.sampler("Break", "Kiln Chops")
        .mix(-12.9, 0.0, 0.05, 0.0)
        .pat("A", &["0:4 4:3 7 8:2 10:2 12:4 | 16:4 20:2 22:2 8:2 25:2 28:4"])
        .pat("B", &["0:3 3 4:2 7:2 10:2 25:2 12*2:2 14:2 | 0:2 22:2 4r:2 4:2 8:2 27:2 28*3:4"]);
    s.bass("Bass", "Rubber Line")
        .mix(-5.5, 0.0, 0.0, 0.0)
        .pat(
            "A",
            &["E1! . . E1' . . E2 . . D2' . B1 . . E1' . | C2! . . C2' . . G1 . . C2' . B1 . . G1' . \
               | G1! . . G1' . . G2 . . D2' . B1 . . G1' . | D2! . . D2' . . A1 . . D2' . F#2~ . . D1' ."],
        )
        .pat("B", &[&spread("E1:14 C2:14 G1:14 D2:14", "* . .")]);
    s.poly("Chords", "Motor Stab")
        .mix(-9.4, -0.1, 0.18, 0.3)
        .pat("A", &[&spread(chords, "*! . . * . . * . . . *' . . * . .")])
        .auto(inst(synth::CUTOFF), &[(0, 600.0), (48, 1800.0), (63, 800.0)])
        .pat("B", &[&spread(chords, ". . . *' . . *' . . . . . . . . .")]);
    s.poly("Pad", "Slow Horizon")
        .mix(-14.3, 0.0, 0.3, 0.0)
        .pat("A", &[&spread(chords, "*:16")])
        .auto(inst(synth::CUTOFF), &[(0, 600.0), (56, 2200.0), (63, 900.0)]);
    s.poly("Arp", "Crystal Arp")
        .mix(-12.2, 0.3, 0.2, 0.3)
        .arp(ArpMode::UpDown, STEP, 2, 55)
        .pat("A", &[&spread(chords, "*:16")]);
    s.poly("Lead", "Night Lead")
        .mix(-3.5, 0.0, 0.3, 0.35)
        .pat(
            "A",
            &["B4:3 E5:3 F#5:2~ G5:4 F#5:4 | E5:6 D5:2~ B4:4 . . . . | B4:3 D5:3 G5:2~ F#5:4 D5:4 | E5:10~ . . F#5:2 D5:2 \
               | B4:3 E5:3 F#5:2~ G5:4 B5:4 | A5:3 G5:3 E5:2~ G5:4 . . . . | F#5:3 G5:3 D5:2~ B4:4 D5:4 | E5:6 F#5:6~ . . . ."],
        );
    s.scene("Fernlight", "AAAAAAA");
    s.scene("Undergrowth", "B--BA--");
    s.scene("Clearing", "B-B-A-A");
    s.scene("Night walk", "CBAB-A-");
    s.scene("Rising sap", "D--AAA-");
    s.song(&[
        (Intro, "Undergrowth", 8),
        (Main, "Night walk", 12),
        (Breakdown, "Clearing", 8),
        (Build, "Rising sap", 4),
        (Drop, "Fernlight", 16),
        (Outro, "Undergrowth", 4),
    ]);
    s
}
