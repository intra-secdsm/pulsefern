# Evaluation report, milestone M5

Measured on 23 December 2026 with version 0.1.0.

**Nobody has listened to the FM, wavetable and granular sounds yet.** One person listened to the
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
| T08 DSP | Passed | `pf-dsp` and `pf-instruments` tests, including random and extreme settings of all 7 instruments and 13 effects |
| T09 Voices | Passed | `pf-engine` and `pf-instruments` tests |
| T10 Persistence | Passed | `pf-project` tests, including damaged and hostile files |
| T11 Song workflow | Partly | `every_starter_works_in_every_view` opens, edits, arranges, reloads and exports all 20 starters. The listening check is missing. |
| T12 Rendering | Passed | `render_cli verify`: bit-identical, equal to live playback |
| T13 Device recovery | Partly | `live_recovery` on a real output: changed settings, a missing device and a simulated loss. No cable was unplugged. This system allows only 48 kHz, so another rate was refused and reported. |
| T14 Real-time stress | Passed | See below |
| T15 Interface | Partly | 26 scripted tests with simulated mouse and keyboard, four window sizes and screenshots. One person used the M4 program on Linux to listen through the songs. |
| T16 Extensions | M5 part passed | See [below](#new-in-m5). M6 to M8 are not built. |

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

| Measure | M5: densest new synths, 5 minutes | M5: demo and starters, 1 minute | M4: demo and starters, 10 minutes |
|---|---|---|---|
| Callback time, median | 14.5 % | 4.0 % | 3.5 % |
| p95 and p99 | 35.5 % and 41.0 % | 7.5 % and 8.5 % | 7.0 % and 9.0 % |
| Longest callback | 1.47 ms | 0.44 ms | 1.25 ms |
| Missed deadlines, dropouts, heap operations, lost commands | 0 | 0 | 0 |
| Interface frames over 33 ms | 1 of 18,602 | 0 of 3,733 | 0 of 37,324 |
| Random actions | 2,768 | 568 | 5,573 |

Raw output: [M5](results/live-soak-m5.txt), [M4](results/live-soak-m4-10min.txt). The buffer length is not
the total latency, which was not measured.

Headless, without a device, five runs each ([raw data](results/)):

| Fixture | Frames | Speed, times real time | p99 callback | Longest |
|---|---|---|---|---|
| reference | 128 | 54.6 | 65 µs | 245 µs |
| reference | 256 | 54.4 | 130 µs | 271 µs |
| reference | 512 | 54.6 | 255 µs | 282 µs |
| full-load | 128 | 16.7 | 203 µs | 344 µs |
| full-load | 256 | 16.7 | 407 µs | 508 µs |
| full-load | 512 | 16.8 | 804 µs | 1,044 µs |
| digital | 128 | 3.4 | 831 µs | 1,039 µs |
| digital | 256 | 3.4 | 1,676 µs | 2,337 µs |
| digital | 512 | 3.4 | 3,362 µs | 3,896 µs |

`digital` plays 32 voices of the three new synthesizers with six routes each, five-fold unison
and dense grains, far more than a normal song. The two older fixtures became about 4 % slower
with M5.

An earlier headless run of three times 10 minutes with the full load missed 1 deadline in 675,000
callbacks (3.2 ms). The cause was not found; other programs were busy at the time.

## Platforms

| Platform | Built | Tests | Window opened | Live audio |
|---|---|---|---|---|
| Linux x86_64 | Yes | 209 passed | Yes | Yes |
| Windows x86_64 | Yes, [CI](https://github.com/intra-secdsm/pulsefern/actions/runs/51468499857) | 170 passed, [CI](https://github.com/intra-secdsm/pulsefern/actions/runs/51468499857) | Not tested | Not tested |
| macOS arm64 | Yes, [CI](https://github.com/intra-secdsm/pulsefern/actions/runs/51468499857) | 171 passed, [CI](https://github.com/intra-secdsm/pulsefern/actions/runs/51468499857) | Not tested | Not tested |
| macOS x86_64 | Yes, [CI](https://github.com/intra-secdsm/pulsefern/actions/runs/51468499857) | 171 passed, [CI](https://github.com/intra-secdsm/pulsefern/actions/runs/51468499857) | Not tested | Not tested |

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
| Presets and generation | 5 / 10 | 50 % | Songs were revised after criticism and not judged again; new sounds not heard |
| Interface | 7.5 / 10 | 75 % | Only brief use by a person |
| Files and recovery | 5 / 5 | 100 % | |
| Engineering | 5 / 5 | 100 % | |
| **Total** | **80 / 100** | | |

Next: listening to the new sounds, trying the Windows and macOS packages, then M6.
