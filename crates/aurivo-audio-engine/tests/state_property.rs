//! Deterministic property-style tests for `AppState` round-trips.
//!
//! `proptest` is deliberately not a dependency (the project prefers
//! dependency-free tests), so this mirrors the existing fuzz suites: a
//! fixed-seed SplitMix64 generates hundreds of states and every property is
//! asserted on each case. Failures report the seed and the field, so a case is
//! always reproducible.

use aurivo_audio_engine::{
    params, AppState, AudioEngine, AutomationRouteState, AutomationState, EqBandInfo,
};
use std::collections::BTreeMap;

const SEEDS: u64 = 400;
const EPS: f32 = 1e-3;

const EFFECTS: &[&str] = &[
    "gain",
    "gate",
    "compressor",
    "highpass",
    "delay",
    "reverb",
    "distortion",
    "modulation",
    "eq",
    "pitch",
    "vocal",
    "limiter",
];

/// SplitMix64: small, fast and deterministic across platforms.
struct PropRng(u64);

impl PropRng {
    fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn bits(&mut self) -> u32 {
        self.next_u64() as u32
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next_u64() % n.max(1)
    }

    fn boolean(&mut self) -> bool {
        self.next_u64() & 1 == 1
    }

    /// A float drawn from the whole f32 bit space: NaNs, infinities,
    /// subnormals and huge magnitudes.
    fn wild_f32(&mut self) -> f32 {
        f32::from_bits(self.bits())
    }

    /// A float biased toward plausible preset values, with hostile values
    /// mixed in.
    fn control(&mut self) -> f32 {
        let v = (self.bits() as f64 / u32::MAX as f64) * 2.0 - 1.0;
        match self.next_u64() % 16 {
            0 => f32::NAN,
            1 => f32::INFINITY,
            2 => f32::NEG_INFINITY,
            3 => f32::MAX,
            4 => f32::MIN_POSITIVE,
            _ => (v * 1.5e4) as f32,
        }
    }

    /// Named extremes, including values that overflow f32 when narrowed from
    /// f64.
    fn edge_f32(&mut self) -> f32 {
        match self.below(14) {
            0 => f32::NAN,
            1 => f32::INFINITY,
            2 => f32::NEG_INFINITY,
            3 => f32::MAX,
            4 => f32::MIN,
            5 => f32::MIN_POSITIVE,
            6 => -f32::MIN_POSITIVE,
            7 => 0.0,
            8 => -0.0,
            9 => f64::MIN as f32,
            10 => f64::MAX as f32,
            11 => 1e-45,
            12 => -1.0,
            _ => 1.0,
        }
    }

    fn any_f32(&mut self) -> f32 {
        match self.below(8) {
            0 | 1 => self.control(),
            2 => self.wild_f32(),
            3 => self.edge_f32(),
            4 => (self.bits() as i32) as f32,
            5 => (self.bits() % 200) as f32 / 10.0 - 10.0,
            6 => (self.bits() % 100_000) as f32,
            _ => 0.0,
        }
    }
}

fn gen_string(rng: &mut PropRng) -> String {
    match rng.below(8) {
        0 => EFFECTS[rng.below(EFFECTS.len() as u64) as usize].to_string(),
        1 => String::new(),
        2 => " ".repeat(rng.below(33) as usize),
        3 => "x".repeat(rng.below(4097) as usize),
        4 => {
            let len = rng.below(24);
            (0..len)
                .map(|_| char::from_u32(rng.bits() % 0x11_0000).unwrap_or('\u{fffd}'))
                .collect()
        }
        5 => format!("\u{0}{}", rng.bits()),
        6 => "eq".repeat(rng.below(64) as usize),
        _ => format!("effect-{}", rng.next_u64()),
    }
}

fn gen_chain(rng: &mut PropRng) -> Vec<String> {
    let default: Vec<String> = EFFECTS.iter().map(|s| s.to_string()).collect();
    match rng.below(6) {
        0 => Vec::new(),
        1 => {
            let mut chain = default;
            for i in (1..chain.len()).rev() {
                let j = rng.below(i as u64 + 1) as usize;
                chain.swap(i, j);
            }
            chain
        }
        2 => {
            let mut chain = default;
            chain.truncate(rng.below(13) as usize);
            chain
        }
        3 => {
            let mut chain = default;
            let first = chain[0].clone();
            chain.push(first);
            chain
        }
        4 => (0..rng.below(15)).map(|_| gen_string(rng)).collect(),
        _ => default,
    }
}

