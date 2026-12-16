use super::*;
use crate::state::AppState;

impl AudioEngine {
    pub fn state(&self) -> AppState {
        let d = self.delay_params();
        let r = self.reverb_params();
        let x = self.distortion_params();
        let m = self.modulation_params();
        let v = self.vocal_params();
        let mut s = AppState::default();
        s.chain = self.effect_names();
        s.enabled = s
            .chain
            .iter()
            .map(|n| (n.clone(), self.effect_enabled(n)))
            .collect();
        s.input_gain_db = f32::from_bits(self.gain.load(Ordering::Relaxed));
        s.output_gain_db = self.output_gain_db();
        s.output_muted = self.is_output_muted();
        s.delay = [d.0, d.1, d.2, d.3];
        s.reverb = [r.0, r.1, r.2, r.3];
        s.distortion = [x.0 as f32, x.1, x.2, x.3, x.4, x.5];
        s.modulation = [m.0 as f32, m.1, m.2, m.3, m.4];
        s.pitch_semitones = self.pitch_semitones();
        s.eq_bands = self.eq_bands();
        s.vocal = [v.0 as f32, v.1, v.2, v.3, v.4];
        // Some setters store raw values (e.g. input gain) straight into atomics;
        // clamp and drop non-finite ones so the snapshot is always JSON-safe.
        s.sanitized()
    }

    pub fn apply_state(&self, s: &AppState) {
        let s = s.sanitized();
        if !s.chain.is_empty() {
            self.reorder_effects(&s.chain);
        }
        for (name, enabled) in &s.enabled {
            self.set_effect_enabled(name, *enabled);
        }
        self.set_input_gain_db(s.input_gain_db);
        self.set_output_gain_db(s.output_gain_db);
        self.set_output_muted(s.output_muted);
        let d = &s.delay;
        self.set_delay(d[0], d[1], d[2], d[3]);
        let r = &s.reverb;
        self.set_reverb(r[0], r[1], r[2], r[3]);
        let x = &s.distortion;
        self.set_distortion(x[0] as i32, x[1], x[2], x[3], x[4], x[5]);
        let m = &s.modulation;
        self.set_modulation(m[0] as i32, m[1], m[2], m[3], m[4]);
        self.set_pitch_semitones(s.pitch_semitones);
        let current = self.eq_bands().len();
        let target = s.eq_bands.len();
        for i in (target..current).rev() {
            self.remove_eq_band(i);
        }
        for b in s.eq_bands.iter().skip(current) {
            self.add_eq_band(b.kind, b.frequency, b.q, b.gain_db);
        }
        for (i, b) in s.eq_bands.iter().enumerate() {
            self.set_eq_band(i, b.kind, b.frequency, b.q, b.gain_db, b.enabled);
        }
        let v = &s.vocal;
        self.set_vocal(v[0] as i32, v[1], v[2], v[3], v[4]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_round_trips_through_json() {
        let engine = AudioEngine::new();
        engine.set_input_gain_db(6.5);
        engine.set_delay(250.0, 0.4, 0.3, 0.2);
        let state = engine.state();
        assert!(state.input_gain_db.is_finite());
        assert!(state.delay.iter().all(|v| v.is_finite()));
        let text = serde_json::to_string(&state).unwrap();
        assert!(!text.contains("null"), "{text}");
        let back: AppState = serde_json::from_str(&text).unwrap();
        assert_eq!(back.input_gain_db, state.input_gain_db);
        assert_eq!(back.delay, state.delay);
        assert_eq!(back.chain, state.chain);
    }

    #[test]
    fn state_sanitizes_a_non_finite_input_gain() {
        let engine = AudioEngine::new();
        engine.set_input_gain_db(f32::NAN);
        let state = engine.state();
        assert!(state.input_gain_db.is_finite(), "{}", state.input_gain_db);
    }
}
