# AURIVO user guide

## Getting started

1. Connect a microphone and headphones or speakers.
2. Press **Start**, or press Space when the window has focus.
3. Speak normally. The **Level** bar and spectrum should move.
4. Adjust **Gain dB** until the peak readout sits below about −6 dB with your
   loudest speaking voice. If **CLIP** lights up, reduce gain and press
   **Reset clip**.

If **Start** fails, the app will show a toast. The most common causes are a
device that does not support 32-bit float audio, or a device that is already
exclusively claimed by another application.

## The sidebar

- **Transport** — start/stop, device selection (with **Refresh devices**),
  input gain, level, peak,
  latency and clip flag.
- **Spectrum** — live FFT with a logarithmic frequency axis; the red line is
  peak hold.
- **Output** — monitoring gain and mute (M).
- **Configuration** — save/load the full session into the app config directory.
- **Session state** — dump/apply raw `AppState` JSON for support and sharing.
- **Audio health** — overruns/underruns and non-blocking lock skips.
- **Effects (enable / bypass)** — quick bypass toggles.
- **Effect chain** — reorder with the arrows or by dragging a row; the × button
  was removed because effects cannot be re-added at runtime.
- **Recorder** — record the processed signal, save a WAV and play it back.
- **Presets** — name, save, load, delete, install factory presets, export and
  import bundles.
- **Automation** — add an LFO to input gain, output gain or pitch.
- **Controllers** — map a MIDI-style channel/controller pair to a parameter and
  test it with the value slider.

## Effects

| Section | What it does |
|---------|--------------|
| Parametric EQ | Five bands by default; peaking, shelves and low/high-pass; each band can be disabled |
| Pitch | Granular shift from −24 to +24 semitones |
| Delay / Echo | 20–1200 ms, feedback, wet mix and damping |
| Reverb | Room size, damping, wet and dry levels |
| Distortion | Soft clip, hard clip or fuzz; drive, tone, mix, downsampling and bit depth |
| Modulation | Chorus, flanger, phaser or vibrato with rate and depth |
| Vocal FX | Ring mod, robotizer, vowel formant or tremolo |

Every parameter is applied live. Bypass toggles do not delete settings; turning
an effect back on restores the previous values.

## Recording

Press **Record** (or R) to capture the processed mono signal at the input rate.
**Save WAV** writes the take to the path shown in the sidebar. **Play** adapts
the file to the output device's rate and channel count, so a 44.1 kHz mono
recording plays correctly on a 48 kHz stereo device.

Pressing **Stop** in the transport also stops recording and playback.

## Presets

Saved presets contain all parameters, chain order, bypass states, EQ bands,
description and tags. Factory presets include Warm Vocal, Radio, Shred, Clean,
Space, Robot, Whisper and Bass. **Export** writes a JSON bundle; **Import** adds
presets without overwriting existing names.

## Automation and controllers

Automation routes add an LFO offset to a base parameter value. Removing a route
or pressing **Clear all** restores the base value. Controllers scale an incoming
0..1 value into a parameter range; one controller can drive several targets.

An automation route can follow a tempo instead of a free rate. Set the master
BPM, then choose a musical division (1/1, 1/2, 1/4, 1/8, 1/16 or dotted 1/8) for
each route; the LFO rate becomes `BPM / 60 / beats-per-cycle`. Clearing sync
restores the route's original free-running rate.

MIDI control changes use the same bindings: controller 7 on channel 0 with a
`-24..24` range maps to input gain, for example. MIDI note-on messages act as
footswitch taps for tempo estimation (a tap every 500 ms estimates 120 BPM),
and channel 10 notes can be bound to bypass-style targets. Start/Continue/Stop
and clock messages are forwarded to the host application. A platform MIDI
backend only has to feed raw bytes to `AudioEngine::handle_midi`; AURIVO parses
running status, pitch bend, program change and System Exclusive safely.

## A/B compare and history

A complete session state can be saved to either A/B slot and recalled instantly,
or blended with a crossfade slider. Numeric parameters interpolate while chain
order and bypass switches change at the midpoint. Undo/redo keeps the last 32
checkpoints of full state, including effect order and EQ bands. Recording latency
compensation converts the buffered-latency estimate into a whole-sample offset
so a recorded file lines up with what was monitored.

## Keyboard shortcuts

| Key | Action |
|-----|--------|
| Space | Start the engine |
| Shift+Space | Stop the engine |
| R | Toggle recording |
| M | Toggle output mute |

Shortcuts are ignored while a text field, slider or select has focus.

## Troubleshooting

- **No spectrum movement** — check that the input device is selected and that
  the input gain is not fully down.
- **Audio glitches** — watch overruns/underruns and lock skips; reduce system
  load or increase the OS device buffer.
- **Unexpected pitch** — check that input and output rates match; resampling is
  reported in the stream info line.
- **Preset will not load** — run `aurivo-cli preset validate <file>` and check
  the reported problems.
- **Config missing after restart** — configuration is stored in the platform
  app config directory, not next to the executable; do not delete that folder.
