# File formats

Everything Pulsefern stores is a documented, versioned file. Nothing in a file refers to an absolute path, to
the machine it was made on, or to the state of the interface, so files move freely between Linux, macOS and
Windows. The code is in `crates/pf-project`; the types are in `crates/pf-model`.

## Project package (`.pulsefern`)

An ordinary ZIP archive:

```text
manifest.json              the project, compressed
assets/<sha256>.wav        one file per distinct sample, uncompressed
```

A sample's file name is the SHA-256 of that file, so `sha256sum assets/*.wav` checks a package by hand. Two assets
with equal audio share one file. Saving an unchanged project produces the same bytes again.

A manifest may also lie loose in a folder with `assets/` beside it. The benchmark fixtures use this form because it
can be read and compared in version control. `load` accepts both.

### Samples

Every sample is stored as 32-bit float stereo WAV with exactly this 58-byte header: `RIFF`, an 18-byte `fmt ` chunk
(format 3, 2 channels), a `fact` chunk holding the frame count, then `data`. The original sample rate is kept. A
fixed layout makes the hash depend on nothing but the audio.

### Manifest

JSON in UTF-8. Every field below is required unless noted, and unknown fields are ignored. Ids are positive integers,
unique in the project. Musical positions and lengths are in ticks, 960 to a quarter note.

| Field | Meaning |
|---|---|
| `schema` | Format version, currently 4 |
| `name`, `notes`, `genre` | Text |
| `tempo` | Thousandths of a BPM: `120000` is 120 BPM. Range 40 to 300 BPM |
| `sig` | `{num, den}` |
| `swing` | `{permille, unit}`: share of each pair taken by its first half, 500 (straight) to 750; `Eighth` or `Sixteenth` |
| `key` | `{root, scale}`, root 0 = C |
| `seed`, `vary_chance` | Drive probability and generation; `vary_chance` lets chance differ on each pass |
| `tracks` | See below |
| `returns` | Exactly two buses `{name, effects, strip}` |
| `master` | One bus |
| `scenes` | `{id, name, slots}`; `slots` maps a track id to the pattern it plays. No entry means silence |
| `song` | Sections in order: `{id, scene, kind, bars, repeats}` |
| `tempo_marks` | `{bar, tempo}` in ascending order, for song playback |
| `performance` | See below. Left out while nothing in it was changed |
| `assets` | `{id, name, source, hash}`; `source` is a provenance note, never a path |
| `next_id` | Counter for new ids, above every id in use |

A **track** has `id`, `name`, `color` (RGB), `instrument`, `patterns`, `effects`, `strip`, `mute`, `solo`, `arp`
(`{on, mode, rate, octaves, gate}`), `scale_lock` and `gen_lock`. A track that plays external equipment also has `midi`:
`{port, channel, sound}`, with a port from 0 (A) to 3 (D), a channel from 0 to 15, and whether it has its own sound too.
Which device a port is, is a setting of the computer and never part of a project.

An **instrument** has `kind` (`Drum`, `Bass`, `Poly`, `Sampler`, `Fm`, `Wavetable`, `Granular`), `preset` (a display name) and `params`, a map from
parameter key to value. A `Sampler` or `Granular` names its audio in `sample`. A `Drum` has `lanes` in place of `params`, each
`{name, model, choke, sample, params}`. An **effect** is `{id, kind, bypass, params}`, and a
`Sidechain` may have `key`, the id of the track it listens to. Modulation parameters are left out while they have
their default value. Missing parameters take their
defaults and unknown ones are ignored, so adding a parameter needs no new schema version. Keys, ranges and defaults
are listed in `crates/pf-model/src/params.rs`.

**performance** is `{macros, x, y, position}`. `macros` has exactly eight entries `{name, routes}`, each with at most 16
routes `{place, target, amount}`. `place` is `{"Track": id}`, `{"Return": 0 or 1}` or `"Master"`, `target` is as in the
table below, and `amount` is the share of the knob's travel, from -1 to 1, that full macro adds. `x` and `y` name what
the pad moves: `{"Macro": n}`, `"Filter"` or `"Resonance"`. `position` is where the controls rest:
`{macros, filter, resonance, division, gate, fade}`, all from 0 to 1 except `filter`, from -1 (low-pass) to 1
(high-pass), and `division`, an index into `DIVISIONS` in `params.rs`. Whether beat repeat is held is never stored.

A **strip** is a list of eight numbers: volume (dB), pan, send A, send B, EQ low, EQ mid, EQ mid frequency, EQ high.

