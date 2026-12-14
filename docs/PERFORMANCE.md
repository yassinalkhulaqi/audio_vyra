# Performance notes

AURIVO targets a stable 48 kHz stereo duplex stream with a callback budget well
below 10 ms. This document records where time is spent and how to investigate
regressions.

## Callback budget

The input callback performs, in order:

1. downmix (one pass over the input frames),
2. the twelve-stage effect chain,
3. meter update,
4. FFT accumulation (once per 1024 samples),
5. recorder copy (only while recording),
6. ring buffer write.

The output callback pops mono samples, optionally resamples, expands to the
output channel count, and applies gain/mute.

The callback is allocation-free by construction:

- scratch buffers are preallocated at stream start and oversized blocks are
  processed in chunks,
- the resampler's pending buffer is bounded and drops (and counts) samples
  rather than growing,
- the recorder buffer is preallocated when recording starts; recording stops
  at its capacity and counts dropped samples instead of allocating.

Every shared parameter is read through `try_lock`, so contention skips a stage
instead of blocking the callback.

## What is expensive

| Operation | Relative cost | Notes |
|-----------|---------------|-------|
| Distortion | high | waveshaper + tone filter + bitcrush per sample |
| Granular pitch | high | window math and two grain reads |
| Reverb | high | 8 combs + 4 allpasses per sample |
| Modulation | medium | interpolated delay line per sample |
| Compressor | medium | envelope follower with `powf` |
| Parametric EQ | medium | five biquads per sample |
| FFT | medium | 1024-point FFT once per 1024 samples |
| Gain, gate, limiter | low | a few multiplies and one clamp |

## Measured baseline

`cargo bench -p aurivo-dsp` on 128-sample blocks, release build, measured on
2026-12-13 (Ubuntu 24.04, x86_64, 4-vCPU shared VM, Rust 1.100.1):

| Processor | ns/sample | Processor | ns/sample |
|-----------|-----------|-----------|-----------|
| gain | 0.3 | modulation | 16.6 |
| delay | 3.7 | compressor | 16.6 |
| gate | 5.7 | reverb | 19.7 |
| highpass | 6.3 | pitch | 24.9 |
| limiter | 6.7 | distortion | 26.7 |
| eq | 7.9 | **full 12-stage chain** | **148.5** |

At 48 kHz the full chain costs about 7.1 ms of CPU per second of audio
(~0.7% of one core) on this machine. These are wall-clock numbers from a shared
VM, not statistically rigorous criterion measurements; treat them as an
order-of-magnitude baseline and re-run on your own hardware.

## Instrumentation

Use the UI's **Audio health** panel:

- overruns/underruns — ring buffer pressure,
- `skips fx` — chain lock contention,
- `skips fft` — spectrum output lock contention,
- `skips rec` — recorder lock contention (only while recording),
- `skips rate` — resampler lock contention (only when rates differ).

`aurivo-cli state check` and `aurivo-cli effects` help reproduce a configuration
without the GUI.

## Rules for contributors

- Preallocate buffers in `start()` and capture them in callbacks.
- Do not call `format!`, `clone()` or `collect()` in `process`.
- Poll shared parameters with `try_lock` through `RtParam`.
- Keep denormal flushing in feedback paths.
- Profile with a release build; debug builds are 10–30× slower in DSP loops.

## Regression checklist

1. Run `cargo test --workspace --release`.
2. Start with default devices and 48 kHz.
3. Enable every effect and watch peak/CPU for five minutes.
4. Record for one minute and verify no dropped samples.
5. Toggle every bypass while recording; there should be no clicks.
6. Change sample rate via the OS and verify the UI reports resampling.
