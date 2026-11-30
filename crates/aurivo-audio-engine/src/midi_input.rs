//! Real MIDI device input.
//!
//! The transport-agnostic parser and control routing already live in
//! [`crate::midi`]; this module only bridges an OS MIDI backend (`midir`)
//! into it. Raw bytes are delivered on `midir`'s own thread — never on the
//! audio render thread — so feeding [`crate::AudioEngine::handle_midi`] does
//! not run inside the real-time callback. No allocation happens in the audio
//! callback as a result.
//!
//! On machines with no MIDI hardware, [`list_inputs`] returns an empty list
//! and [`connect`] returns an error; nothing panics.

use std::sync::Arc;

/// OS MIDI input backend name shown to the system.
const CLIENT_NAME: &str = "AURIVO";
const PORT_NAME: &str = "aurivo-input";

/// Names of available MIDI input ports. Empty when none / unsupported.
pub fn list_inputs() -> Vec<String> {
    let midi_in = match midir::MidiInput::new(CLIENT_NAME) {
        Ok(m) => m,
        Err(_) => return Vec::new(),
    };
    midi_in
        .ports()
        .iter()
        .map(|p| {
            midi_in
                .port_name(p)
                .unwrap_or_else(|_| "Unknown".to_string())
        })
        .collect()
}

/// Number of available MIDI input ports.
pub fn input_count() -> usize {
    list_inputs().len()
}

/// Connect to MIDI input port `port_index`. `on_bytes` is called on `midir`'s
/// thread for every received message. Returns a connection handle; dropping it
/// disconnects. Errors (no such port, backend error) are returned, never
/// panicked.
pub fn connect<F>(port_index: usize, on_bytes: F) -> Result<midir::MidiInputConnection<()>, String>
where
    F: FnMut(&[u8]) + Send + 'static,
{
    let midi_in = midir::MidiInput::new(CLIENT_NAME).map_err(|e| e.to_string())?;
    let ports = midi_in.ports();
    let port = ports
        .get(port_index)
        .ok_or_else(|| format!("no MIDI input port at index {port_index}"))?;
    let on_bytes = Arc::new(std::sync::Mutex::new(on_bytes));
    midi_in
        .connect(
            port,
            PORT_NAME,
            move |_timestamp, bytes, _data| {
                if let Ok(mut cb) = on_bytes.lock() {
                    cb(bytes);
                }
            },
            (),
        )
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_inputs_never_panics_and_matches_count() {
        let inputs = list_inputs();
        assert_eq!(inputs.len(), input_count());
    }

    #[test]
    fn connect_invalid_port_returns_error_not_panic() {
        // High index cannot exist; must be Err, never panic.
        let result = connect(usize::MAX, |_| {});
        assert!(result.is_err());
    }
}
