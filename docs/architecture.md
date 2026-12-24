# Architecture

```
pulsefern (window, binary)          render_cli (headless)
        |                                  |
      pf-ui -- pf-gen, pf-content          |
        |  \                               |
        |   pf-project, pf-export (files) -+
   pf-audio-io, pf-midi-io (devices)       |
        |                                  |
        +---------- pf-engine -------------+
                   /    |    \
     pf-instruments  pf-dsp  pf-sequencer
                        \    |
                         pf-model
```

| Crate | Purpose |
|---|---|
| pf-model | The project: tracks, patterns, notes, locks, scenes, song. Limits and validation. No UI, device or file code. |
| pf-sequencer | Compiles a project into an immutable snapshot and walks it with an integer sample clock. |
| pf-dsp | Oscillators, filters, envelopes and effects. |
| pf-instruments | Drum machine, the synthesizers, sampler and modulation matrix. See [sound.md](sound.md). |
| pf-engine | Mixer graph, live synchronisation, offline renderer, telemetry. |
| pf-audio-io | Output devices, callback statistics, silent fallback clock. |
| pf-midi-io | MIDI ports, sorting of received messages, the sending thread. See [midi.md](midi.md). |
| pf-project | Packages, autosave, imports, WAV and MIDI files. See [project-format.md](project-format.md). |
| pf-export | Writes a mix or stems, for the window and the command line alike. |
| pf-gen | Generation and mutation. See [generation.md](generation.md). |
| pf-content | Factory presets, synthesized samples, genre starters. |
| pf-ui | The editor, on egui. |
| pf-rtcheck | Counts heap use inside the audio callback. |

## One project, one engine

All editors read and change the same `Project`. The step editor, piano roll and tracker
have no data of their own. Undo keeps whole snapshots; tracks and patterns are shared
between snapshots, so a step costs little memory.

The same `Engine` runs in the audio callback and in the offline renderer. It always works
in 32-frame quanta. The device's buffer size changes neither event times nor sound, which
test T02 checks for 127, 128, 256 and 512 frames.

## Time

Musical time is counted in ticks, 960 per quarter note. The sequencer converts ticks to
samples with integer arithmetic from the last tempo change, so rounding never adds up.
Every event carries its exact offset inside the block. Note-offs come before note-ons at
the same sample.

A parameter's value is chosen in this order: the note's lock, then automation, then the
knob with the macros added. The routes of the modulation matrix then move that value.

## Performance controls

Macros, the global filter and mutes are ordinary project data. What is being played on top
is kept beside the project in `Live`, and `Live::apply` yields the project as it should
sound. That is what the engine receives, so live playing, undo, saving and rendering share
one path and macros cost nothing in the callback.

The whole mix runs through beat repeat, then the global filter, then the metronome is added,
then comes the master channel. The limiter is therefore always last.

The oscilloscope reads the last 8,192 output frames. The callback stores them, thinned to at
most 48 kHz, only while the display is visible. The Fourier transform runs in the window.

## Sidechains

An effect can listen to another track. The engine keeps the last 32-frame quantum of every
track, taken before mute and fader, and hands it to the effect in the next quantum. This
constant delay of 0.7 ms makes the result independent of the order of the tracks.

## Threads

- **Window thread.** Edits the project. After each frame, `Syncer::sync` compares it with
  what the engine has and sends only the differences.
- **Audio callback.** Takes commands from a bounded queue and renders. Old snapshots,
  effects and samples go back through a second queue and are freed on the window thread.
- **MIDI drivers' threads.** Turn received bytes into messages with a time and put them into
  the engine's queue, or into the window's if the control is mapped.
- **MIDI devices.** Looks for ports once a second, opens and closes them.
- **MIDI out.** Takes messages with their output frame from the engine and sends each when
  that frame is due.
- **Workers.** Autosave, sample import, device scan, export and recording to a sample.

If the command queue is full, `Syncer` keeps the change and tries again on the next frame.
Meters and positions travel through atomics and may be overwritten.

## MIDI timing

The engine knows nothing of devices. Each callback says at which time its first frame is due
and how long it is. The sending thread fits an even line through these times, because
callbacks come unevenly but the sound card's clock is even, and sends a message one buffer
after its frame was computed: when it is heard.

Received messages carry their arrival time, which the engine converts into a frame. Notes
played by hand start with the next callback. Clock pulses go through a second-order loop that
estimates the time of the latest pulse and their distance; its bandwidth falls from 4 to
0.7 Hz within two beats. The sequencer then plays slightly faster or slower to meet that line,
advanced by the output buffer. The project's own tempo is not changed.

What is sounding on external equipment is kept in a table, and the outgoing queue has room
reserved for the end of every note in it. The sending thread keeps a second table per device,
so notes also end when an engine is replaced.

## Rules in the callback

No heap use, locks, file access, logging or unbounded loops. Voices, event lists and
scratch buffers have a fixed size. When voices run out, the quietest releasing voice is
reused with a short fade. Filters and feedback paths replace non-finite values and count
them.

`pf-rtcheck` verifies the heap rule. It is the application's global allocator and counts
each allocation, reallocation and release inside the callback. The tests and the live
soak require a count of zero.

## Unsafe code

There is one first-party `unsafe` block group: the `GlobalAlloc` implementation in
[`pf-rtcheck`](../crates/pf-rtcheck/src/lib.rs). It forwards every call unchanged to the
system allocator. Its bookkeeping uses a const-initialised thread-local `Cell` and an
atomic counter, neither of which allocates. Dependencies such as cpal, winit and wgpu
contain their own unsafe code.

## Untrusted files

Projects, presets, patterns, samples and MIDI files are treated as hostile input. Sizes, counts,
compression ratios and names are limited before anything is allocated, and paths outside
the package are refused. Loading never runs anything from a file.
