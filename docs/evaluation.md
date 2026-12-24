# Evaluation report, milestone M6

Measured on 23 December 2026 with version 0.2.0.

**Nobody has listened to the performance controls of M6 yet, nor to the FM, wavetable and
granular sounds of M5.** They were measured, not judged. One person listened to the
songs of M4 and found several of them good, but some too busy and off the beat. Those were
thinned out and moved back onto the beat; the new versions have not been judged. Live audio
has been tested on Linux only.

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
| T11 Song workflow | Partly | `every_starter_works_in_every_view` opens, edits, arranges, reloads and exports all 20 starters. The listening check is missing. |
| T12 Rendering | Passed | `render_cli verify`: bit-identical, equal to live playback |
| T13 Device recovery | Partly | `live_recovery` on a real output: changed settings, a missing device and a simulated loss. No cable was unplugged. Repeated for M6. This system allows only 48 kHz, so another rate was refused and reported. |
| T14 Real-time stress | Passed | See below |
| T15 Interface | Partly | 29 scripted tests with simulated mouse and keyboard, four window sizes and screenshots. One person used the M4 program on Linux to listen through the songs. |
| T16 Extensions | M5 and M6 passed | See [M6](#new-in-m6) and [M5](#new-in-m5). M7 and M8 are not built. |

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

| Measure | M6: with performance controls, 2 minutes | M5: densest new synths, 5 minutes | M4: demo and starters, 10 minutes |
|---|---|---|---|
| Callback time, median | 3.5 % | 14.5 % | 3.5 % |
| p95 and p99 | 6.0 % and 8.0 % | 35.5 % and 41.0 % | 7.0 % and 9.0 % |
| Longest callback | 1.12 ms | 1.47 ms | 1.25 ms |
| Missed deadlines, dropouts, heap operations, lost commands | 0 | 0 | 0 |
| Interface frames over 33 ms | 0 of 7,464 | 1 of 18,602 | 0 of 37,324 |
| Random actions | 1,133 | 2,768 | 5,573 |

Raw output: [M6](results/live-soak-m6.txt) with two shorter runs, [M5](results/live-soak-m5.txt), [M4](results/live-soak-m4-10min.txt). The buffer length is not
the total latency, which was not measured.

Headless, without a device, five runs each ([raw data](results/)):

| Fixture | Frames | Speed, times real time | p99 callback | Longest |
|---|---|---|---|---|
| reference | 128 | 53.7 | 66 µs | 133 µs |
| reference | 256 | 53.9 | 130 µs | 204 µs |
| reference | 512 | 54.0 | 258 µs | 290 µs |
| full-load | 128 | 16.7 | 202 µs | 375 µs |
| full-load | 256 | 16.8 | 400 µs | 514 µs |
| full-load | 512 | 16.7 | 799 µs | 890 µs |
| digital | 128 | 3.3 | 842 µs | 1,198 µs |
| digital | 256 | 3.4 | 1,653 µs | 2,312 µs |
| digital | 512 | 3.4 | 3,337 µs | 3,674 µs |

`digital` plays 32 voices of the three new synthesizers with six routes each, five-fold unison
and dense grains, far more than a normal song. M6 changed these figures by less than 3 %.

An earlier headless run of three times 10 minutes with the full load missed 1 deadline in 675,000
callbacks (3.2 ms). The cause was not found; other programs were busy at the time.

## Platforms

| Platform | Built | Tests | Window opened | Live audio |
|---|---|---|---|---|
| Linux x86_64 | Yes | 263 passed | Yes | Yes |
| Windows x86_64 | By [CI](https://github.com/intra-secdsm/pulsefern/actions/workflows/ci.yml) | By CI | Not tested | Not tested |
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
| Build and platforms | 7.5 / 10 | 75 % | Windows and macOS not started by a person |
| Timing and stability | 20 / 20 | 100 % | |
| Audio and mixing | 10 / 20 | 50 % | Measured, but only partly heard |
| Sequencing and arrangement | 20 / 20 | 100 % | |
| Presets and generation | 5 / 10 | 50 % | Songs were revised after criticism and not judged again; sounds of M5 not heard |
| Interface | 7.5 / 10 | 75 % | Only brief use by a person, none of it with M6 |
| Files and recovery | 5 / 5 | 100 % | |
| Engineering | 5 / 5 | 100 % | |
| **Total** | **80 / 100** | | |

Next: listening to M5 and M6, and trying the Windows and macOS packages. M7 (MIDI hardware)
and M8 (plugins) have not been attempted.
