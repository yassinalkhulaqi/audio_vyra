mod automation_ops;
mod chain_ops;
mod history_ops;
mod midi_ops;
mod params;
mod recording;
mod state_ops;
mod streams;
mod telemetry;

use crate::audio_path::{
    adapt_playback, input_frames_for_output, mono_ring_capacity, prepare_output_frames,
    StreamFormat,
};
use crate::chain::EffectChain;
use crate::channels::{downmix_into, StereoWidener};
use crate::control::{ControlBinding, ControlMap, ControlMessage};
use crate::history::{AbCompare, History};
use crate::latency::LatencyTracker;
use crate::midi::{MidiParser, MidiRoute, MidiRouter};
use crate::recorder::{read_wav, write_wav, RecorderState};
use crate::resampler::LinearResampler;
use crate::rt_stats::{RtSnapshot, RtStats};
use aurivo_core::{AurivoError, LevelMeter, Result};
use aurivo_dsp::eq as eq_ops;
use aurivo_dsp::{AutomationBank, AutomationRoute, BpmDivision, LfoShape};
use aurivo_dsp::{
    Biquad, Compressor, Delay, DelayParams, Distortion, DistortionParams, EqBand, EqFilterKind,
    EqParams, LevelMeterProcessor, Modulation, ModulationParams, NoiseGate, ParametricEq,
    PeakLimiter, PitchShifter, Reverb, ReverbParams, SmoothedGain, SpectrumAnalyzer, Vocal,
    VocalParams,
};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use ringbuf::{
    traits::{Consumer, Producer, Split},
    HeapRb,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::{
    atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
    Arc, Mutex,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EqBandInfo {
    pub kind: i32,
    pub frequency: f32,
    pub q: f32,
    pub gain_db: f32,
    pub enabled: bool,
}

pub struct AudioEngine {
    host: cpal::Host,
    input_stream: Option<cpal::Stream>,
    output_stream: Option<cpal::Stream>,
    chain: Arc<Mutex<EffectChain>>,
    meter: Arc<LevelMeterProcessor>,
    gain: Arc<AtomicU32>,
    delay: Arc<Mutex<DelayParams>>,
    reverb: Arc<Mutex<ReverbParams>>,
    distortion: Arc<Mutex<DistortionParams>>,
    modulation: Arc<Mutex<ModulationParams>>,
    eq: Arc<Mutex<EqParams>>,
    pitch: Arc<AtomicU32>,
    analyzer: Arc<Mutex<SpectrumAnalyzer>>,
    spectrum: Arc<Mutex<Vec<f32>>>,
    output_gain: Arc<AtomicU32>,
    output_muted: Arc<AtomicBool>,
    recorder: Arc<Mutex<RecorderState>>,
    overruns: Arc<AtomicU64>,
    underruns: Arc<AtomicU64>,
    resampler: Arc<Mutex<LinearResampler>>,
    rt_stats: Arc<RtStats>,
    latency: Arc<LatencyTracker>,
    buffered_samples: Arc<AtomicU32>,
    automation: Arc<Mutex<AutomationBank>>,
    automation_base: Arc<Mutex<BTreeMap<String, f32>>>,
    control_map: Arc<Mutex<ControlMap>>,
    history: Mutex<History>,
    ab_compare: Mutex<AbCompare>,
    stereo_widener: Arc<Mutex<StereoWidener>>,
    midi_parser: Arc<Mutex<MidiParser>>,
    midi_router: Arc<Mutex<MidiRouter>>,
    playback_stream: Option<cpal::Stream>,
    vocal: Arc<Mutex<VocalParams>>,
    running: bool,
    sample_rate: u32,
    output_sample_rate: u32,
    channels: u16,
    input_channels: u16,
}

impl AudioEngine {
    pub fn new() -> Self {
        let host = cpal::default_host();
        let sr = 48000u32;
        let (gain_proc, gain_shared) = SmoothedGain::shared(sr);
        let mut chain = EffectChain::new(sr);
        chain.add("gain", Box::new(gain_proc));
        chain.add(
            "gate",
            Box::new(NoiseGate::new(-40.0, 5.0, 50.0, sr as f32)),
        );
        chain.add(
            "compressor",
            Box::new(Compressor::new(-18.0, 3.0, 10.0, 100.0, 2.0, sr as f32)),
        );
        chain.add(
            "highpass",
            Box::new(Biquad::new_highpass(80.0, 0.707, sr as f32)),
        );
        let (delay_proc, delay_shared) = Delay::shared(sr);
        chain.add("delay", Box::new(delay_proc));
        let (reverb_proc, reverb_shared) = Reverb::shared(sr);
        chain.add("reverb", Box::new(reverb_proc));
        let (distortion_proc, distortion_shared) = Distortion::shared(sr);
        chain.add("distortion", Box::new(distortion_proc));
        let (modulation_proc, modulation_shared) = Modulation::shared(sr);
        chain.add("modulation", Box::new(modulation_proc));
        let (eq_proc, eq_shared) = ParametricEq::shared(sr);
        chain.add("eq", Box::new(eq_proc));
        let (pitch_proc, pitch_shared) = PitchShifter::shared(sr);
        chain.add("pitch", Box::new(pitch_proc));
        let (vocal_proc, vocal_shared) = Vocal::shared(sr);
        chain.add("vocal", Box::new(vocal_proc));
        chain.add("limiter", Box::new(PeakLimiter::new(sr)));
        let meter = Arc::new(LevelMeterProcessor::new());
        let (analyzer, spectrum_handle) = SpectrumAnalyzer::shared(1024);
        let analyzer = Arc::new(Mutex::new(analyzer));
        let output_gain = Arc::new(AtomicU32::new(1.0f32.to_bits()));
        let output_muted = Arc::new(AtomicBool::new(false));
        let recorder = Arc::new(Mutex::new(RecorderState::new(sr, 1)));
        let resampler = Arc::new(Mutex::new(LinearResampler::new(sr, sr)));
        let overruns = Arc::new(AtomicU64::new(0));
        let underruns = Arc::new(AtomicU64::new(0));
        Self {
            host,
            input_stream: None,
            output_stream: None,
            chain: Arc::new(Mutex::new(chain)),
            meter,
            gain: gain_shared,
            delay: delay_shared,
            reverb: reverb_shared,
            distortion: distortion_shared,
            modulation: modulation_shared,
            eq: eq_shared,
            pitch: pitch_shared,
            analyzer,
            spectrum: spectrum_handle,
            output_gain,
            output_muted,
            recorder,
            overruns,
            underruns,
            resampler,
            rt_stats: RtStats::new(),
            latency: LatencyTracker::new(),
            buffered_samples: Arc::new(AtomicU32::new(0)),
            automation: Arc::new(Mutex::new(AutomationBank::new())),
            automation_base: Arc::new(Mutex::new(BTreeMap::new())),
            control_map: Arc::new(Mutex::new(ControlMap::new())),
            history: Mutex::new(History::new()),
            ab_compare: Mutex::new(AbCompare::new()),
            stereo_widener: Arc::new(Mutex::new(StereoWidener::new(0.0))),
            midi_parser: Arc::new(Mutex::new(MidiParser::new())),
            midi_router: Arc::new(Mutex::new(MidiRouter::new())),
            playback_stream: None,
            vocal: vocal_shared,
            running: false,
            sample_rate: sr,
            output_sample_rate: sr,
            channels: 1,
            input_channels: 1,
        }
    }
}

impl Default for AudioEngine {
    fn default() -> Self {
        Self::new()
    }
}
