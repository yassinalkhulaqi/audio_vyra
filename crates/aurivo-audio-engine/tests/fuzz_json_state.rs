//! Deterministic fuzz: feed arbitrary JSON into `apply_state`.
//!
//! No panics; no non-finite values in resulting `AppState`; the engine stays
//! usable afterwards. Requires no external `rand`; a tiny xorshift PRNG keeps
//! CI reproducible.

use aurivo_audio_engine::{AppState, AudioEngine};

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn byte(&mut self) -> u8 {
        (self.next() & 0xff) as u8
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
}

fn gen_json(rng: &mut Rng, depth: u32) -> serde_json::Value {
    use serde_json::Value;
    if depth == 0 {
        return match rng.below(5) {
            0 => Value::Null,
            1 => Value::Bool(rng.below(2) == 0),
            2 => Value::Number((rng.next() as i64).into()),
            3 => number(rng),
            _ => Value::String(random_string(rng)),
        };
    }
    match rng.below(8) {
        0 => Value::Null,
        1 => Value::Bool(rng.below(2) == 0),
        2 => Value::Number((rng.next() as i64).into()),
        3 => number(rng),
        4 => Value::String(random_string(rng)),
        5 => Value::Array(
            (0..rng.below(5))
                .map(|_| gen_json(rng, depth - 1))
                .collect(),
        ),
        _ => {
            let mut obj = serde_json::Map::new();
            for _ in 0..rng.below(6) {
                obj.insert(random_string(rng), gen_json(rng, depth - 1));
            }
            Value::Object(obj)
        }
    }
}

fn number(rng: &mut Rng) -> serde_json::Value {
    // Finite f64s only; serde_json::Number rejects non-finite anyway.
    let bits = rng.next();
    let f = match bits % 6 {
        0 => f32::MAX as f64,
        1 => -(f32::MAX as f64),
        2 => 1e308,
        3 => -1e308,
        4 => 0.0,
        _ => (bits as i64) as f64 / 3.0,
    };
    serde_json::Number::from_f64(f)
        .map(serde_json::Value::Number)
        .unwrap_or(serde_json::Value::Null)
}

fn random_string(rng: &mut Rng) -> String {
    // Include keys that collide with real AppState fields sometimes.
    const KEYS: &[&str] = &[
        "gain_db",
        "input_gain_db",
        "output_gain_db",
        "delay",
        "reverb",
        "eq_bands",
        "chain",
        "enabled",
        "vocal",
        "distortion",
        "modulation",
        "pitch_semitones",
        "kind",
        "frequency",
        "q",
        "limiter",
        "version",
        "name",
    ];
    if rng.below(3) == 0 {
        return KEYS[rng.below(KEYS.len() as u64) as usize].to_string();
    }
    let len = rng.below(8) as usize;
    (0..len)
        .map(|_| {
            let b = rng.byte();
            (b'a' + (b % 26)) as char
        })
        .collect()
}

fn assert_state_finite(s: &AppState) {
    let finite = s.input_gain_db.is_finite()
        && s.output_gain_db.is_finite()
        && s.pitch_semitones.is_finite()
        && s.delay.iter().all(|v| v.is_finite())
        && s.reverb.iter().all(|v| v.is_finite())
        && s.distortion.iter().all(|v| v.is_finite())
        && s.modulation.iter().all(|v| v.is_finite())
        && s.vocal.iter().all(|v| v.is_finite())
        && s.eq_bands
            .iter()
            .all(|b| b.frequency.is_finite() && b.q.is_finite() && b.gain_db.is_finite());
    assert!(finite, "non-finite in state: {s:?}");
}

#[test]
fn fuzz_random_json_into_apply_state_never_panics_or_poisons() {
    let engine = AudioEngine::new();
    let mut rng = Rng(0x9e3779b97f4a7c15);

    for _ in 0..4000 {
        let value = gen_json(&mut rng, 4);
        let text = serde_json::to_string(&value).unwrap();

        // Only proceed if it deserialises; hostile-but-valid input must be safe.
        if let Ok(state) = serde_json::from_str::<AppState>(&text) {
            engine.apply_state(&state); // must not panic
            assert_state_finite(&engine.state());
        }
    }

    // Engine still yields a fully finite state after hostile inputs.
    assert_state_finite(&engine.state());
}

#[test]
fn fuzz_random_json_strings_never_panic() {
    let engine = AudioEngine::new();
    let mut rng = Rng(0xd1b54a32d192ed03);

    for _ in 0..4000 {
        let len = rng.below(64) as usize;
        let s: String = (0..len).map(|_| rng.byte() as char).collect();
        // Invalid UTF-8/JSON simply fails to parse; never panics.
        if let Ok(state) = serde_json::from_str::<AppState>(&s) {
            engine.apply_state(&state);
            assert_state_finite(&engine.state());
        }
    }
}
