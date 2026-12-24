# MIDI devices

Play and record from a keyboard, turn knobs from a controller, play external equipment, and
keep time together. Everything is under *Project > Settings > MIDI devices*. MIDI **files**
are a separate matter, described in [performance.md](performance.md#midi-files).

![MIDI settings](images/midi.png)

Devices are looked for once a second. A device that is unplugged and plugged in again
continues to work, and notes that were held on it end. Devices are remembered by name, on
this computer only. A project never names a device.

## Playing and recording

Every connected input plays the selected track, with velocity, on all channels. Settings can
switch inputs off, limit them to one channel, or let channel 1 play the first track, channel
2 the second and so on. Loops inside the computer (*Midi Through*, the IAC driver, loopMIDI and
LoopBe) are off at first. A loop with a name of its own is not recognized: switch its input off
if you also send to it, or your notes come back.

- **Drums** follow General MIDI: the kick is note 36, the snare 38. A drum the kit does not
  have goes to a similar lane or stays silent. For pads that simply count upwards, choose
  *Lanes in order*.
- **Pitch wheel**: 2 semitones each way unless set otherwise. Drums do not bend.
- **Sustain pedal** and *all notes off* are understood.
- **Stay in key** moves notes into the project's scale, as with the computer keyboard.
- Aftertouch and MPE are not used by the built-in instruments.

With **Rec** on, notes are written into the pattern being played, with velocity and length.
They go to the grid, or stay as played if *Move notes to the grid* is off. Notes a little
before the end of a count-in go to the first step. While stopped, notes are entered at the
cursor, which then moves on; keys pressed together share a step. In the tracker they are
entered like typed notes.

What you play answers to what you hear, and that left the program one audio buffer earlier.
Recording corrects for this. If notes still end up late, raise the milliseconds beside
*Recording*.

## Controls

Right-click a knob, a macro, the XY pad, a repeat button or a live mute, choose *Control by
MIDI*, and move something on the device. More, such as play, scenes and next track, is under
*Settings > MIDI controls > + Control*.

- A track's knob can be tied to that track or to **whichever track is selected**.
- Endless knobs that send steps instead of positions need the matching setting in the list.
- *Knobs wait until they meet the value* prevents jumps.
- Turning a knob changes the project and can be undone. Macros, the pad and live mutes stay
  live, as in the [Perform tab](performance.md).
- A key or pad that has been given a task no longer plays notes, and a sustain pedal no longer
  sustains.

Controls belong to this computer and work in every project. If a track lacks the knob,
nothing happens.

## Playing external equipment

In the *Sound* tab, *MIDI output* sends a track's notes to port A, B, C or D on a channel.
Settings decide which device each port is. Sent are the notes as they are played, with swing,
chance, ratchets and arpeggios, plus what you play by hand on that track, its pitch wheel and
its controllers. Step locks and automation are not sent.

Without *Own sound* the track only plays the equipment. Exports then leave it out, because
the program cannot hear your equipment. Mute and solo apply to both.

A note played on a device is not sent back to the same device, so its own keys do not sound
twice.

Every note that was started is ended: when stopping, muting, deleting the track, changing
the audio device, unplugging the keyboard or quitting. *Silence everything* also sends
*all sound off* on all channels.

## Clock

One side keeps the time. Either tick *Send clock* at a port, or choose an input under
*Follow clock*.

**Sending.** Clock (24 pulses per quarter note) runs all the time, so that the equipment knows
the tempo before it starts. Start is sent at the beginning. From anywhere else, song position
and continue are sent for the next sixteenth note, because MIDI cannot start in between. A
device that is chosen or plugged in while you play is started in the same way; the others are
not interrupted. When a loop starts over, receivers simply keep counting.

**Following.** The top bar shows *EXT* and the received tempo. The project's tempo and tempo
changes are ignored meanwhile.

- *Start*, *stop*, *continue* and *song position* are obeyed. Play in the program waits for
  the next pulse. There is no count-in.
- Uneven pulses are smoothed: the tempo is corrected quickly in the first two beats and
  slowly afterwards. Small differences are caught up by playing up to 12 % faster or slower.
  From a sixteenth note on, playback jumps.
- Pulses that were held up and arrive together do not change the tempo. Tempos from 10 to 400
  BPM are followed.
- If no pulse arrives for half a second, playback pauses.
- If the audio device changes, playback finds its place again by counting the pulses it missed.

**Lining up by ear.** The audio buffer is taken into account, but not the time that a
converter, a sound server or a synthesizer needs. Play a click on both sides, then change
*Delay what is sent* or *Play ahead of it* until they sound as one.

**Measuring.** While following, Settings shows the received tempo, how uneven the pulses are
and how far playback is from the clock. These figures end at the program: they do not include
the way to the speakers. Measured results are in the
[evaluation report](evaluation.md#new-in-m7).

## Other programs

- **Linux and macOS:** choose *Pulsefern (for other programs)* as input or output. Others can
  then connect to it.
- **Windows** has no such ports of its own. A virtual cable such as loopMIDI appears like a
  device.
- On Windows, some drivers let only one program use a device. The error is shown beside it,
  and Pulsefern tries again every second.
