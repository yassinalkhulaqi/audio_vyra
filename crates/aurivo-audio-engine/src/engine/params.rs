use super::*;
use aurivo_dsp::rt_param::{snapshot as param_snapshot, update as param_update};

impl AudioEngine {
    /// Set stereo width on two-channel output (0 = dual mono, 1 = wide).
    pub fn set_stereo_width(&self, width: f32) {
        if let Ok(mut widener) = self.stereo_widener.lock() {
            widener.set_width(width);
        }
    }

    pub fn stereo_width(&self) -> f32 {
        self.stereo_widener
            .lock()
            .map(|widener| widener.width())
            .unwrap_or(0.0)
    }

    pub fn levels(&self) -> LevelMeter {
        LevelMeter {
            peak: self.meter.peak(),
            rms: self.meter.rms(),
            clipped: self.meter.clipped(),
        }
    }
    pub fn reset_clip(&self) {
        self.meter.reset_clip();
    }
    pub fn set_input_gain_db(&self, db: f32) {
        self.gain.store(db.to_bits(), Ordering::Relaxed);
    }

    pub fn input_gain_db(&self) -> f32 {
        f32::from_bits(self.gain.load(Ordering::Relaxed))
    }

    pub fn set_delay(&self, time_ms: f32, feedback: f32, mix: f32, damp: f32) {
        param_update(
            &self.delay,
            DelayParams {
                time_ms,
                feedback,
                mix,
                damp,
            },
        );
    }

    pub fn delay_params(&self) -> (f32, f32, f32, f32) {
        let p = param_snapshot(&self.delay);
        (p.time_ms, p.feedback, p.mix, p.damp)
    }

    pub fn set_reverb(&self, room_size: f32, damp: f32, wet: f32, dry: f32) {
        param_update(
            &self.reverb,
            ReverbParams {
                room_size,
                damp,
                wet,
                dry,
            },
        );
    }