fn gen_enabled(rng: &mut PropRng, chain: &[String]) -> BTreeMap<String, bool> {
    let mut enabled = BTreeMap::new();
    for name in chain {
        if rng.below(3) != 0 {
            enabled.insert(name.clone(), rng.boolean());
        }
    }
    if rng.below(4) == 0 {
        enabled.insert(gen_string(rng), rng.boolean());
    }
    enabled
}

fn gen_band(rng: &mut PropRng) -> EqBandInfo {
    let kind = match rng.below(8) {
        0 => i32::MIN,
        1 => i32::MAX,
        _ => (rng.bits() % 10) as i32 - 2,
    };
    EqBandInfo {
        kind,
        frequency: rng.any_f32(),
        q: rng.any_f32(),
        gain_db: rng.any_f32(),
        enabled: rng.boolean(),
    }
}

fn gen_route(rng: &mut PropRng) -> AutomationRouteState {
    AutomationRouteState {
        target: gen_string(rng),
        shape: match rng.below(10) {
            0 => i32::MIN,
            1 => i32::MAX,
            _ => (rng.bits() % 7) as i32 - 1,
        },
        rate_hz: rng.any_f32(),
        depth: rng.any_f32(),
        phase: rng.any_f32(),
        enabled: rng.boolean(),
        bpm_division: match rng.below(8) {
            0 => i32::MIN,
            1 => i32::MAX,
            _ => (rng.bits() % 9) as i32 - 2,
        },
    }
}

fn gen_automation(rng: &mut PropRng) -> AutomationState {
    let count = match rng.below(6) {
        0 => rng.below(40) as usize,
        1 => 16,
        _ => rng.below(6) as usize,
    };
    AutomationState {
        bpm: rng.any_f32(),
        routes: (0..count).map(|_| gen_route(rng)).collect(),
    }
}

fn gen_state(rng: &mut PropRng) -> AppState {
    let chain = gen_chain(rng);
    let enabled = gen_enabled(rng, &chain);
    let band_count = match rng.below(8) {
        0 => rng.below(40),
        _ => rng.below(8),
    };
    AppState {
        input_gain_db: rng.any_f32(),
        output_gain_db: rng.any_f32(),
        output_muted: rng.boolean(),
        chain,
        enabled,
        delay: std::array::from_fn(|_| rng.any_f32()),
        reverb: std::array::from_fn(|_| rng.any_f32()),
        distortion: std::array::from_fn(|_| rng.any_f32()),
        modulation: std::array::from_fn(|_| rng.any_f32()),
        pitch_semitones: rng.any_f32(),
        eq_bands: (0..band_count).map(|_| gen_band(rng)).collect(),
        vocal: std::array::from_fn(|_| rng.any_f32()),
        automation: gen_automation(rng),
    }
}

fn assert_close(name: &str, a: f32, b: f32, seed: u64) {
    assert!(
        (a - b).abs() <= EPS,
        "seed {seed}: {name} differs: {a} vs {b}"
    );
}

