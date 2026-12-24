# Synthesizers, modulation and effects

Every control described here can be automated and locked per note unless noted.
Ranges and defaults are listed in `crates/pf-model/src/params.rs`.

## FM synthesizer

Four sine operators with a frequency ratio, fine tuning, level, envelope and velocity
amount each. An operator either sounds or modulates another one, as the algorithm says:

| Algorithm | Good for |
|---|---|
| 4 > 3 > 2 > 1 | Metal, noise, growls |
| (3 + 4) > 2 > 1 | Dense, inharmonic sounds |
| (2 + (4 > 3)) > 1 | Plucks, brass |
| 2 > 1, 4 > 3 | Electric pianos, two-layer basses |
| 4 > 3 > (1 + 2) | Wide pads |
| 4 > (1 + 2 + 3) | Bells and organs that share one movement |
| 4 > 3, 2, 1 | One bright voice over two sines |
| 1, 2, 3, 4 | Organs |

`>` means *modulates*. Operators separated by commas are heard side by side.

*Modulation* scales every modulating operator at once. *Feedback* lets operator 4 modulate
itself, from a sine at zero to nearly a saw. It runs at twice the sample rate.

## Wavetable synthesizer

Two oscillators, each with one of eight built-in tables and a position that moves
smoothly through it, plus unison, a sub oscillator and noise. Tables are stored in ten
band-limited versions, and the right one is blended in by pitch. They are computed when
the first wavetable track is made.

## Granular synthesizer

Plays short pieces of a sample: *Position* says where they come from, *Scan speed* moves it
along, and *Grain size* and *Density* set how long and how many. *Position jitter*, *Timing jitter*, *Pitch spread*, *Pan spread* and
*Reversed grains* add chance. If *Every note* is set to *Repeats*, each note draws the same random
numbers from the *Seed*. A note has at most 24 grains at once and leaves out any beyond that.

## Modulation matrix

Every instrument except the drum machine has six routes. Each has a source, a target, an
amount in either direction and a range: *One way* moves the target up from its setting,
*Both ways* moves it around its setting.

| Source | One value per |
|---|---|
| Mod LFO | track or note, as its *Scope* says |
| Mod envelope, velocity, key, random, accent, amp envelope, filter envelope | note |
| Synth LFO (mono and poly synthesizer) | note |
| Macro 1 to 4 | track |

The amount is a share of the target's knob travel, so half an octave of cutoff means the same
everywhere on the knob. Several routes may share a target; their sum stops at the ends of its
range. Switches and menus cannot be targets, and neither can the matrix itself, so there
are no endless loops. A green dot marks a knob that a route moves.

## Effects

| Effect | Notes |
|---|---|
| Phaser | Four, six or eight stages with feedback |
| Flanger | Short moving delay with positive or negative feedback |
| Bitcrusher | Fewer bits and a lower clock, with clock jitter and a tone control |
| Stereo width | From mono to double width; keeps the lows in the middle |
| Beat repeat | Repeats the last 1/32 to whole bar in time while *On* is set; lock or automate that switch. *Gate* shortens each repeat, *Fade* makes each quieter. |
| Sidechain compressor | Turns a channel down when the track under *Listen to* gets loud. It still hears that track when it is muted. Without a track it does nothing. |

The other eight are filter, EQ, distortion, compressor, chorus, delay, reverb and limiter.
