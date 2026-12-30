//! MIDI message parsing/encoding using the same command names as MIDI Mixer's
//! `command` control field: noteon, noteoff, poly aftertouch, cc, program,
//! channel aftertouch, pitch, position, mtc, select, clock, start, continue,
//! stop, activesense, reset.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MidiCommand {
    NoteOff,
    NoteOn,
    PolyAftertouch,
    Cc,
    Program,
    ChannelAftertouch,
    Pitch,
    Position,
    Mtc,
    Select,
    Clock,
    Start,
    Continue,
    Stop,
    ActiveSense,
    Reset,
}

impl MidiCommand {
    /// Name as stored in profile JSON (`command` field).
    pub fn config_name(self) -> &'static str {
        match self {
            MidiCommand::NoteOff => "noteoff",
            MidiCommand::NoteOn => "noteon",
            MidiCommand::PolyAftertouch => "poly aftertouch",
            MidiCommand::Cc => "cc",
            MidiCommand::Program => "program",
            MidiCommand::ChannelAftertouch => "channel aftertouch",
            MidiCommand::Pitch => "pitch",
            MidiCommand::Position => "position",
            MidiCommand::Mtc => "mtc",
            MidiCommand::Select => "select",
            MidiCommand::Clock => "clock",
            MidiCommand::Start => "start",
            MidiCommand::Continue => "continue",
            MidiCommand::Stop => "stop",
            MidiCommand::ActiveSense => "activesense",
            MidiCommand::Reset => "reset",
        }
    }

    pub fn from_config_name(s: &str) -> Option<Self> {
        Some(match s {
            "noteoff" => MidiCommand::NoteOff,
            "noteon" => MidiCommand::NoteOn,
            "poly aftertouch" => MidiCommand::PolyAftertouch,
            "cc" => MidiCommand::Cc,
            "program" => MidiCommand::Program,
            "channel aftertouch" => MidiCommand::ChannelAftertouch,
            "pitch" => MidiCommand::Pitch,
            "position" => MidiCommand::Position,
            "mtc" => MidiCommand::Mtc,
            "select" => MidiCommand::Select,
            "clock" => MidiCommand::Clock,
            "start" => MidiCommand::Start,
            "continue" => MidiCommand::Continue,
            "stop" => MidiCommand::Stop,
            "activesense" => MidiCommand::ActiveSense,
            "reset" => MidiCommand::Reset,
            _ => return None,
        })
    }

    /// Whether the control `channel` and `control` fields are meaningful.
    pub fn uses_number(self) -> bool {
        matches!(
            self,
            MidiCommand::NoteOff
                | MidiCommand::NoteOn
                | MidiCommand::PolyAftertouch
                | MidiCommand::Cc
                | MidiCommand::Program
                | MidiCommand::ChannelAftertouch
        )
    }

    pub fn is_channel_message(self) -> bool {
        matches!(
            self,
            MidiCommand::NoteOff
                | MidiCommand::NoteOn
                | MidiCommand::PolyAftertouch
                | MidiCommand::Cc
                | MidiCommand::Program
                | MidiCommand::ChannelAftertouch
                | MidiCommand::Pitch
        )
    }

    /// All commands in the same order the original UI lists them.
    pub const ALL: [MidiCommand; 16] = [
        MidiCommand::NoteOn,
        MidiCommand::NoteOff,
        MidiCommand::PolyAftertouch,
        MidiCommand::Cc,
        MidiCommand::Program,
        MidiCommand::ChannelAftertouch,
        MidiCommand::Pitch,
        MidiCommand::Position,
        MidiCommand::Mtc,
        MidiCommand::Select,
        MidiCommand::Clock,
        MidiCommand::Start,
        MidiCommand::Continue,
        MidiCommand::Stop,
        MidiCommand::ActiveSense,
        MidiCommand::Reset,
    ];

    pub fn display_name(self) -> &'static str {
        match self {
            MidiCommand::NoteOn => "NoteOn",
            MidiCommand::NoteOff => "NoteOff",
            MidiCommand::PolyAftertouch => "PolyAftertouch",
            MidiCommand::Cc => "CC",
            MidiCommand::Program => "Program",
            MidiCommand::ChannelAftertouch => "ChannelAftertouch",
            MidiCommand::Pitch => "Pitch",
            MidiCommand::Position => "Position",
            MidiCommand::Mtc => "MTC",
            MidiCommand::Select => "Select",
            MidiCommand::Clock => "Clock",
            MidiCommand::Start => "Start",
            MidiCommand::Continue => "Continue",
            MidiCommand::Stop => "Stop",
            MidiCommand::ActiveSense => "ActiveSense",
            MidiCommand::Reset => "Reset",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MidiEvent {
    pub command: MidiCommand,
    /// 0-based MIDI channel (status & 0x0F).
    pub channel: u8,
    /// Note number / controller number / program number.
    pub number: u8,
    /// 0..127 for 7-bit values, 0..16383 for pitch bend / song position.
    pub value: u16,
}

impl MidiEvent {
    /// Parse a raw MIDI message (as delivered by winmm / midir).
    pub fn parse(message: &[u8]) -> Option<MidiEvent> {
        let status = *message.first()?;
        if status >= 0xF0 {
            let d1 = message.get(1).copied().unwrap_or(0);
            let d2 = message.get(2).copied().unwrap_or(0);
            let (command, number, value) = match status {
                0xF0 => (MidiCommand::Reset, 0, 0), // sysex – not user-assignable
                0xF1 => (MidiCommand::Mtc, d1, 0),
                0xF2 => (MidiCommand::Position, 0, ((d2 as u16) << 7) | d1 as u16),
                0xF3 => (MidiCommand::Select, d1, 0),
                0xF8 => (MidiCommand::Clock, 0, 0),
                0xFA => (MidiCommand::Start, 0, 0),
                0xFB => (MidiCommand::Continue, 0, 0),
                0xFC => (MidiCommand::Stop, 0, 0),
                0xFE => (MidiCommand::ActiveSense, 0, 0),
                0xFF => (MidiCommand::Reset, 0, 0),
                _ => return None,
            };
            if status == 0xF0 {
                // Sysex is not a controllable command in MIDI Mixer.
                return None;
            }
            return Some(MidiEvent {
                command,
                channel: 0,
                number,
                value,
            });
        }
        let command = match status & 0xF0 {
            0x80 => MidiCommand::NoteOff,
            0x90 => MidiCommand::NoteOn,
            0xA0 => MidiCommand::PolyAftertouch,
            0xB0 => MidiCommand::Cc,
            0xC0 => MidiCommand::Program,
            0xD0 => MidiCommand::ChannelAftertouch,
            0xE0 => MidiCommand::Pitch,
            _ => return None,
        };
        let d1 = message.get(1).copied().unwrap_or(0) & 0x7F;
        let d2 = message.get(2).copied().unwrap_or(0) & 0x7F;
        let value = match command {
            MidiCommand::Pitch => ((d2 as u16) << 7) | d1 as u16,
            MidiCommand::Program | MidiCommand::ChannelAftertouch => d1 as u16,
            _ => d2 as u16,
        };
        let number = match command {
            MidiCommand::Pitch => 0,
            _ => d1,
        };
        Some(MidiEvent {
            command,
            channel: status & 0x0F,
            number,
            value,
        })
    }

    /// Encode an event back into a raw MIDI message.
    #[allow(dead_code)]
    pub fn to_message(&self) -> Option<Vec<u8>> {
        encode_message(self.command, self.channel, self.number, self.value)
    }

    /// Human readable one-line description for the MIDI monitor.
    pub fn describe(&self) -> String {
        match self.command {
            MidiCommand::Cc => format!("CC {} (ch {}) = {}", self.number, self.channel + 1, self.value),
            MidiCommand::NoteOn => format!("NoteOn {} (ch {}) vel {}", self.number, self.channel + 1, self.value),
            MidiCommand::NoteOff => format!("NoteOff {} (ch {}) vel {}", self.number, self.channel + 1, self.value),
            MidiCommand::Pitch => format!("Pitch (ch {}) = {}", self.channel + 1, self.value),
            other => format!("{} = {}", other.display_name(), self.value),
        }
    }
}

/// Encode a MIDI message. `channel` is 0-based.
pub fn encode_message(command: MidiCommand, channel: u8, number: u8, value: u16) -> Option<Vec<u8>> {
    let ch = channel & 0x0F;
    let v7 = value.min(127) as u8;
    let n = number & 0x7F;
    Some(match command {
        MidiCommand::NoteOff => vec![0x80 | ch, n, v7],
        MidiCommand::NoteOn => vec![0x90 | ch, n, v7],
        MidiCommand::PolyAftertouch => vec![0xA0 | ch, n, v7],
        MidiCommand::Cc => vec![0xB0 | ch, n, v7],
        MidiCommand::Program => vec![0xC0 | ch, n],
        MidiCommand::ChannelAftertouch => vec![0xD0 | ch, v7],
        MidiCommand::Pitch => vec![0xE0 | ch, (value & 0x7F) as u8, ((value >> 7) & 0x7F) as u8],
        MidiCommand::Position => vec![0xF2, (value & 0x7F) as u8, ((value >> 7) & 0x7F) as u8],
        MidiCommand::Mtc => vec![0xF1, n],
        MidiCommand::Select => vec![0xF3, n],
        MidiCommand::Clock => vec![0xF8],
        MidiCommand::Start => vec![0xFA],
        MidiCommand::Continue => vec![0xFB],
        MidiCommand::Stop => vec![0xFC],
        MidiCommand::ActiveSense => vec![0xFE],
        MidiCommand::Reset => vec![0xFF],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_cc() {
        let e = MidiEvent::parse(&[0xB0, 32, 111]).unwrap();
        assert_eq!(e.command, MidiCommand::Cc);
        assert_eq!(e.channel, 0);
        assert_eq!(e.number, 32);
        assert_eq!(e.value, 111);
    }

    #[test]
    fn parse_note_on_off() {
        let e = MidiEvent::parse(&[0x93, 60, 127]).unwrap();
        assert_eq!(e.command, MidiCommand::NoteOn);
        assert_eq!(e.channel, 3);
        assert_eq!(e.number, 60);
        assert_eq!(e.value, 127);
        let e = MidiEvent::parse(&[0x83, 60, 0]).unwrap();
        assert_eq!(e.command, MidiCommand::NoteOff);
    }

    #[test]
    fn parse_pitch() {
        let e = MidiEvent::parse(&[0xE0, 0x00, 0x40]).unwrap();
        assert_eq!(e.command, MidiCommand::Pitch);
        assert_eq!(e.value, 0x2000);
        let msg = e.to_message().unwrap();
        assert_eq!(msg, vec![0xE0, 0x00, 0x40]);
    }

    #[test]
    fn parse_program_and_aftertouch() {
        let e = MidiEvent::parse(&[0xC2, 5]).unwrap();
        assert_eq!(e.command, MidiCommand::Program);
        assert_eq!(e.channel, 2);
        assert_eq!(e.number, 5);
        let e = MidiEvent::parse(&[0xD2, 77]).unwrap();
        assert_eq!(e.command, MidiCommand::ChannelAftertouch);
        assert_eq!(e.value, 77);
    }

    #[test]
    fn encode_cc() {
        assert_eq!(
            encode_message(MidiCommand::Cc, 0, 40, 110).unwrap(),
            vec![0xB0, 40, 110]
        );
        assert_eq!(
            encode_message(MidiCommand::NoteOn, 15, 60, 300).unwrap(),
            vec![0x9F, 60, 127]
        );
    }

    #[test]
    fn sysex_is_ignored() {
        assert!(MidiEvent::parse(&[0xF0, 0x7E, 0x7F, 0xF7]).is_none());
    }

    #[test]
    fn config_names_roundtrip() {
        for c in MidiCommand::ALL {
            assert_eq!(MidiCommand::from_config_name(c.config_name()), Some(c));
        }
    }
}
