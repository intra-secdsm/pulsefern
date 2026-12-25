# Pulsefern

A groovebox for electronic music that runs natively on Linux, Windows and macOS. Pick a
genre, press Space, and change what you hear with pads, a piano roll or a tracker. It is
written in Rust, needs no internet connection and collects no data.

![The step editor with the demo song](docs/images/steps.png)

## What it does

- **20 genre starters and a demo**, each a complete song you can take apart.
- **Seven instruments**: drum machine, mono and poly synthesizer, sampler, and FM,
  wavetable and granular synthesizers, with factory presets and synthesized samples.
- **Modulation matrix** on every instrument but the drums: six routes from LFO, envelope, velocity,
  key, chance or a macro knob to almost any control.
- **Three views of the same notes**: step editor, piano roll and [tracker](docs/tracker.md).
- **Per-note control**: chance, ratchets, timing, slides, and a lock for almost any knob.
- **Different lengths per track**, swing, scales, an arpeggiator and automation lanes.
- **Mixer** with fourteen effects, sidechain compression, two sends and a master limiter.
- **Scenes and song mode** with sections, repeats and tempo changes.
- **Performance controls**: eight macros, an XY pad, a filter and beat repeat over the whole
  mix, live mutes, and a waveform and spectrum display. Nothing sticks until you save it.
- **Resampling**: turn a track or a whole scene into a sample and play on with it.
- **A generator** for drums, bass, chords and melody. It follows genre rules on your
  computer. Ideas play at once, but your version changes only when you press *Keep*.
- **MIDI devices**: play and record from a keyboard, tie knobs and pads to almost anything,
  play external synthesizers, and send or follow MIDI clock.
- **Files**: portable projects with their samples inside, autosave with recovery,
  WAV export of the mix or of every track, and MIDI files in and out.

![The Perform tab](docs/images/perform.png)

MIDI was tested with virtual ports, and one user reported a controller that works properly.
Reports on other devices are welcome. Plugins are planned but not built.
See the [checklist](docs/checklist.md).

## Start

Download the package for your system from the
[latest release](https://github.com/intra-secdsm/pulsefern/releases/latest), unpack it and
start `pulsefern`. The builds are not signed by a registered developer, so Windows and macOS warn on the first
start:

- **Windows:** choose *More info*, then *Run anyway*.
- **macOS:** try to open it once, then allow it under *System Settings, Privacy & Security*.

Or build it yourself with [Rust](https://rustup.rs):

```sh
cargo run --release --bin pulsefern
```

On Debian and Ubuntu, install these first:

```sh
sudo apt install clang cmake libasound2-dev libjack-jackd2-dev libpipewire-0.3-dev libwayland-dev libxkbcommon-dev
```

## Five-minute tour

1. Choose a genre on the start screen and press **Space**.
2. Click *Drums* and draw some hits. Hold Ctrl (Cmd on a Mac) and drag to select notes.
3. Turn on **Lock**, select a note and turn a knob. Only that note changes.
4. Press **F2** for the piano roll and **F3** for the tracker. They show the same notes.
5. Open **Generate** at the bottom, press *Generate this track*, then *Keep* or *Discard*.
6. Press **F4**, add a section and choose **Song** at the top to play the arrangement.
7. Press **F5** and drag the XY pad while it plays. Hold *1/8* to repeat a beat.
8. Export the mix, stems or a MIDI file with **Ctrl+E**.

To hear the newer instruments, add an FM, wavetable or granular track with **+ Add** and
click through its sounds under *Presets*.

The keys Z to M and Q to U play notes. All shortcuts are listed under Ctrl+/ and can be changed
in Settings.

## Command line

`render_cli` uses the same engine without a window or a sound card:

```sh
cargo run --release --bin render_cli -- render --project song.pulsefern --output song.wav --sample-rate 48000 --seed 42
cargo run --release --bin render_cli -- stems --project song.pulsefern --output folder
cargo run --release --bin render_cli -- midi-export --project song.pulsefern --output song.mid
cargo run --release --bin render_cli -- benchmark --fixture reference --sample-rate 48000 --block-size 128 --seed 42 --json bench.json
cargo run --release --bin render_cli -- verify --json acceptance.json
```

## Tests

```sh
cargo test --release --workspace
```

Three tests need a sound card and play very quietly. One of them also needs MIDI ports and runs
only on Linux and macOS:

```sh
cargo test --release -p pf-ui --lib -- --ignored --nocapture
```

Set `SOAK_SECONDS=600` for the full stress test. Results are in the
[evaluation report](docs/evaluation.md).

## Documentation

- [Architecture, threads and unsafe code](docs/architecture.md)
- [Project file format](docs/project-format.md)
- [Generator](docs/generation.md)
- [Presets, samples and starters](docs/content.md)
- [Synthesizers, modulation and effects](docs/sound.md)
- [Tracker reference](docs/tracker.md)
- [Performing, exporting and MIDI files](docs/performance.md)
- [MIDI devices, controls and clock](docs/midi.md)

## License

Your choice of [MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE). The bundled songs,
presets and samples were made for this project and have the same license. Libraries are listed in
[THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt), which `tools/licenses.py` creates.
