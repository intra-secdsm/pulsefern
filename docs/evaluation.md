# Evaluation report, milestone M4

Measured on 23 December 2026 with version 0.1.0.

**Nobody has listened to the music or the sounds yet.** Levels, spectra and timing were
measured, but whether it sounds good is open. Live audio has been tested on Linux only.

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
| T08 DSP | Passed | `pf-dsp` and `pf-instruments` tests |
| T09 Voices | Passed | `pf-engine` and `pf-instruments` tests |
| T10 Persistence | Passed | `pf-project` tests, including damaged and hostile files |
| T11 Song workflow | Partly | `every_starter_works_in_every_view` opens, edits, arranges, reloads and exports all 20 starters. The listening check is missing. |
| T12 Rendering | Passed | `render_cli verify`: bit-identical, equal to live playback |
| T13 Device recovery | Partly | `live_recovery` on a real output: changed settings, a missing device and a simulated loss. No cable was unplugged. This system allows only 48 kHz, so another rate was refused and reported. |
| T14 Real-time stress | Passed | See below |
| T15 Interface | Partly | 23 scripted tests with simulated mouse and keyboard, four window sizes and screenshots. The real window was started on Linux. Nobody has used it for a longer session. |
| T16 Extensions | Not attempted | Belongs to M5 to M8 |

## Real-time behavior

Live, 10 minutes, 128 frames at 48 kHz, while a script made 5,573 random edits, scene
changes, song changes and view changes ([raw output](results/live-soak-10min.txt)):

| Measure | Result |
|---|---|
| Buffer received | 128 frames, as requested |
| Callback time, share of the 2.67 ms available | median 3.5 %, p95 7.0 %, p99 9.0 % |
| Longest callback | 1.25 ms |
| Missed deadlines, dropouts, heap operations, lost commands | 0 |
| Interface frames over 33 ms | 0 of 37,324 |

PipeWire's own error counter did not change either. The buffer length is not the total
latency, which was not measured.

Headless, without a device, five runs each ([raw data](results/)):

| Fixture | Frames | Speed, times real time | p99 callback | Longest |
|---|---|---|---|---|
| reference | 128 | 56.9 | 62 µs | 436 µs |
| reference | 256 | 57.2 | 123 µs | 234 µs |
| reference | 512 | 57.3 | 245 µs | 436 µs |
| full-load | 128 | 17.3 | 195 µs | 521 µs |
| full-load | 256 | 17.3 | 388 µs | 554 µs |
| full-load | 512 | 17.4 | 772 µs | 796 µs |

An earlier headless run of three times 10 minutes with the full load missed 1 deadline in 675,000
callbacks (3.2 ms). The cause was not found; other programs were busy at the time.

## Platforms

| Platform | Built | Tests | Window opened | Live audio |
|---|---|---|---|---|
| Linux x86_64 | Yes | 171 passed | Yes | Yes |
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
| Audio and mixing | 10 / 20 | 50 % | Measured, but not heard |
| Sequencing and arrangement | 20 / 20 | 100 % | |
| Presets and generation | 5 / 10 | 50 % | Musical quality unknown |
| Interface | 7.5 / 10 | 75 % | No longer use by a person |
| Files and recovery | 5 / 5 | 100 % | |
| Engineering | 5 / 5 | 100 % | |
| **Total** | **80 / 100** | | |

Next: listening checks, trying the Windows and macOS packages, then M5.
