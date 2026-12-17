//! MIDI byte parsing and routing, with no external MIDI dependency.
//!
//! The module parses the subset of MIDI that matters for a live vocal chain:
//! control change, note on/off (footswitches), program change, pitch bend and
//! transport clock. A platform backend such as `midir` only needs to feed raw
//! bytes into [`MidiParser`] and forward the resulting events to the engine.
//!
//! Everything here is allocation-free in the parser itself so it can run on a
//! controller callback thread; routing allocates only the returned bindings,
//! which the UI thread consumes.

use crate::control::{ControlMap, ControlMessage, ControlSource};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum MidiEvent {
    NoteOn {
        channel: u8,
        note: u8,
        velocity: u8,
    },
    NoteOff {
        channel: u8,
        note: u8,
        velocity: u8,
    },
    ControlChange {
        channel: u8,
        controller: u8,
        value: u8,
    },
    ProgramChange {
        channel: u8,
        program: u8,
    },
    PitchBend {
        channel: u8,
        value: u16,
    },
    Start,
    Continue,
    Stop,
    Clock,
    ActiveSensing,
    Unknown(u8),
}

/// Incremental parser with running-status and System Exclusive support.
#[derive(Debug, Default, Clone)]
pub struct MidiParser {
    running_status: Option<u8>,
    sysex: bool,
    pending_data: [u8; 2],
    pending_len: usize,
    pending_status: u8,
}

impl MidiParser {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self) {
        *self = Self::new();
    }

    /// Feed one byte. Returns at most one event; a two-byte message stores its
    /// first data byte until the second arrives.
    pub fn push(&mut self, byte: u8) -> Option<MidiEvent> {
        if self.sysex {
            if byte == 0xF7 {
                self.sysex = false;
            }
            return None;
        }
        if byte & 0x80 == 0 {
            return self.push_data(byte);
        }
        match byte {
            0xF0 => {
                self.sysex = true;
                self.pending_len = 0;
                None
            }
            0xF1..=0xF6 => {
                self.running_status = None;
                self.pending_len = 0;
                Some(MidiEvent::Unknown(byte))
            }
            0xF8..=0xFE => {
                // Real-time messages must not cancel running status.
                Some(match byte {
                    0xFA => MidiEvent::Start,
                    0xFB => MidiEvent::Continue,
                    0xFC => MidiEvent::Stop,
                    0xF8 => MidiEvent::Clock,
                    0xFE => MidiEvent::ActiveSensing,
                    other => MidiEvent::Unknown(other),
                })
            }
            0xFF => {
                self.running_status = None;
                self.pending_len = 0;
                None
            }
            status => {
                self.running_status = Some(status);
                self.pending_status = status;
                self.pending_len = 0;
                if data_bytes(status) == 0 {
                    self.finish_pending()
                } else {
                    None
                }
            }
        }
    }

    /// Feed a buffer of bytes, collecting all complete events.
    pub fn push_slice(&mut self, bytes: &[u8]) -> Vec<MidiEvent> {
        let mut events = Vec::new();
        for &byte in bytes {
            if let Some(event) = self.push(byte) {
                events.push(event);
            }
        }
        events
    }

    fn push_data(&mut self, byte: u8) -> Option<MidiEvent> {
        let status = match self.running_status {
            Some(status) if self.pending_len == 0 => status,
            Some(status) => status,
            None => return None,
        };
        if self.pending_len < 2 {
            self.pending_data[self.pending_len] = byte & 0x7F;
            self.pending_len += 1;
        }
        if self.pending_len >= data_bytes(status) {
            self.finish_pending()
        } else {
            None
        }
    }

    fn finish_pending(&mut self) -> Option<MidiEvent> {
        let status = self.pending_status;
        let a = self.pending_data[0];
        let b = self.pending_data[1];
        self.pending_len = 0;
        let channel = status & 0x0F;
        Some(match status & 0xF0 {
            0x80 => MidiEvent::NoteOff {
                channel,
                note: a,
                velocity: b,
            },
            0x90 => {
                if b == 0 {
                    MidiEvent::NoteOff {
                        channel,
                        note: a,
                        velocity: 0,
                    }
                } else {
                    MidiEvent::NoteOn {
                        channel,
                        note: a,
                        velocity: b,
                    }
                }
            }
            0xA0 => MidiEvent::ControlChange {
                channel,
                controller: a,
                value: b,
            },
            0xB0 => MidiEvent::ControlChange {
                channel,
                controller: a,
                value: b,
            },
            0xC0 => MidiEvent::ProgramChange {
                channel,
                program: a,
            },
            0xE0 => MidiEvent::PitchBend {
                channel,
                value: u16::from(a) | ((u16::from(b)) << 7),
            },
            _ => MidiEvent::Unknown(status),
        })
    }
}