A **pattern** is `{id, name, steps, step_ticks, notes, automation}`; its loop length is `steps * step_ticks`. A
**note** is `{id, start, len, pitch, vel, prob, accent, glide, micro, ratchet, slide, locks}`. On drum tracks `pitch`
is the lane number. Notes beyond the loop end are kept but silent.

A lock `{target, value}` and an automation lane `{target, points: [{tick, value}]}` address a parameter of their own
track by position:

| Target | Parameter |
|---|---|
| `{"Inst": n}` | Entry `n` of the instrument's table; for drums `lane * 16 + n` |
| `{"Strip": n}` | Entry `n` of the strip |
| `{"Fx": {"slot": s, "param": n}}` | Entry `n` of the effect in insert slot `s` |

Because of these positions the parameter tables may only ever be extended at the end.

### Versions

A file with a higher `schema` than the program knows is refused with a request to update. Older files are upgraded in
memory, one version at a time, by the functions in `STEPS` in `package.rs`, each of which turns the JSON of one
version into the next. The file itself changes only when the user saves. Version 2 added the FM, wavetable and granular
instruments, five effects and `key`; version 1 files need no changes. Version 3 added `performance` and the beat repeat effect, and version 4
a track's `midi`; older files need no changes either. To introduce schema *n + 1*: raise
`SCHEMA_VERSION`; the build then fails until `STEPS` has a function for schema *n*.

### Limits and checks

Files are untrusted. Limits are enforced on the bytes that actually arrive, not on sizes a header claims.

| What | Limit |
|---|---|
| Package or imported sound file | 1152 MB |
| Manifest, uncompressed | 64 MB |
| Entries in a package | 544 |
| One sample | 28,800,000 frames (ten minutes at 48 kHz), 1 to 768 kHz |
| All samples of a project | 1024 MB, and at most 64 MB plus 64 times the package size |
| Tracks, scenes, sections, assets | 32, 256, 512, 512 |
| Patterns per track, notes per pattern, locks per note | 256, 4096, 8 |

The whole file is refused if it is not a package or manifest, uses ZIP64, has duplicate entries, holds an entry or
hash that points outside the package, or fails `Project::validate`. Nothing is ever extracted to disk.

A sample that is missing, altered, oversized or otherwise unreadable does not stop a project from opening. It is
reported in `warnings`, listed in `missing`, and keeps its entry so that it can be relinked. Finite values outside a
parameter's range are clamped, and names are cut to 256 characters, again with a warning.

### Saving

The new contents go to a temporary file in the same folder, are flushed to the disk, and then replace the old file in
one step. If anything fails before that, the old file is untouched. A project that could not be opened again is
refused before writing starts.

## The user's folder

`~/.local/share/pulsefern` on Linux, `~/Library/Application Support/Pulsefern` on macOS and
`%APPDATA%\Pulsefern\data` on Windows, unless `PULSEFERN_DATA_DIR` names another.

```text
recovery/autosave.pulsefern          unsaved work, a normal package
presets/<kind>/<name>.json           drum, bass, poly, sampler, fm, wavetable or granular
presets/<kind>/assets/<sha256>.wav   samples used by those presets
patterns/<name>.json
```

Autosave writes only the recovery copy, never the user's own file. File names are derived from the given name; names
that would be unsafe or ambiguous on some system get a short hash, and the full name is stored inside.

**Preset**: `{format: "pulsefern-preset", version: 2, name, instrument, samples}`. `instrument` is as in a manifest
and `samples` lists the assets it uses, with the audio in `assets/` beside the file. Loading one into a project reuses
audio the project already has.

**Pattern**: `{format: "pulsefern-pattern", version: 2, name, instrument, effects, pattern}`. `instrument` is the kind
of instrument and `effects` the kinds of insert the pattern was written for. On import all ids are replaced. Locks and
automation that would land on a different parameter are left out and counted. Drum patterns only go to drum tracks.

Version 1 of either still opens. Both are limited to 8 MB and refuse newer versions in the same way as projects.

## Exported audio

Stereo WAV with 16 or 24-bit integers or 32-bit float. Full scale of the integers is ±32767 or ±8388607; louder samples
are clipped and counted. Float keeps them. 16-bit exports are dithered: triangular, with a peak of one step and from a
fixed seed, so equal input gives equal files. Files are written in pieces to a temporary name and appear only when
complete.

## MIDI files

Written as format 1 with 960 ticks per quarter note: first a track with name, time signature, key, tempo and section
markers, then one track per audible track. Read as format 0 or 1 with any ticks per quarter note, up to 8 MB. What is
kept and what is lost is described in [performance.md](performance.md#midi-files).