fn assert_same_observable(a: &AppState, b: &AppState, seed: u64) {
    assert_eq!(a.chain, b.chain, "seed {seed}: chain");
    assert_eq!(a.enabled, b.enabled, "seed {seed}: enabled");
    assert_eq!(a.output_muted, b.output_muted, "seed {seed}: output_muted");
    assert_close("input_gain_db", a.input_gain_db, b.input_gain_db, seed);
    assert_close("output_gain_db", a.output_gain_db, b.output_gain_db, seed);
    assert_close(
        "pitch_semitones",
        a.pitch_semitones,
        b.pitch_semitones,
        seed,
    );
    for (i, (x, y)) in a.delay.iter().zip(&b.delay).enumerate() {
        assert_close(&format!("delay[{i}]"), *x, *y, seed);
    }
    for (i, (x, y)) in a.reverb.iter().zip(&b.reverb).enumerate() {
        assert_close(&format!("reverb[{i}]"), *x, *y, seed);
    }
    for (i, (x, y)) in a.distortion.iter().zip(&b.distortion).enumerate() {
        assert_close(&format!("distortion[{i}]"), *x, *y, seed);
    }
    for (i, (x, y)) in a.modulation.iter().zip(&b.modulation).enumerate() {
        assert_close(&format!("modulation[{i}]"), *x, *y, seed);
    }
    for (i, (x, y)) in a.vocal.iter().zip(&b.vocal).enumerate() {
        assert_close(&format!("vocal[{i}]"), *x, *y, seed);
    }
    assert_close("automation.bpm", a.automation.bpm, b.automation.bpm, seed);
    assert_eq!(
        a.automation.routes.len(),
        b.automation.routes.len(),
        "seed {seed}: automation route count"
    );
    for (i, (x, y)) in a
        .automation
        .routes
        .iter()
        .zip(&b.automation.routes)
        .enumerate()
    {
        assert_eq!(x.target, y.target, "seed {seed}: automation[{i}].target");
        assert_eq!(x.shape, y.shape, "seed {seed}: automation[{i}].shape");
        assert_eq!(x.enabled, y.enabled, "seed {seed}: automation[{i}].enabled");
        assert_eq!(
            x.bpm_division, y.bpm_division,
            "seed {seed}: automation[{i}].bpm_division"
        );
        assert_close(
            &format!("automation[{i}].rate_hz"),
            x.rate_hz,
            y.rate_hz,
            seed,
        );
        assert_close(&format!("automation[{i}].depth"), x.depth, y.depth, seed);
        assert_close(&format!("automation[{i}].phase"), x.phase, y.phase, seed);
    }
    assert_eq!(a.eq_bands.len(), b.eq_bands.len(), "seed {seed}: eq count");
    for (i, (x, y)) in a.eq_bands.iter().zip(&b.eq_bands).enumerate() {
        assert_eq!(x.kind, y.kind, "seed {seed}: eq[{i}].kind");
        assert_eq!(x.enabled, y.enabled, "seed {seed}: eq[{i}].enabled");
        assert_close(
            &format!("eq[{i}].frequency"),
            x.frequency,
            y.frequency,
            seed,
        );
        assert_close(&format!("eq[{i}].q"), x.q, y.q, seed);
        assert_close(&format!("eq[{i}].gain_db"), x.gain_db, y.gain_db, seed);
    }
}

fn check(id: &str, value: f32, seed: u64) {
    assert!(
        value.is_finite(),
        "seed {seed}: {id} is not finite: {value}"
    );
    let descriptor = params::descriptor(id).unwrap();
    assert!(
        value >= descriptor.min - EPS && value <= descriptor.max + EPS,
        "seed {seed}: {id}={value} outside [{}, {}]",
        descriptor.min,
        descriptor.max
    );
    if descriptor.unit == params::ParamUnit::Index {
        assert_eq!(value, value.round(), "seed {seed}: {id} is not an index");
    }
}