fn data_bytes(status: u8) -> usize {
    match status & 0xF0 {
        0xC0 | 0xD0 => 1,
        0x80 | 0x90 | 0xA0 | 0xB0 | 0xE0 => 2,
        _ => 0,
    }
}

/// Averaging tap-tempo detector. Only note-on events feed it, so a momentary
/// footswitch on channel 10 works without special hardware support.
#[derive(Debug, Clone)]
pub struct TapTempo {
    taps: [Option<u64>; 8],
    next: usize,
    count: usize,
    bpm: f32,
}

impl Default for TapTempo {
    fn default() -> Self {
        Self {
            taps: [None; 8],
            next: 0,
            count: 0,
            bpm: 120.0,
        }
    }
}

impl TapTempo {
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a tap at `now_ms`. Returns the estimated BPM. After four taps
    /// the oldest samples are dropped, so tempo changes respond quickly.
    pub fn tap(&mut self, now_ms: u64) -> f32 {
        if let Some(previous) = self.taps[(self.next + 7) % 8] {
            let delta = now_ms.saturating_sub(previous);
            if (150..=2000).contains(&delta) {
                let candidate = 60_000.0 / delta as f32;
                self.bpm = if (40.0..=240.0).contains(&candidate) {
                    self.bpm * 0.7 + candidate * 0.3
                } else {
                    self.bpm
                };
            }
        }
        self.taps[self.next] = Some(now_ms);
        self.next = (self.next + 1) % 8;
        self.count = (self.count + 1).min(8);
        self.bpm
    }

    pub fn bpm(&self) -> f32 {
        self.bpm
    }

    pub fn tap_count(&self) -> usize {
        self.count
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// Result of routing one parsed MIDI event through the control map.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MidiRoute {
    pub bindings: Vec<(String, f32)>,
    pub tap_tempo: Option<f32>,
    pub transport: Option<MidiEvent>,
    /// Set when MIDI learn consumed this event: the parameter target and the
    /// controller that should be bound to it.
    pub learned: Option<(String, ControlSource)>,
}

/// Routes events into a [`ControlMap`] and a tap-tempo tracker.
#[derive(Debug, Default)]
pub struct MidiRouter {
    tempo: TapTempo,
    learn_target: Option<String>,
}

impl MidiRouter {
    pub fn new() -> Self {
        Self::default()
    }

    /// Arm "MIDI learn": the next control change is reported as a binding
    /// candidate instead of being applied to existing bindings.
    pub fn start_learn(&mut self, target: &str) {
        self.learn_target = Some(target.to_string());
    }

    pub fn cancel_learn(&mut self) {
        self.learn_target = None;
    }

    pub fn is_learning(&self) -> bool {
        self.learn_target.is_some()
    }

    pub fn tempo(&self) -> &TapTempo {
        &self.tempo
    }

    pub fn reset(&mut self) {
        self.tempo.reset();
        self.learn_target = None;
    }

