# Performing, exporting and MIDI

## The Perform tab

**F5** opens it. Everything you move there is heard at once and stays out of the project:

- **Save to project** makes the controls and mutes, as they stand, part of the project. This
  can be undone.
- **Reset** returns to what the project has.
- **Bypass** plays the project without any of these controls and keeps your moves for later.

While live changes exist, a *Live* light shows in the top bar. Opening another project
discards them.

| Control | What it does |
|---|---|
| Macros | Eight knobs. Each moves up to 16 other knobs on any track, return or the master. |
| XY pad | Two controls with one hand: any two of the macros, the filter and its resonance. Double-click returns it. |
| Filter | One knob over the whole mix: low-pass to the left, high-pass to the right, off in the middle. |
| Beat repeat | Hold a button to repeat the last 1/32 to whole bar in time. *Latch* or **F6** keeps it on. *Gate* shortens each repeat, *Fade* makes each quieter. |
| Mute and solo | Per track, without changing the project. |
| Output | Waveform or spectrum of what you hear. |

### Macros

Right-click any knob and choose *Macro*, or use *+ Destination*. The percentage beside a
destination says how far its knob moves at full macro, as a share of the knob's travel;
negative values turn it down. A macro adds to the knob instead of replacing it, so you can
still turn the knob itself. If several macros reach one knob, their amounts add up, and the
knob's range is the limit. A blue mark shows where macros currently put a knob.

A step lock or automation on the same control wins over the macro for as long as it lasts.

The demo and the starters come with four macros: *Open* raises the filters, *Space* and
*Echo* send more to reverb and delay, and *No lows* takes the bass out of drums and bass.

### Beat repeat

Repeats start on the grid of the project's tempo. The performance control works on the
whole mix, before the performance filter and the master channel. The metronome is not
repeated. It never appears in an export, because it is only a hand on a button.

*Beat repeat* is also an insert effect for one track or bus. There it can be locked and
automated like any other effect, and it is exported.

## Recording to a sample

*Edit > Record to sample* (**Ctrl+Shift+R**) records one pass of the selected track, or
everything heard in the scene, and adds a sampler track that plays the recording there. The
original tracks and patterns are not changed; they only step aside in that scene, and undo
brings them back. The recording is taken after the track's effects and fader. The master
channel, the performance filter and beat repeat are left out, because the sample will go
through them again.

## Exporting audio

**Ctrl+E** exports the whole song, some bars of it, or a scene, at 44.1, 48, 88.2 or
96 kHz, with 16, 24 or 32 bits and a tail of up to 30 seconds. 32-bit float files never
clip. No sound card is needed and nothing is played. A part of a song starts in silence:
sounds from before its first bar do not ring into it.

### Stems

One file per track you can hear, in a new folder named after the project. All files start
together and have the same length.

- A track's stem is taken **after** its effects, EQ, fader and pan.
- The returns (reverb and delay) are separate files, because all tracks share them.
- Tracks and returns added together are exactly what enters the master channel. They equal
  the finished mix only if the performance filter is off and the master channel does
  nothing. A compressor or limiter there reacts to the sum, so its effect cannot be divided
  among stems. *Also the finished mix* writes the mix beside them for comparison.
- A stem can be louder than full scale even if the mix is not. Pulsefern reports this;
  use 32-bit float to keep such a stem intact.

## MIDI files

This is about files. For keyboards, controllers and external equipment see [midi.md](midi.md).

### Export

*Notes (MIDI)* in the export window writes the song, one pass of a scene, or a pattern as a
standard MIDI file with one track per audible track.

Included: notes with velocity, exactly as they are played, with swing, timing offsets,
ratchets and arpeggios; tempo and tempo changes; time signature; major or minor key; and
section names. Drums use the General MIDI notes on channel 10.

Not included, and listed after the export: sounds, effects and mixer settings, step locks,
automation, slides, glides and accents. A note with a chance below 100 % is written or left
out as in the first pass. If the same key sounds twice at once, the first note is cut short,
because MIDI cannot express it. Without *Write swing into the notes* the notes stay on the
grid.

### Import

*Project > Import MIDI file* (**Ctrl+I**) opens a file as a new project or puts one of its
tracks into the current pattern. Notes keep their exact times.

- A new project gets a drum machine, bass or poly synthesizer for each track, chosen by
  channel and pitch. The song is cut into four-bar patterns (longer if there would be more
  than 256 scenes), and equal parts share a pattern.
- Tempo changes move to the nearest bar. Only the first time signature is used.
- Drum notes go to the lane with the same or the most similar General MIDI drum.
- Controllers, pitch bend and instrument choices are ignored. Notes held across a pattern's
  end are cut there. All of this is listed after the import.
- Files timed in film frames and files with several independent songs are refused.

## Command line

```sh
render_cli render --project song.pulsefern --output part.wav --from-bar 9 --bars 8 --bits 32
render_cli stems --project song.pulsefern --output folder --returns yes --mix yes
render_cli midi-export --project song.pulsefern --output song.mid
render_cli midi-import --input song.mid --output song.pulsefern
```

Projects made with `midi-import` have plain sounds instead of factory presets.