/// The invariants `state()` must always satisfy: every value finite and inside
/// its descriptor range, the chain is exactly the effect set, and the bypass
/// map covers the chain.
fn assert_state_valid(s: &AppState, seed: u64) {
    check("input_gain_db", s.input_gain_db, seed);
    check("output_gain_db", s.output_gain_db, seed);
    check("delay_time_ms", s.delay[0], seed);
    check("delay_feedback", s.delay[1], seed);
    check("delay_mix", s.delay[2], seed);
    check("delay_damp", s.delay[3], seed);
    check("reverb_room", s.reverb[0], seed);
    check("reverb_damp", s.reverb[1], seed);
    check("reverb_wet", s.reverb[2], seed);
    check("reverb_dry", s.reverb[3], seed);
    check("distortion_mode", s.distortion[0], seed);
    check("distortion_drive_db", s.distortion[1], seed);
    check("distortion_tone", s.distortion[2], seed);
    check("distortion_mix", s.distortion[3], seed);
    check("distortion_downsample", s.distortion[4], seed);
    check("distortion_bits", s.distortion[5], seed);
    check("modulation_mode", s.modulation[0], seed);
    check("modulation_rate_hz", s.modulation[1], seed);
    check("modulation_depth", s.modulation[2], seed);
    check("modulation_feedback", s.modulation[3], seed);
    check("modulation_mix", s.modulation[4], seed);
    check("pitch_semitones", s.pitch_semitones, seed);
    check("vocal_mode", s.vocal[0], seed);
    check("vocal_carrier_hz", s.vocal[1], seed);
    check("vocal_vowel", s.vocal[2], seed);
    check("vocal_depth", s.vocal[3], seed);
    check("vocal_mix", s.vocal[4], seed);

    let mut chain = s.chain.clone();
    chain.sort();
    let mut effects: Vec<String> = EFFECTS.iter().map(|s| s.to_string()).collect();
    effects.sort();
    assert_eq!(chain, effects, "seed {seed}: chain is not the effect set");
    for name in &s.chain {
        assert!(
            s.enabled.contains_key(name),
            "seed {seed}: missing bypass state for {name}"
        );
    }
    assert_eq!(
        s.enabled.len(),
        s.chain.len(),
        "seed {seed}: bypass map does not match chain"
    );

    assert!(
        s.automation.bpm.is_finite() && (20.0..=300.0).contains(&s.automation.bpm),
        "seed {seed}: automation bpm out of range: {}",
        s.automation.bpm
    );
    assert!(
        s.automation.routes.len() <= 16,
        "seed {seed}: too many automation routes"
    );
    for (i, route) in s.automation.routes.iter().enumerate() {
        assert!(
            (0..=4).contains(&route.shape),
            "seed {seed}: automation[{i}].shape: {}",
            route.shape
        );
        assert!(
            route.rate_hz.is_finite() && (0.01..=40.0).contains(&route.rate_hz),
            "seed {seed}: automation[{i}].rate_hz: {}",
            route.rate_hz
        );
        assert!(
            route.depth.is_finite() && (0.0..=100.0).contains(&route.depth),
            "seed {seed}: automation[{i}].depth: {}",
            route.depth
        );
        assert!(
            route.phase.is_finite() && (0.0..1.0).contains(&route.phase),
            "seed {seed}: automation[{i}].phase: {}",
            route.phase
        );
        assert!(
            (-1..=5).contains(&route.bpm_division),
            "seed {seed}: automation[{i}].bpm_division: {}",
            route.bpm_division
        );
        assert!(
            route.target.chars().count() <= 64,
            "seed {seed}: automation[{i}].target too long"
        );
    }

    for (i, band) in s.eq_bands.iter().enumerate() {
        assert!(
            (0..=4).contains(&band.kind),
            "seed {seed}: eq[{i}].kind out of range: {}",
            band.kind
        );
        check("eq_band_frequency", band.frequency, seed);
        check("eq_band_q", band.q, seed);
        check("eq_band_gain_db", band.gain_db, seed);
    }
}

#[test]
fn property_state_round_trip_is_a_fixed_point() {
    let engine = AudioEngine::new();
    for seed in 0..SEEDS {
        let mut rng = PropRng::new(0x5EED_0000 ^ seed);
        engine.apply_state(&AppState::default());
        engine.apply_state(&gen_state(&mut rng));
        let once = engine.state();
        assert_state_valid(&once, seed);
        engine.apply_state(&once);
        let twice = engine.state();
        assert_same_observable(&once, &twice, seed);
    }
}

#[test]
fn property_apply_state_reflects_sanitized_input() {
    let engine = AudioEngine::new();
    for seed in 0..SEEDS {
        let mut rng = PropRng::new(0xC0FF_EE00 ^ seed);
        let mut requested = engine.state();
        requested.output_muted = rng.boolean();
        requested.input_gain_db = rng.any_f32();
        requested.output_gain_db = rng.any_f32();
        requested.delay = std::array::from_fn(|_| rng.any_f32());
        requested.reverb = std::array::from_fn(|_| rng.any_f32());
        requested.distortion = std::array::from_fn(|_| rng.any_f32());
        requested.modulation = std::array::from_fn(|_| rng.any_f32());
        requested.pitch_semitones = rng.any_f32();
        requested.vocal = std::array::from_fn(|_| rng.any_f32());
        requested.eq_bands = (0..rng.below(6)).map(|_| gen_band(&mut rng)).collect();
        for i in (1..requested.chain.len()).rev() {
            let j = rng.below(i as u64 + 1) as usize;
            requested.chain.swap(i, j);
        }
        requested.enabled = requested
            .chain
            .iter()
            .map(|name| (name.clone(), rng.boolean()))
            .collect();
        requested.automation = gen_automation(&mut rng);

        engine.apply_state(&requested);
        let observed = engine.state();
        assert_state_valid(&observed, seed);
        assert_same_observable(&observed, &requested.sanitized(), seed);
    }
}

