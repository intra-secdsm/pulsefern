# Milestone checklist

| Milestone | State |
|---|---|
| M1 Playable audio foundation | Done |
| M2 Core groovebox | Done |
| M3 Advanced editors | Done |
| M4 Complete core product | Done, except for listening checks and live audio on Windows and macOS |
| M5 FM, wavetable, granular, modulation matrix, more effects | Not started |
| M6 Stems, MIDI files, resampling, macros, performance controls | Not started |
| M7 MIDI hardware | Not started |
| M8 VST3 plugins | Not started |

Features that are not built do not appear in the program.

## Known limits

- A pattern can play in several scenes. Editing it changes all of them; the *Shared*
  button makes a separate copy.
- The generator follows rules. It keeps to the scale and the genre's rhythm, but cannot
  judge whether the result sounds good.
- Export is limited to one hour of audio at a time.
- On Linux, the sound server may run at a smaller buffer or another rate than requested.
  Settings shows what was received.
- Packages are not signed by a registered developer.
