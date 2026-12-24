# Tracker

The tracker shows the notes of a scene as text, one row per step. It is a view of the same
notes the step editor and the piano roll show. Nothing is converted, so switching views
cannot lose anything.

## Cells

```
C-4 02 64 R04 ...
|   |  |  |
|   |  |  commands (one or more columns)
|   |  velocity, 01 to 7F
|   track number; on drum tracks, the lane number
note
```

- `C-4` is MIDI note 60. The octave below 0 is written `C--`.
- Drum tracks show the first three letters of the lane name.
- `OFF` marks the row in which a note ends without another one starting.
- A pale note starts between two rows. Its exact position is kept.
- `*` in a command column means the note has more commands than there are columns.
- Numbers are hexadecimal, except that the row numbers can be switched to decimal.

A note's length is not a command: put the cursor where it should end and press `1`.

## Keys

| Key | Effect |
|---|---|
| Z S X D C V G B H N J M, and Q 2 W 3 E R 5 T 6 Y 7 U | Enter a note; the cursor moves on by *Advance* rows |
| 1 | End the note above at this row |
| 0 to 9, A to F | Type a value in a number column |
| A letter from the table, then two digits | Enter a command |
| Arrows, Home, End | Move |
| Shift + arrows | Select a block, also across tracks |
| Delete | Clear the field or the block |
| Ctrl/Cmd + C, X, V | Copy, cut and paste |

*Interpolate* fills the selected block with even steps between its first and last value.

## Commands

| Command | Meaning | Values |
|---|---|---|
| Pxx | Chance to play, in percent | 00 to 64 (100 %) |
| Rxx | Ratchet: hits within the note | 01 to 08 |
| Dxx | Play later, in ticks | 01 to 78 |
| Exx | Play earlier, in ticks | 01 to 78 |
| Uxx | Slide up by semitones until the note ends | 01 to 18 |
| Vxx | Slide down by semitones until the note ends | 01 to 18 |
| Gxx | Glide from the previous note | 01 on, 00 off |
| Axx | Accent | 01 on, 00 off |
| Sxx | Sample start offset (sampler tracks), position (granular tracks) | 00 to FF |
| Fxx | Filter cutoff, or tone on drums | 00 to FF |
| Qxx | Filter resonance | 00 to FF |
| Txx | Decay time | 00 to FF |
| Kxx | Tune | 00 to FF |
| Lxx | Track volume | 00 to FF |
| Mxx | Track pan; 80 is center | 00 to FF |
| Xxx, Yxx | Send A, send B | 00 to FF |
| \*xx | Any other locked control | 00 to FF |

A sixteenth note is 240 ticks (F0). The commands from S down are parameter locks: they
apply for the length of one note, whatever the knob or the automation says. 00 to FF
spans the control's whole range. Showing a finer value set with a knob does not round it;
only typing a new value does. `*` appears when a control without a letter was locked with
lock mode. Its value can be changed here, but the control is chosen with a knob.
