# Milestone checklist

| Milestone | State |
|---|---|
| M1 Playable audio foundation | Done |
| M2 Core groovebox | Done |
| M3 Advanced editors | Done |
| M4 Complete core product | Done, except for live audio on macOS |
| M5 FM, wavetable, granular, modulation matrix, more effects | Done, except for a listening check of the new sounds |
| M6 Stems, MIDI files, resampling, macros, performance controls | Done, except for a listening check |
| M7 MIDI hardware | Built and tested with virtual ports on Linux; one user report of a controller that works |
| M8 VST3 plugins | Not started |

Features that are not built do not appear in the program.

## Known limits

- A pattern can play in several scenes. Editing it changes all of them; the *Shared*
  button makes a separate copy.
- The generator follows rules. It keeps to the scale and the genre's rhythm, but cannot
  judge whether the result sounds good.
- None of the starters uses the FM, wavetable or granular synthesizer yet.
- Grains and samples played far above their original pitch can alias, because recordings
  are not filtered before they are sped up.
- FM modulation depth is reduced for high notes, so that they do not alias.
- One exported mix can last two hours at 48 kHz, or one at 96 kHz. Stems are limited only by
  the 4 GB that a WAV file can hold.
- Stems equal the mix only up to the master channel. See [Stems](performance.md#stems).
- MIDI files hold notes, tempo and structure, but no sounds, locks or automation. Every
  export and import lists what was left out.
- MIDI was tested only with virtual ports on Linux. One user reported a controller that works
  properly, without naming the device or system. Nothing is known about external synthesizers
  and clock from other equipment.
- MIDI outputs carry notes, pitch bend, controllers and clock. Locks and automation are not
  sent, and MPE and system exclusive messages are not used.
- A MIDI device that is unplugged and back within a second may be missed on Windows and macOS.
  Switching its input off and on opens it again.
- On Linux, the sound server may run at a smaller buffer or another rate than requested.
  Settings shows what was received.
- Packages are not signed by a registered developer.
