//! MIDI input/output using midir (winmm on Windows).
//!
//! A profile can listen to several MIDI inputs at once ("Extra MIDI inputs",
//! stored in the profile as the `extraInputs` array) and sends LED / indicator
//! feedback to its output port.

use crossbeam_channel::Sender;

/// Raw MIDI message received from a profile's input port.
#[derive(Clone, Debug)]
pub struct MidiInMessage {
    pub profile_id: String,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MidiPorts {
    pub inputs: Vec<String>,
    pub outputs: Vec<String>,
}

/// List the currently available MIDI input and output port names.
pub fn list_ports() -> MidiPorts {
    let mut ports = MidiPorts::default();
    if let Ok(input) = midir::MidiInput::new("Mixer Application MIDI") {
        for p in input.ports() {
            if let Ok(name) = input.port_name(&p) {
                ports.inputs.push(name);
            }
        }
    }
    if let Ok(output) = midir::MidiOutput::new("Mixer Application MIDI") {
        for p in output.ports() {
            if let Ok(name) = output.port_name(&p) {
                ports.outputs.push(name);
            }
        }
    }
    ports
}

fn find_input_port(input: &midir::MidiInput, name: &str) -> Option<midir::MidiInputPort> {
    input
        .ports()
        .into_iter()
        .find(|p| input.port_name(p).map(|n| n == name).unwrap_or(false))
}

fn find_output_port(output: &midir::MidiOutput, name: &str) -> Option<midir::MidiOutputPort> {
    output
        .ports()
        .into_iter()
        .find(|p| output.port_name(p).map(|n| n == name).unwrap_or(false))
}

/// Open a raw output connection by port name (used for MIDI passthru and tests).
pub fn open_output(name: &str) -> Result<midir::MidiOutputConnection, String> {
    let midi_out = midir::MidiOutput::new("Mixer Application MIDI")
        .map_err(|e| format!("Failed to create MIDI output: {e}"))?;
    let port = find_output_port(&midi_out, name)
        .ok_or_else(|| format!("Output port \"{name}\" not found"))?;
    midi_out
        .connect(&port, "MAM Output")
        .map_err(|e| format!("Failed to open output port \"{name}\": {e}"))
}

/// MIDI connections for one profile: zero or more input ports and an optional
/// output port. Dropping it closes every port.
pub struct MidiDevice {
    input_conns: Vec<(String, midir::MidiInputConnection<()>)>,
    output_conn: Option<midir::MidiOutputConnection>,
}

impl MidiDevice {
    /// A device without any open port (used by self-tests).
    pub fn detached() -> Self {
        Self {
            input_conns: Vec::new(),
            output_conn: None,
        }
    }

    /// Open one more input port. Messages are tagged with `profile_id`.
    pub fn open_input(
        &mut self,
        profile_id: &str,
        name: &str,
        tx: Sender<MidiInMessage>,
    ) -> Result<(), String> {
        if name.trim().is_empty() {
            return Err("No MIDI input name".into());
        }
        if self.has_input(name) {
            return Ok(());
        }
        let midi_in = midir::MidiInput::new("Mixer Application MIDI")
            .map_err(|e| format!("Failed to create MIDI input: {e}"))?;
        let port = find_input_port(&midi_in, name)
            .ok_or_else(|| format!("Failed to open input port \"{name}\": not found"))?;
        let pid = profile_id.to_string();
        let conn = midi_in
            .connect(
                &port,
                "MAM Input",
                move |_timestamp, message, _| {
                    let _ = tx.send(MidiInMessage {
                        profile_id: pid.clone(),
                        bytes: message.to_vec(),
                    });
                },
                (),
            )
            .map_err(|e| format!("Failed to open input port \"{name}\": {e}"))?;
        self.input_conns.push((name.to_string(), conn));
        Ok(())
    }

    pub fn close_input(&mut self, name: &str) {
        self.input_conns.retain(|(n, _)| n != name);
    }

    pub fn has_input(&self, name: &str) -> bool {
        self.input_conns.iter().any(|(n, _)| n == name)
    }

    pub fn input_names(&self) -> Vec<String> {
        self.input_conns.iter().map(|(n, _)| n.clone()).collect()
    }

    /// Open (or close, when `name` is empty) the output port.
    pub fn open_output(&mut self, name: &str) -> Result<(), String> {
        self.close_output();
        if name.trim().is_empty() {
            return Ok(());
        }
        let midi_out = midir::MidiOutput::new("Mixer Application MIDI")
            .map_err(|e| format!("Failed to create MIDI output: {e}"))?;
        let port = find_output_port(&midi_out, name)
            .ok_or_else(|| format!("Output port \"{name}\" not found"))?;
        let conn = midi_out
            .connect(&port, "MAM Output")
            .map_err(|e| format!("Failed to open output port \"{name}\": {e}"))?;
        self.output_conn = Some(conn);
        Ok(())
    }

    pub fn close_output(&mut self) {
        self.output_conn = None;
    }

    pub fn has_output(&self) -> bool {
        self.output_conn.is_some()
    }

    /// Send a raw MIDI message to the profile's output port.
    pub fn send(&mut self, bytes: &[u8]) -> Result<(), String> {
        match &mut self.output_conn {
            Some(conn) => conn.send(bytes).map_err(|e| format!("MIDI send error: {e}")),
            None => Err("No output port open".into()),
        }
    }
}

impl Drop for MidiDevice {
    fn drop(&mut self) {
        // Dropping the connections closes the ports.
        self.input_conns.clear();
        self.output_conn = None;
    }
}
