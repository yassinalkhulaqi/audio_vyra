use super::*;

impl AudioEngine {
    pub fn automation_routes(&self) -> Vec<(String, i32, f32, f32, bool)> {
        self.automation
            .lock()
            .map(|bank| (&*bank).into())
            .unwrap_or_default()
    }

    /// Restore a parameter to the base captured when its route was created.
    fn restore_automation_base(&self, target: &str, base: f32) {
        match target {
            "gain_db" => self.set_input_gain_db(base),
            "output_gain_db" => self.set_output_gain_db(base),
            "pitch" => self.set_pitch_semitones(base),
            _ => {}
        }
    }

    /// Add the first route for `target`. Returns `false` for unsupported
    /// targets and for a target that is already automated: a second route
    /// would have to re-capture the already-modulated value as its base.
    pub fn add_automation(&self, target: &str, shape: i32, rate: f32, depth: f32) -> bool {
        let base = match target {
            "gain_db" => self.input_gain_db(),
            "output_gain_db" => self.output_gain_db(),
            "pitch" => self.pitch_semitones(),
            _ => return false,
        };
        let route = AutomationRoute::new(target, LfoShape::from_i32(shape), rate, depth);
        match self.automation.lock() {
            Ok(mut bank) => {
                if !bank.add(route) {
                    return false;
                }
            }
            Err(_) => return false,
        }
        if let Ok(mut bases) = self.automation_base.lock() {
            // Keep the base captured when the first route was added.
            bases.entry(target.to_string()).or_insert(base);
        }
        true
    }

    /// Set the tempo shared by all BPM-synced automation routes.
    pub fn set_automation_bpm(&self, bpm: f32) {
        if let Ok(mut bank) = self.automation.lock() {
            bank.set_bpm(bpm);
        }
    }

    pub fn automation_bpm(&self) -> f32 {
        self.automation
            .lock()
            .map(|bank| bank.bpm())
            .unwrap_or(120.0)
    }

    /// `-1` selects free-running rate; 0..5 select Whole..DottedEighth.
    pub fn sync_automation_to_bpm(&self, target: &str, division: i32) -> bool {
        let division = match division {
            -1 => None,
            0 => Some(BpmDivision::Whole),
            1 => Some(BpmDivision::Half),
            2 => Some(BpmDivision::Quarter),
            3 => Some(BpmDivision::Eighth),
            4 => Some(BpmDivision::Sixteenth),
            5 => Some(BpmDivision::DottedEighth),
            _ => return false,
        };
        match self.automation.lock() {
            Ok(mut bank) => bank.sync_route(target, division),
            Err(_) => false,
        }
    }

    /// Per-route sync state for the UI: target, division index (-1 = free),
    /// and the effective LFO rate in Hz.
    pub fn automation_sync_info(&self) -> Vec<(String, i32, f32)> {
        match self.automation.lock() {
            Ok(bank) => bank
                .routes()
                .iter()
                .map(|route| {
                    let division = match route.bpm_division() {
                        None => -1,
                        Some(BpmDivision::Whole) => 0,
                        Some(BpmDivision::Half) => 1,
                        Some(BpmDivision::Quarter) => 2,
                        Some(BpmDivision::Eighth) => 3,
                        Some(BpmDivision::Sixteenth) => 4,
                        Some(BpmDivision::DottedEighth) => 5,
                        // Unknown future divisions fall back to free-rate -1.
                        Some(_) => -1,
                    };
                    (route.target.clone(), division, route.lfo.rate())
                })
                .collect(),
            Err(_) => Vec::new(),
        }
    }

    pub fn remove_automation(&self, target: &str) -> bool {
        let removed = match self.automation.lock() {
            Ok(mut bank) => bank.remove(target),
            Err(_) => return false,
        };
        if !removed {
            return false;
        }
        let base = self
            .automation_base
            .lock()
            .ok()
            .and_then(|mut bases| bases.remove(target));
        if let Some(base) = base {
            self.restore_automation_base(target, base);
        }
        true
    }

    pub fn clear_automation(&self) {
        if let Ok(mut bank) = self.automation.lock() {
            bank.clear();
        }
        let bases = match self.automation_base.lock() {
            Ok(mut map) => std::mem::take(&mut *map),
            Err(_) => BTreeMap::new(),
        };
        for (target, base) in bases {
            self.restore_automation_base(&target, base);
        }
    }

    pub fn tick_automation(&self, seconds: f32) {
        let offsets = match self.automation.lock() {
            Ok(mut bank) => bank.sample_all(seconds),
            Err(_) => return,
        };
        for (target, offset) in offsets {
            let base = self
                .automation_base
                .lock()
                .ok()
                .and_then(|b| b.get(&target).copied())
                .unwrap_or(0.0);
            match target.as_str() {
                "gain_db" => self.set_input_gain_db(base + offset),
                "output_gain_db" => self.set_output_gain_db(base + offset),
                "pitch" => self.set_pitch_semitones(base + offset),
                _ => {}
            }
        }
    }
}
