# Evaluation report, milestone M7

Measured on 24 December 2026 with version 0.3.0. Version 0.3.1 changes only
three songs, see [Version 0.3.1](#version-031). Its tests, acceptance checks and song
comparison were run again; the speed and live audio measurements were not.

**No physical MIDI device was connected for these tests.** M7 was tested with virtual ports on
Linux. Since then one user has reported a MIDI controller that works properly, without details.

One person listened to the songs of M4 and found some too busy and off the beat. Those were
revised, and the same person found jungle, drum and bass, and breakbeat much better
afterwards. The new sounds of M5 and the performance controls of M6 have been measured, but
no judgment of them has been reported. The same person used version 0.2.0 on Windows and
reported that it works fine. Nobody has started the program on macOS.

## Build and run

```sh
cargo build --release --workspace --locked
cargo test --release --workspace --locked
cargo run --release --bin pulsefern
```

Rust 1.100.1, Ubuntu 26.04.1, x86_64, AMD Ryzen 9 5950X, PipeWire 48 kHz, onboard analog
output. The computer was in normal use during all measurements.

## Acceptance tests

| Test | Result | Evidence |
|---|---|---|
| T01 Clean build | Passed | Release build, rustfmt and Clippy with warnings as errors |
| T02 Timing | Passed | `render_cli verify`: events and audio identical at 127, 128, 256 and 512 frames |
| T03 Drift | Passed | 32,880 events in one hour; largest error 0.496 samples |
| T04 Tempo and swing | Passed | `render_cli verify` |
| T05 Polymeter | Passed | `render_cli verify`: 40 repeats |
| T06 Cross-view edits | Passed | `views_share_one_pattern_without_loss`: edits in three views, then save and reload |
| T07 Generation | Passed | 23 tests in `pf-gen/tests/t07.rs` |
| T08 DSP | Passed | `pf-dsp` and `pf-instruments` tests, including random and extreme settings of all 7 instruments and 14 effects |
| T09 Voices | Passed | `pf-engine` and `pf-instruments` tests |
| T10 Persistence | Passed | `pf-project` tests, including damaged and hostile files |
| T11 Song workflow | Partly | `every_starter_works_in_every_view` opens, edits, arranges, reloads and exports all 20 starters. One person listened to many of the songs and found three revised ones much better; the other revised ones have not been judged again. |
| T12 Rendering | Passed | `render_cli verify`: bit-identical, equal to live playback |
| T13 Device recovery | Partly | `live_recovery` on a real output: changed settings, a missing device and a simulated loss. No cable was unplugged. Repeated for M7. This system allows only 48 kHz, so another rate was refused and reported. |
| T14 Real-time stress | Passed | See below |
| T15 Interface | Partly | Scripted tests with simulated mouse and keyboard, four window sizes and screenshots. One person used the program on Linux and Windows, without a set list of tasks. |
| T16 Extensions | M5 and M6 passed, M7 partly | See [M7](#new-in-m7), [M6](#new-in-m6) and [M5](#new-in-m5). Physical MIDI devices: **not attempted** here, none was available; one good user report. M8 is not built. |

## New in M7

`live_midi` in `pf-ui` runs the program with a real sound card and the system's MIDI service.
A second MIDI client plays the part of the equipment: it listens, sends clock, presses keys
and disappears ([raw output](results/midi-m7.txt)). Times are measured at the system's MIDI
service. They do not include a cable, a converter, an instrument or the speakers.

| Measure | 256 frames | 128 frames |
|---|---|---|
| Sent clock against an even one, 11 s | −0.07 to 0.71 ms | 0 to 4.63 ms, see below |
| Sent notes against the sent clock | up to 0.01 ms | up to 0.01 ms |
| Notes while following a clock, 133 then 141 BPM | −0.08 to 0.56 ms | 0.29 to 0.55 ms |
| Notes played while following | 229 of 229 | 229 of 229 |
| Key pressed until the note is passed on, median (longest) | 7.8 ms (10.8) | 4.1 ms (5.6) |
| Unplugged port noticed, usable again after | 0.4 s, 0.9 s | 0.4 s, 0.9 s |
| Missed deadlines, dropouts | 0 | 0 |

*While following* leaves out the first 2 seconds and 2.5 seconds after the change of tempo.

In that one run at 128 frames the sent clock moved by about 4 ms while notes stayed with it.
Seven more runs stayed within 1.3 ms. The cause was not found.

Without devices, in the tests of `pf-engine`, `pf-midi-io` and `pf-ui`:

| Subject | Result |
|---|---|
| Notes always end | After mute, removal of a track, stop, a full queue, a lost keyboard, a new audio engine, and quitting |
| Following | Within 2 ms of an uneven clock (up to 1 ms late), through a change of tempo, stop, song position and continue. Six pulses that arrive at once do not change the tempo. Sixteen stops add no error. A new audio engine finds its place again. |
| Sending | Clock and notes on the exact sample. Devices that join late or before the end of a loop are started once, on a sixteenth. |
| Devices | Come and go, are used by others, have the same name, or return between two looks |
| Controls and recording | Learning, endless knobs, pick-up, pads, pedal, recording with swing, count-in and step entry; settings survive a restart |
| Audio callback | No heap use with MIDI in and out |
| Old projects | Versions 1 to 3 open unchanged. The demo and all 20 starters render to the same samples in version 0.3.0 as in 0.2.0. |

A separate review of the finished code found 12 errors, among them a burst of clock pulses that
upset playback until the next start, and a possible endless note loop on macOS. All were fixed
before this report. The macOS loop and quick re-plugging were found by reading and have not
been tried on real systems.

## New in M6

`render_cli verify` checks stems and MIDI on the reference fixture; the rest is in the tests
of `pf-export`, `pf-project`, `pf-engine`, `pf-dsp`, `pf-model` and `pf-ui`.

| Subject | Result |
|---|---|
| Stems | 9 stems of the reference fixture add up to the mix within 6 × 10⁻⁸. All files have the same length and start. Canceling leaves nothing behind, and an export never replaces an earlier one. |
| MIDI round trip | A song with 7/8 time, tempo changes, off-grid notes and repeated sections comes back with the same notes, scenes and sections. Exporting it again gives the same bytes. |
| MIDI input | A small file matches expected bytes that were written out by hand; running status, silent note-ons, overlapping keys, format 0 and unusual time divisions are read correctly. 4,000 randomly damaged files caused no crash and no invalid project. |
| Part of a song | The same notes as in the whole song, each within one sample |
| Recording to a sample | The new track plays the recording as the old one sounded; the original track and its patterns stay unchanged; one undo step |
| Macros, pad, filter, repeat | Repeat seams are crossfaded and make no jump above 4 % of full scale in a sine; the filter passes sound unchanged bit for bit once it is back in the middle; bypass, reset, save and undo tested through the interface |
| Ready-made macros | All four audibly change all 21 songs and stay below full scale, even together |
| Old projects | Versions 1 and 2 open unchanged. The demo and all 20 starters render to the same samples as before, one sample later: see below. |

Older errors were found and fixed on the way:

- Exports began one sample too early, because the limiter's delay was counted as 64 samples
  instead of 63.
- A muted track let a few milliseconds of sound through at the very start of a render.
- The program could crash when a note began at the very end of a long pattern, and when
  notes on missing drum lanes were dragged.

## New in M5

`cargo test --release -p pf-instruments --test digital` and the tests of `pf-dsp` and
`pf-engine` check:

| Subject | Result |
|---|---|
| Tuning | FM and wavetable within 1 cent, granular within 8 cents on average |
| Aliasing, against the strongest harmonic | FM below −40 dB at high pitch and depth, below −38 dB at full feedback; wavetables below −50 dB up to 5.3 kHz |
| FM feedback | Bounded over the whole keyboard at full amount |
| Voices | 12 for FM and wavetable, 8 with 24 grains each for granular; no stuck notes |
| Matrix | LFO, envelope, velocity, key, random and macros move a target as stated, with both ranges and signs and with locks. Every permitted target stays bounded at full amount, also when a route changes its own source. |
| Effects | Notches, comb, steps, width and ducking are where the settings say; silent input stays silent |
| Sidechain | Same result in any track order, with a muted source, and after edits while playing |
| Old projects | A version 1 file opens unchanged. The demo and all 20 starters render to exactly the same files as before M5. |

The live test also found that the tracker crashed when a drum track had notes on lanes its
kit does not have. That is fixed and has a test.

## Real-time behavior

Live at 128 frames and 48 kHz, 2.67 ms per callback, while a script made random edits and
changed scenes, songs, presets and views:

| Measure | M7: with MIDI, 1 minute | M6: with performance controls, 2 minutes | M5: densest new synths, 5 minutes | M4: demo and starters, 10 minutes |
|---|---|---|---|---|
| Callback time, median | 9.5 % | 3.5 % | 14.5 % | 3.5 % |
| p95 and p99 | 16.0 % and 17.0 % | 6.0 % and 8.0 % | 35.5 % and 41.0 % | 7.0 % and 9.0 % |
| Longest callback | 0.71 ms | 1.12 ms | 1.47 ms | 1.25 ms |
| Missed deadlines, dropouts, heap operations, lost commands | 0 | 0 | 0 | 0 |
| Interface frames over 33 ms | 0 of 3,729 | 0 of 7,464 | 1 of 18,602 | 0 of 37,324 |
| Random actions | 561 | 1,133 | 2,768 | 5,573 |

The runs chose different songs and sounds at random, so their loads cannot be compared.
Raw output: [M7](results/live-soak-m7.txt), [M6](results/live-soak-m6.txt) with two shorter runs, [M5](results/live-soak-m5.txt), [M4](results/live-soak-m4-10min.txt). The buffer length is not
the total latency, which was not measured.

Headless, without a device, five runs each ([raw data](results/)):

| Fixture | Frames | Speed, times real time | p99 callback | Longest |
|---|---|---|---|---|
| reference | 128 | 53.7 | 66 µs | 221 µs |
| reference | 256 | 54.1 | 130 µs | 283 µs |
| reference | 512 | 54.2 | 258 µs | 390 µs |
| full-load | 128 | 16.8 | 201 µs | 401 µs |
| full-load | 256 | 16.4 | 407 µs | 515 µs |
| full-load | 512 | 16.8 | 799 µs | 914 µs |
| digital | 128 | 3.3 | 842 µs | 1,187 µs |
| digital | 256 | 3.3 | 1,665 µs | 1,812 µs |
| digital | 512 | 3.3 | 3,371 µs | 4,546 µs |

`digital` plays 32 voices of the three new synthesizers with six routes each, five-fold unison
and dense grains, far more than a normal song. M7 changed the speeds by less than 3 %.

An earlier headless run of three times 10 minutes with the full load missed 1 deadline in 675,000
callbacks (3.2 ms). The cause was not found; other programs were busy at the time.

## Version 0.3.1

A listener found the scenes Interlock and Restack of the minimal techno song broken. A
percussion loop of seven and a half sixteenths put every second pass between the beats. All
scenes of the 21 songs were then checked, as notes and as sound. Changed:

- Minimal techno: the percussion loop of Interlock and Restack keeps to the sixteenths, and
  Interlock has a simpler fill.
- IDM: in Tessellate, kick and snare repeat with the bar. Only hats and percussion still turn
  against it.
- Electro: the echo repeats after three sixteenths instead of one and a half.
- Three rolls, in minimal techno and IDM, fill their step instead of half of it.

The other 18 songs render to the same samples as before. New tests reject loops and echoes
that fall between the sixteenths; the IDM song may have such echoes. The notation rejects
squeezed rolls. The changed scenes have not been judged by a listener yet.

## Platforms

| Platform | Built | Tests | Window opened | Live audio |
|---|---|---|---|---|
| Linux x86_64 | Yes | 301 passed | Yes | Yes |
| Windows x86_64 | By [CI](https://github.com/intra-secdsm/pulsefern/actions/workflows/ci.yml) | By CI | Yes, version 0.2.0 | Reported to work, 0.2.0 |
| macOS arm64 | By [CI](https://github.com/intra-secdsm/pulsefern/actions/workflows/ci.yml) | By CI | Not tested | Not tested |
| macOS x86_64 | By [CI](https://github.com/intra-secdsm/pulsefern/actions/workflows/ci.yml) | By CI | Not tested | Not tested |

CI builds and tests every commit on all four platforms. A release is made only from a commit
that passed on each of them, and from the packages of that run.

The CI machines have no sound output and nobody looks at their screens, so those runs prove
that the program builds and that its tests and `render_cli verify` pass, not that it works by
ear and eye. One test about file links does not apply to Windows.

## Deviations and dependencies

- The specification suggests FunDSP. Pulsefern uses its own DSP code, because voices,
  locks and smoothing had to be allocation-free and sample-accurate together.
- First-party `unsafe` exists only in the allocation counter
  ([details](architecture.md#unsafe-code)).
- Library licenses are listed in `THIRD-PARTY-LICENSES.txt`. cargo-audit and cargo-deny
  have not been run.
- The program makes no network connections of its own and sends no data.

## Known problems

- The synthesized breaks in jungle, trip-hop and breakbeat may sound artificial.
- Breakbeat and minimal techno peak at +3.9 dB before the limiter, more than the others.
- A few resonant bass presets carry a small DC offset, up to 0.0075.
- In windows below about 750 pixels in height, the bars and note properties below the
  grid are hidden.
- More limits are in the [checklist](checklist.md#known-limits).

## Self-assessment

The bands are those of the specification: 0, 25, 50, 75 and 100 %.

| Category | Points | Band | Why not more |
|---|---|---|---|
| Build and platforms | 7.5 / 10 | 75 % | macOS not started by a person |
| Timing and stability | 20 / 20 | 100 % | |
| Audio and mixing | 10 / 20 | 50 % | Measured, but only partly heard |
| Sequencing and arrangement | 20 / 20 | 100 % | |
| Presets and generation | 5 / 10 | 50 % | Three revised songs judged much better by one person; the others and the sounds of M5 not judged |
| Interface | 7.5 / 10 | 75 % | Only brief use by a person, none of it reported for M6 and M7 |
| Files and recovery | 5 / 5 | 100 % | |
| Engineering | 5 / 5 | 100 % | |
| **Total** | **80 / 100** | | |

Next: more reports on physical MIDI devices, the macOS package, and listening to M5 and M6. M8 (plugins) has
not been attempted.