    pub fn reverb_params(&self) -> (f32, f32, f32, f32) {
        let p = param_snapshot(&self.reverb);
        (p.room_size, p.damp, p.wet, p.dry)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn set_distortion(
        &self,
        mode: i32,
        drive_db: f32,
        tone: f32,
        mix: f32,
        downsample: f32,
        bit_depth: f32,
    ) {
        param_update(
            &self.distortion,
            DistortionParams {
                mode: aurivo_dsp::validate::safe_mode(mode, 2),
                drive_db,
                tone,
                mix,
                downsample,
                bit_depth,
            },
        );
    }

    pub fn distortion_params(&self) -> (i32, f32, f32, f32, f32, f32) {
        let p = param_snapshot(&self.distortion);
        (p.mode, p.drive_db, p.tone, p.mix, p.downsample, p.bit_depth)
    }

    pub fn set_modulation(&self, mode: i32, rate_hz: f32, depth: f32, feedback: f32, mix: f32) {
        param_update(
            &self.modulation,
            ModulationParams {
                mode: aurivo_dsp::validate::safe_mode(mode, 3),
                rate_hz,
                depth,
                feedback,
                mix,
            },
        );
    }

    pub fn modulation_params(&self) -> (i32, f32, f32, f32, f32) {
        let p = param_snapshot(&self.modulation);
        (p.mode, p.rate_hz, p.depth, p.feedback, p.mix)
    }

    pub fn set_eq_band(
        &self,
        index: usize,
        kind: i32,
        frequency: f32,
        q: f32,
        gain_db: f32,
        enabled: bool,
    ) {
        eq_ops::set_band(
            &self.eq,
            index,
            EqBand {
                kind: EqFilterKind::from_i32(kind),
                frequency,
                q,
                gain_db,
                enabled,
            },
        );
    }

    pub fn add_eq_band(&self, kind: i32, frequency: f32, q: f32, gain_db: f32) {
        eq_ops::add_band(
            &self.eq,
            EqBand {
                kind: EqFilterKind::from_i32(kind),
                frequency,
                q,
                gain_db,
                enabled: true,
            },
        );
    }

    pub fn remove_eq_band(&self, index: usize) {
        eq_ops::remove_band(&self.eq, index);
    }

    pub fn eq_bands(&self) -> Vec<EqBandInfo> {
        eq_ops::snapshot(&self.eq)
            .into_iter()
            .map(|b| EqBandInfo {
                kind: b.kind.as_i32(),
                frequency: b.frequency,
                q: b.q,
                gain_db: b.gain_db,
                enabled: b.enabled,
            })
            .collect()
    }

    pub fn set_pitch_semitones(&self, semitones: f32) {
        PitchShifter::set_semitones_shared(&self.pitch, semitones);
    }

    pub fn pitch_semitones(&self) -> f32 {
        f32::from_bits(self.pitch.load(Ordering::Relaxed))
    }

    pub fn spectrum(&self) -> Vec<f32> {
        SpectrumAnalyzer::snapshot(&self.spectrum)
    }

    pub fn set_output_gain_db(&self, db: f32) {
        let db = crate::params::clamp("output_gain_db", db);
        self.output_gain
            .store(10f32.powf(db / 20.0).to_bits(), Ordering::Relaxed);
    }

    pub fn output_gain_db(&self) -> f32 {
        let gain = f32::from_bits(self.output_gain.load(Ordering::Relaxed));
        if !gain.is_finite() || gain <= 0.0 {
            return -120.0;
        }
        let db = 20.0 * gain.log10();
        if db.is_finite() {
            crate::params::clamp("output_gain_db", db)
        } else {
            -120.0
        }
    }

    pub fn set_output_muted(&self, muted: bool) {
        self.output_muted.store(muted, Ordering::Relaxed);
    }

    pub fn is_output_muted(&self) -> bool {
        self.output_muted.load(Ordering::Relaxed)
    }

    pub fn set_vocal(&self, mode: i32, carrier_hz: f32, vowel: f32, depth: f32, mix: f32) {
        param_update(
            &self.vocal,
            VocalParams {
                mode: aurivo_dsp::validate::safe_mode(mode, 3),
                carrier_hz,
                vowel,
                depth,
                mix,
            },
        );
    }

    pub fn vocal_params(&self) -> (i32, f32, f32, f32, f32) {
        let p = param_snapshot(&self.vocal);
        (p.mode, p.carrier_hz, p.vowel, p.depth, p.mix)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_gain_rejects_hostile_db_values() {
        let engine = AudioEngine::new();
        for db in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1e9, -1e9] {
            engine.set_output_gain_db(db);
            let stored = engine.output_gain_db();
            assert!(stored.is_finite(), "{db} -> {stored}");
            assert!((-24.0..=24.0).contains(&stored), "{db} -> {stored}");
            let linear = f32::from_bits(engine.output_gain.load(Ordering::Relaxed));
            assert!(linear.is_finite() && linear > 0.0, "{db} -> {linear}");
        }
    }

    #[test]
    fn output_gain_db_has_a_finite_floor_at_zero_gain() {
        let engine = AudioEngine::new();
        for bits in [0f32, -0.0, f32::NAN, f32::INFINITY] {
            engine.output_gain.store(bits.to_bits(), Ordering::Relaxed);
            assert_eq!(engine.output_gain_db(), -120.0);
        }
    }

    #[test]
    fn state_captures_the_values_written_by_control_side_setters() {
        let engine = AudioEngine::new();
        engine.set_delay(420.0, 0.5, 0.4, 0.3);
        engine.set_reverb(0.7, 0.2, 0.4, 0.8);
        engine.set_distortion(1, 6.0, 0.5, 0.4, 2.0, 12.0);
        engine.set_modulation(2, 3.0, 0.5, 0.4, 0.6);
        engine.set_vocal(1, 120.0, 2.0, 0.5, 0.7);
        let state = engine.state();
        assert_eq!(state.delay, [420.0, 0.5, 0.4, 0.3]);
        assert_eq!(state.reverb, [0.7, 0.2, 0.4, 0.8]);
        assert_eq!(state.distortion, [1.0, 6.0, 0.5, 0.4, 2.0, 12.0]);
        assert_eq!(state.modulation, [2.0, 3.0, 0.5, 0.4, 0.6]);
        assert_eq!(state.vocal, [1.0, 120.0, 2.0, 0.5, 0.7]);
    }
}
