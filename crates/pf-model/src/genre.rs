/// The genres that have a factory starter and a generation profile.
macro_rules! genres {
    ($($id:ident, $name:literal, $bpm:literal;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum Genre { $($id),* }
        impl Genre {
            pub const ALL: &'static [Genre] = &[$(Genre::$id),*];
            pub fn name(self) -> &'static str { match self { $(Genre::$id => $name),* } }
            pub fn bpm(self) -> f64 { match self { $(Genre::$id => $bpm),* } }
            pub fn from_name(s: &str) -> Option<Self> { Self::ALL.iter().copied().find(|g| g.name() == s) }
        }
    };
}
genres! {
    DetroitTechno, "Detroit techno", 132.0;
    AcidTechno, "Acid techno", 140.0;
    ChicagoHouse, "Chicago house", 125.0;
    DeepHouse, "Deep house", 122.0;
    Trance, "Trance", 138.0;
    ProgressiveHouse, "Progressive house", 124.0;
    Electro, "Electro", 128.0;
    DrumAndBass, "Drum and bass", 174.0;
    Jungle, "Jungle", 165.0;
    Dubstep, "Dubstep", 140.0;
    UkGarage, "UK garage", 140.0;
    Breakbeat, "Breakbeat", 135.0;
    Synthwave, "Synthwave", 110.0;
    Industrial, "Industrial / EBM", 135.0;
    MinimalTechno, "Minimal techno", 125.0;
    Idm, "IDM", 120.0;
    Ambient, "Ambient", 70.0;
    Downtempo, "Downtempo", 100.0;
    TripHop, "Trip-hop", 90.0;
    Hardcore, "Hardcore techno", 180.0;
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn twenty_unique_genres() {
        assert_eq!(Genre::ALL.len(), 20);
        for g in Genre::ALL {
            assert_eq!(Genre::from_name(g.name()), Some(*g));
        }
    }
}
