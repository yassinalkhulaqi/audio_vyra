use super::*;

impl AudioEngine {
    /// Parse and route raw MIDI bytes through the control map.
    pub fn handle_midi(&self, bytes: &[u8]) -> MidiRoute {
        let events = match self.midi_parser.lock() {
            Ok(mut parser) => parser.push_slice(bytes),
            Err(_) => return MidiRoute::default(),
        };
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let (Ok(map), Ok(mut router)) = (self.control_map.lock(), self.midi_router.lock()) else {
            return MidiRoute::default();
        };
        let mut route = MidiRoute::default();
        for event in events {
            let part = router.route(event, &map, now_ms);
            route.bindings.extend(part.bindings);
            if part.tap_tempo.is_some() {
                route.tap_tempo = part.tap_tempo;
            }
            if part.transport.is_some() {
                route.transport = part.transport;
            }
        }
        route
    }

    /// Arm MIDI learn for a parameter target.
    pub fn midi_learn(&self, target: &str) -> bool {
        match self.midi_router.lock() {
            Ok(mut router) => {
                router.start_learn(target);
                true
            }
            Err(_) => false,
        }
    }

    pub fn midi_cancel_learn(&self) -> bool {
        match self.midi_router.lock() {
            Ok(mut router) => {
                router.cancel_learn();
                true
            }
            Err(_) => false,
        }
    }

    pub fn midi_tempo(&self) -> f32 {
        self.midi_router
            .lock()
            .map(|router| router.tempo().bpm())
            .unwrap_or(120.0)
    }

    pub fn control_bindings(&self) -> Vec<ControlBinding> {
        self.control_map
            .lock()
            .map(|m| m.bindings().to_vec())
            .unwrap_or_default()
    }

    pub fn bind_control(
        &self,
        channel: u8,
        controller: u8,
        target: &str,
        min: f32,
        max: f32,
    ) -> bool {
        match target {
            "gain_db" | "output_gain_db" | "pitch" => {}
            _ => return false,
        }
        if let Ok(mut map) = self.control_map.lock() {
            map.add(ControlBinding::new(channel, controller, target, min, max))
        } else {
            false
        }
    }

    pub fn unbind_control(&self, channel: u8, controller: u8) -> bool {
        self.control_map
            .lock()
            .map(|mut m| m.remove_exact(channel, controller))
            .unwrap_or(false)
    }

    pub fn clear_controls(&self) {
        if let Ok(mut map) = self.control_map.lock() {
            map.clear();
        }
    }

    pub fn send_control(&self, channel: u8, controller: u8, value: f32) -> usize {
        let message = ControlMessage::new(channel, controller, value);
        let applied = match self.control_map.lock() {
            Ok(map) => map.apply(&message),
            Err(_) => return 0,
        };
        for (target, value) in &applied {
            match target.as_str() {
                "gain_db" => self.set_input_gain_db(*value),
                "output_gain_db" => self.set_output_gain_db(*value),
                "pitch" => self.set_pitch_semitones(*value),
                _ => {}
            }
        }
        applied.len()
    }
}