#[test]
fn property_state_output_serializes_and_passes_validation() {
    let engine = AudioEngine::new();
    for seed in 0..SEEDS {
        let mut rng = PropRng::new(0x000A_11CE_0000 ^ seed);
        engine.apply_state(&gen_state(&mut rng));
        let snapshot = engine.state();
        assert_state_valid(&snapshot, seed);
        assert_same_observable(&snapshot, &snapshot.sanitized(), seed);

        let text = serde_json::to_string(&snapshot).expect("state serializes");
        let back: AppState = serde_json::from_str(&text).expect("state deserializes");
        assert_same_observable(&snapshot, &back, seed);
        assert_state_valid(&back, seed);
    }
}

#[test]
fn property_extreme_values_are_rejected_or_finite() {
    let engine = AudioEngine::new();
    for seed in 0..SEEDS {
        let mut rng = PropRng::new(0xF00D_0000 ^ seed);
        let hostile = AppState {
            input_gain_db: rng.edge_f32(),
            output_gain_db: rng.edge_f32(),
            output_muted: rng.boolean(),
            chain: match rng.below(4) {
                0 => Vec::new(),
                1 => vec![String::new(); 12],
                2 => vec!["x".repeat(65_536)],
                _ => (0..12).map(|_| gen_string(&mut rng)).collect(),
            },
            enabled: BTreeMap::from([
                (String::new(), true),
                ("x".repeat(65_536), false),
                ("gain".to_string(), rng.boolean()),
            ]),
            delay: std::array::from_fn(|_| rng.edge_f32()),
            reverb: std::array::from_fn(|_| rng.edge_f32()),
            distortion: std::array::from_fn(|_| rng.edge_f32()),
            modulation: std::array::from_fn(|_| rng.edge_f32()),
            pitch_semitones: rng.edge_f32(),
            eq_bands: vec![
                EqBandInfo {
                    kind: i32::MIN,
                    frequency: f32::NAN,
                    q: f32::NEG_INFINITY,
                    gain_db: f32::MAX,
                    enabled: true,
                },
                EqBandInfo {
                    kind: i32::MAX,
                    frequency: f64::MAX as f32,
                    q: f64::MIN as f32,
                    gain_db: f32::MIN,
                    enabled: false,
                },
            ],
            vocal: std::array::from_fn(|_| rng.edge_f32()),
            automation: AutomationState {
                bpm: rng.edge_f32(),
                routes: (0..40)
                    .map(|_| AutomationRouteState {
                        target: "x".repeat(1 << 16),
                        shape: rng.edge_f32() as i32,
                        rate_hz: rng.edge_f32(),
                        depth: rng.edge_f32(),
                        phase: rng.edge_f32(),
                        enabled: rng.boolean(),
                        bpm_division: rng.edge_f32() as i32,
                    })
                    .collect(),
            },
        };
        engine.apply_state(&hostile);
        let snapshot = engine.state();
        assert_state_valid(&snapshot, seed);
        assert_eq!(snapshot.chain.len(), EFFECTS.len(), "seed {seed}");
    }
}

#[test]
fn property_chain_order_and_bypass_flags_survive_round_trip() {
    let engine = AudioEngine::new();
    for seed in 0..SEEDS {
        let mut rng = PropRng::new(0xBEEF_0000 ^ seed);
        engine.apply_state(&AppState::default());

        let mut chain: Vec<String> = EFFECTS.iter().map(|s| s.to_string()).collect();
        for i in (1..chain.len()).rev() {
            let j = rng.below(i as u64 + 1) as usize;
            chain.swap(i, j);
        }
        let enabled: BTreeMap<String, bool> = chain
            .iter()
            .map(|name| (name.clone(), rng.boolean()))
            .collect();

        let mut state = engine.state();
        state.chain = chain.clone();
        state.enabled = enabled.clone();
        engine.apply_state(&state);

        let snapshot = engine.state();
        assert_eq!(snapshot.chain, chain, "seed {seed}: chain order");
        assert_eq!(snapshot.enabled, enabled, "seed {seed}: bypass flags");

        engine.apply_state(&snapshot);
        let again = engine.state();
        assert_eq!(again.chain, chain, "seed {seed}: chain order after reapply");
        assert_eq!(
            again.enabled, enabled,
            "seed {seed}: bypass flags after reapply"
        );
    }
}

#[test]
fn legacy_state_json_without_automation_still_loads() {
    let state = AppState::default();
    let mut value = serde_json::to_value(&state).expect("state to json");
    value
        .as_object_mut()
        .expect("state is an object")
        .remove("automation");
    let back: AppState = serde_json::from_value(value).expect("legacy json loads");
    assert_eq!(back.automation, AutomationState::default());
}