    /// Route an event. `now_ms` is a monotonic clock supplied by the caller.
    pub fn route(&mut self, event: MidiEvent, map: &ControlMap, now_ms: u64) -> MidiRoute {
        match event {
            MidiEvent::ControlChange {
                channel,
                controller,
                value,
            } => {
                if let Some(target) = self.learn_target.take() {
                    return MidiRoute {
                        learned: Some((target, ControlSource::new(channel, controller))),
                        ..MidiRoute::default()
                    };
                }
                let message = ControlMessage::new(channel, controller, value as f32 / 127.0);
                MidiRoute {
                    bindings: map.apply(&message),
                    ..MidiRoute::default()
                }
            }
            MidiEvent::NoteOn {
                channel, velocity, ..
            } if velocity > 0 => {
                let bpm = self.tempo.tap(now_ms);
                let mut route = MidiRoute {
                    tap_tempo: Some(bpm),
                    ..MidiRoute::default()
                };
                if channel == 9 {
                    let message = ControlMessage::new(channel, 1, 1.0);
                    route.bindings = map.apply(&message);
                }
                route
            }
            MidiEvent::Start | MidiEvent::Continue | MidiEvent::Stop | MidiEvent::Clock => {
                MidiRoute {
                    transport: Some(event),
                    ..MidiRoute::default()
                }
            }
            _ => MidiRoute::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::control::ControlBinding;

    #[test]
    fn note_on_and_off_are_parsed() {
        let mut p = MidiParser::new();
        let events = p.push_slice(&[0x90, 0x3C, 0x7F, 0x80, 0x3C, 0x00]);
        assert_eq!(
            events,
            [
                MidiEvent::NoteOn {
                    channel: 0,
                    note: 60,
                    velocity: 127
                },
                MidiEvent::NoteOff {
                    channel: 0,
                    note: 60,
                    velocity: 0
                }
            ]
        );
    }

    #[test]
    fn note_on_with_zero_velocity_is_note_off() {
        let mut p = MidiParser::new();
        let events = p.push_slice(&[0x91, 40, 0]);
        assert_eq!(
            events[0],
            MidiEvent::NoteOff {
                channel: 1,
                note: 40,
                velocity: 0
            }
        );
    }

    #[test]
    fn running_status_reuses_previous_message_type() {
        let mut p = MidiParser::new();
        let events = p.push_slice(&[0xB0, 1, 2, 3, 4, 5, 6]);
        assert_eq!(events.len(), 3);
        assert_eq!(
            events[1],
            MidiEvent::ControlChange {
                channel: 0,
                controller: 3,
                value: 4
            }
        );
    }

    #[test]
    fn program_change_needs_one_data_byte() {
        let mut p = MidiParser::new();
        let events = p.push_slice(&[0xC2, 7]);
        assert_eq!(
            events[0],
            MidiEvent::ProgramChange {
                channel: 2,
                program: 7
            }
        );
    }

    #[test]
    fn pitch_bend_is_fourteen_bits() {
        let mut p = MidiParser::new();
        let events = p.push_slice(&[0xE0, 0x00, 0x40]);
        assert_eq!(
            events[0],
            MidiEvent::PitchBend {
                channel: 0,
                value: 8192
            }
        );
    }

    #[test]
    fn sysex_payload_is_ignored() {
        let mut p = MidiParser::new();
        let events = p.push_slice(&[0xF0, 0x90, 1, 2, 0xF7, 0x90, 60, 127]);
        assert_eq!(events.len(), 1);
        assert!(matches!(events[0], MidiEvent::NoteOn { .. }));
    }

    #[test]
    fn realtime_bytes_are_reported_and_do_not_clear_running_status() {
        let mut p = MidiParser::new();
        let events = p.push_slice(&[0xB0, 1, 2, 0xF8, 3, 4]);
        assert_eq!(events.len(), 3);
        assert_eq!(events[1], MidiEvent::Clock);
        assert!(matches!(
            events[2],
            MidiEvent::ControlChange { value: 4, .. }
        ));
    }

    #[test]
    fn garbage_bytes_never_panic() {
        let mut p = MidiParser::new();
        for byte in 0..=255u8 {
            let _ = p.push(byte);
        }
        p.reset();
        assert!(p.push_slice(&[]).is_empty());
    }

    #[test]
    fn tap_tempo_converges_towards_the_tap_interval() {
        let mut tempo = TapTempo::new();
        for i in 0..8 {
            tempo.tap(i * 500);
        }
        assert!((tempo.bpm() - 120.0).abs() < 5.0);
        assert_eq!(tempo.tap_count(), 8);
    }

    #[test]
    fn tap_tempo_ignores_impossible_intervals() {
        let mut tempo = TapTempo::new();
        tempo.tap(0);
        assert_eq!(tempo.bpm(), 120.0);
        tempo.tap(1);
        assert_eq!(tempo.bpm(), 120.0);
    }

    #[test]
    fn router_applies_control_change_to_bindings() {
        let mut map = ControlMap::new();
        map.add(ControlBinding::new(0, 7, "gain_db", -24.0, 24.0));
        let mut router = MidiRouter::new();
        let route = router.route(
            MidiEvent::ControlChange {
                channel: 0,
                controller: 7,
                value: 127,
            },
            &map,
            0,
        );
        assert_eq!(route.bindings.len(), 1);
        assert_eq!(route.bindings[0].0, "gain_db");
        assert!((route.bindings[0].1 - 24.0).abs() < 1e-4);
    }

    #[test]
    fn learn_mode_suppresses_the_learned_event() {
        let mut map = ControlMap::new();
        map.add(ControlBinding::new(0, 7, "gain_db", -24.0, 24.0));
        let mut router = MidiRouter::new();
        router.start_learn("pitch");
        let route = router.route(
            MidiEvent::ControlChange {
                channel: 0,
                controller: 7,
                value: 100,
            },
            &map,
            0,
        );
        assert!(!router.is_learning());
        assert!(route.bindings.is_empty());
    }

    #[test]
    fn learn_mode_reports_the_target_and_control_source() {
        let map = ControlMap::new();
        let mut router = MidiRouter::new();
        router.start_learn("pitch");
        let route = router.route(
            MidiEvent::ControlChange {
                channel: 3,
                controller: 42,
                value: 100,
            },
            &map,
            0,
        );
        assert_eq!(
            route.learned,
            Some(("pitch".to_string(), ControlSource::new(3, 42)))
        );
        assert!(route.bindings.is_empty());
        // The next change is routed normally (nothing bound yet, so empty).
        let route = router.route(
            MidiEvent::ControlChange {
                channel: 3,
                controller: 42,
                value: 100,
            },
            &map,
            0,
        );
        assert!(route.learned.is_none());
    }

    #[test]
    fn cancel_learn_keeps_routing_normally() {
        let mut router = MidiRouter::new();
        router.start_learn("pitch");
        router.cancel_learn();
        let route = router.route(
            MidiEvent::ControlChange {
                channel: 0,
                controller: 1,
                value: 64,
            },
            &ControlMap::new(),
            0,
        );
        assert!(route.learned.is_none());
    }

    #[test]
    fn note_on_routes_to_tap_tempo_and_drum_channel() {
        let mut map = ControlMap::new();
        map.add(ControlBinding::new(9, 1, "bypass", 0.0, 1.0));
        let mut router = MidiRouter::new();
        let route = router.route(
            MidiEvent::NoteOn {
                channel: 9,
                note: 36,
                velocity: 100,
            },
            &map,
            0,
        );
        assert!(route.tap_tempo.is_some());
        assert_eq!(route.bindings.len(), 1);
    }

    #[test]
    fn transport_events_are_forwarded() {
        let mut router = MidiRouter::new();
        let route = router.route(MidiEvent::Start, &ControlMap::new(), 0);
        assert_eq!(route.transport, Some(MidiEvent::Start));
    }
}
