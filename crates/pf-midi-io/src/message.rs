/// The messages this program acts on or passes along.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Message {
    /// Status byte and data of a channel message; the second data byte is
    /// zero where there is none.
    Channel(u8, [u8; 2]),
    Position(u16),
    Clock,
    Start,
    Continue,
    Stop,
}

/// Finds messages in the bytes a driver delivers. Drivers are supposed to
/// hand over whole messages, but some pass on what is on the wire: several
/// at once, without repeated status bytes, or with clock in between.
#[derive(Default)]
pub struct Parser {
    status: u8,
    data: [u8; 2],
    n: usize,
}

fn data_bytes(status: u8) -> usize {
    match status {
        0xC0..=0xDF | 0xF1 | 0xF3 => 1,
        0x80..=0xEF | 0xF2 => 2,
        _ => 0,
    }
}

impl Parser {
    pub fn feed(&mut self, bytes: &[u8], mut each: impl FnMut(Message)) {
        for &b in bytes {
            match b {
                0xF8 => each(Message::Clock),
                0xFA => each(Message::Start),
                0xFB => each(Message::Continue),
                0xFC => each(Message::Stop),
                0xF9..=0xFF => {}
                0x80..=0xF7 => {
                    // System messages end running status; what follows a
                    // system exclusive start is skipped.
                    self.status = b;
                    self.n = 0;
                }
                _ => {
                    let need = data_bytes(self.status);
                    if need == 0 {
                        continue;
                    }
                    self.data[self.n] = b;
                    self.n += 1;
                    if self.n < need {
                        continue;
                    }
                    self.n = 0;
                    let [a, b] = self.data;
                    match self.status {
                        0xF2 => each(Message::Position(a as u16 | (b as u16) << 7)),
                        0xF0.. => {}
                        s => each(Message::Channel(s, [a, if need == 1 { 0 } else { b }])),
                    }
                    if self.status >= 0xF0 {
                        self.status = 0;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whatever_is_on_the_wire_is_understood() {
        use Message::*;
        let read = |b: &[u8]| {
            let (mut p, mut out) = (Parser::default(), vec![]);
            p.feed(b, |m| out.push(m));
            // In single bytes the result must be the same.
            let (mut p, mut one) = (Parser::default(), vec![]);
            b.iter().for_each(|b| p.feed(&[*b], |m| one.push(m)));
            assert_eq!(out, one);
            out
        };
        assert_eq!(read(&[0x90, 60, 100]), [Channel(0x90, [60, 100])]);
        assert_eq!(
            read(&[0x91, 60, 100, 62, 0xF8, 90, 0xD1, 5, 6, 0xF2, 1, 2, 9, 9]),
            [
                Channel(0x91, [60, 100]),
                Clock,
                Channel(0x91, [62, 90]),
                Channel(0xD1, [5, 0]),
                Channel(0xD1, [6, 0]),
                Position(257)
            ]
        );
        assert_eq!(
            read(&[0xF0, 1, 2, 0xFA, 3, 0xF7, 4, 0xFE, 0xFB, 0xFC, 0xB0, 1, 2]),
            [Start, Continue, Stop, Channel(0xB0, [1, 2])]
        );
        let mut rng = pf_model::Rng::new(1);
        for _ in 0..2_000 {
            read(&(0..40).map(|_| rng.next_u64() as u8).collect::<Vec<_>>());
        }
    }
}
