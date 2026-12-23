# Generation

`pf-gen` writes drum, bass, chord and melody parts from rules and a seed. It runs
locally, uses no recorded or learned material, and produces ordinary notes that
every editor can change.

## Generation seed and live chance

These are two separate things:

| | Generation seed | Live playback chance |
|---|---|---|
| Decides | Which notes are written | Whether a written note sounds on this pass |
| When | Once, when you generate | Each time the pattern plays |
| Stored as | Notes in the pattern | Each note's chance (percent), the project seed and "vary chance" |
| Repeatable | Same seed and settings give the same notes | The same on every pass only with "vary chance" off |

Some genres (mainly IDM, minimal techno and ambient) give decorative notes a
chance below 100 % when complexity is above zero. The seed decides which notes
get one; the sequencer rolls them during playback. Notes the genre depends on
always have 100 %.

## Settings

| Setting | Effect |
|---|---|
| Genre | Rhythms, register, articulation, chord progressions and groove |
| Role | Drums, bass, chords or melody. `guess_role` suggests one from the instrument, arpeggiator, track name and notes |
| Seed | Selects one result out of many |
| Density | How many optional notes sound. At 0 only the genre's fixed hits remain; at 1 every position the genre allows is used |
| Complexity | Syncopation, ghost notes, fills, ratchets, chord extensions, accents, slides and wider melodies |
| Variation | How far later bars depart from the first. At 0 the rhythm repeats every bar, or every two bars for two-bar breaks; chords still move, and fills and some Euclidean percussion do not follow the bar |

Key, scale, time signature, swing, pattern length and grid come from the project
and the pattern. Tempo and swing are never changed.

## How it works

**Rhythm.** Each genre profile (`src/profile.rs`) holds several templates per
part. A template has sixteen positions per bar: fixed hits, weighted optional
hits and ghost notes. The seed picks a template and decides its optional hits.
Some percussion uses Euclidean rhythms instead.

**Grids and meters.** Template positions map to the nearest grid line, and are
left out when none is near. Triplet grids turn off-beats into a shuffle. In 7/8
the last beat is cut short; 6/8 and 12/8 use dotted beats; bars of fewer than
three beats are joined in pairs so that a backbeat still fits. A fixed hit can
only be kept if the grid has a line for it: a quarter-note grid cannot hold a
garage kick.

**Randomness.** Every decision is a hash of the seed, its purpose and its
position in the bar. Note ids and the clock are never used, so protecting one
range does not change what is written elsewhere.

**Drums.** Lanes are found by drum model, not by position. A kit without a snare
uses its clap or rimshot instead (and similar for clap, hat and shaker); other
missing lanes are skipped. Open hats replace closed hats on the same step.

**Harmony.** Progressions are scale degrees, so they work in every scale. A
degree whose chord would be diminished or augmented moves up a third. Scales
without seven notes borrow chord qualities from major or minor, then snap to the
actual scale. Voicings are chosen for the smallest movement from the last chord.
Loops shorter than two chords stay on the tonic, apart from genres that fit two
chords into one bar when complexity is above 0.4.

**Bass** plays the root when a chord begins and otherwise a weighted choice of
chord tones, octaves and neighbours. Depending on the genre it avoids the kick or
lands with it. **Melody** uses chord tones on beats and on long notes, and mostly
steps or chord tones between, along a contour that repeats in each bar.

**Feel.** Sixteenth off-beats get the genre's swing as microtiming, minus
whatever the project swing already supplies, and are played more softly.

## Generating a whole scene

`generate_scene` writes every unlocked track over one progression. The
progression is only as long as the greatest common length of the melodic loops:
a one-bar bass repeats under every chord of a four-bar progression, so with
those lengths the harmony stays still. **Give bass, chord and melody patterns the
same length to get moving chords.** Loops with less than a bar in common stay on
one chord.

The bass follows the kicks in the drum pattern, even if that track is locked. A
second track with the same role gets a thinner part of its own, and a second kit
does not repeat drums the first already plays. Locked melodic tracks are not
analysed, so new parts may not match their chords. A pattern that other scenes
also use changes there too; make it unique first to avoid that.

Generating parts one at a time with the same genre, seed, settings and pattern
length gives the same chords as generating the scene.

## Protecting material

- **Track lock:** generation, mutation and Euclidean fills refuse with a message.
  Scene generation skips the track.
- **Notes:** listed notes stay exactly as they are. New notes that would collide
  are shortened or left out. On bass and melody, a kept note claims its whole
  length.
- **Ranges:** half-open tick intervals `[start, end)`. Any note that reaches into
  one is kept, and nothing new starts in or rings into it.
- Notes beyond the loop end are always kept.

If generation returns an error, the project is unchanged.

## Other tools

- **Mutate** edits up to about half of the notes at full amount: pitch steps in
  key, octaves, velocity, small shifts, echoes, ratchets and removals. Kicks,
  snares and claps on even sixteenths never change. Edited notes keep their ids.
- **Euclidean fill** replaces one drum lane (or one pitch) with evenly spread
  hits, one ring step per grid step. Rings that do not divide the pattern drift
  against the bar.

## Limits

The rules aim for usable starting points, not finished music. Repeated seeds
within one genre share a family resemblance, one-bar ambient parts have few
possible variants, and melodies have no phrase structure beyond four bars.
