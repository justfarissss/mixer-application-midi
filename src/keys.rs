//! Mapping between egui keys and Windows virtual-key codes, plus display names.

use eframe::egui::Key;

pub fn egui_key_to_vk(key: Key) -> Option<u16> {
    Some(match key {
        Key::ArrowDown => 0x28,
        Key::ArrowLeft => 0x25,
        Key::ArrowRight => 0x27,
        Key::ArrowUp => 0x26,
        Key::Escape => 0x1B,
        Key::Tab => 0x09,
        Key::Backspace => 0x08,
        Key::Enter => 0x0D,
        Key::Space => 0x20,
        Key::Insert => 0x2D,
        Key::Delete => 0x2E,
        Key::Home => 0x24,
        Key::End => 0x23,
        Key::PageUp => 0x21,
        Key::PageDown => 0x22,
        Key::Colon | Key::Semicolon => 0xBA,
        Key::Comma => 0xBC,
        Key::Minus => 0xBD,
        Key::Period => 0xBE,
        Key::Slash | Key::Questionmark => 0xBF,
        Key::Backtick => 0xC0,
        Key::OpenBracket | Key::OpenCurlyBracket => 0xDB,
        Key::Backslash | Key::Pipe => 0xDC,
        Key::CloseBracket | Key::CloseCurlyBracket => 0xDD,
        Key::Quote => 0xDE,
        Key::Plus | Key::Equals => 0xBB,
        Key::Exclamationmark => 0x31,
        Key::CapsLock => 0x14,
        Key::PrintScreen => 0x2C,
        Key::Pause => 0x13,
        Key::Menu => 0x5D,
        Key::MediaPlayPause => 0xB3,
        Key::MediaTrackNext => 0xB0,
        Key::MediaTrackPrevious => 0xB1,
        Key::MediaStop => 0xB2,
        Key::AudioVolumeMute => 0xAD,
        Key::AudioVolumeDown => 0xAE,
        Key::AudioVolumeUp => 0xAF,
        Key::Copy | Key::Cut | Key::Paste => return None,
        other => {
            let name = other.name();
            let chars: Vec<char> = name.chars().collect();
            if chars.len() == 1 {
                let ch = chars[0].to_ascii_uppercase();
                if ch.is_ascii_uppercase() {
                    ch as u16
                } else if ch.is_ascii_digit() {
                    ch as u16
                } else {
                    return None;
                }
            } else if let Some(rest) = name.strip_prefix('F') {
                if let Ok(n) = rest.parse::<u16>() {
                    if (1..=24).contains(&n) {
                        0x6F + n
                    } else {
                        return None;
                    }
                } else if let Some(rest) = name.strip_prefix("Num") {
                    let d: u16 = rest.parse().ok()?;
                    if d <= 9 {
                        0x30 + d
                    } else {
                        return None;
                    }
                } else {
                    return None;
                }
            } else {
                return None;
            }
        }
    })
}

pub fn vk_name(vk: u16) -> String {
    match vk {
        0x08 => "Backspace".into(),
        0x09 => "Tab".into(),
        0x0D => "Enter".into(),
        0x13 => "Pause".into(),
        0x14 => "Caps Lock".into(),
        0x1B => "Escape".into(),
        0x20 => "Space".into(),
        0x21 => "Page Up".into(),
        0x22 => "Page Down".into(),
        0x23 => "End".into(),
        0x24 => "Home".into(),
        0x25 => "Left".into(),
        0x26 => "Up".into(),
        0x27 => "Right".into(),
        0x28 => "Down".into(),
        0x2C => "Print Screen".into(),
        0x2D => "Insert".into(),
        0x2E => "Delete".into(),
        0x5D => "Menu".into(),
        0xAD => "Volume Mute".into(),
        0xAE => "Volume Down".into(),
        0xAF => "Volume Up".into(),
        0xB0 => "Media Next".into(),
        0xB1 => "Media Previous".into(),
        0xB2 => "Media Stop".into(),
        0xB3 => "Media Play/Pause".into(),
        0xBA => ";".into(),
        0xBB => "=".into(),
        0xBC => ",".into(),
        0xBD => "-".into(),
        0xBE => ".".into(),
        0xBF => "/".into(),
        0xC0 => "`".into(),
        0xDB => "[".into(),
        0xDC => "\\".into(),
        0xDD => "]".into(),
        0xDE => "'".into(),
        c if (0x30..=0x39).contains(&c) => ((c as u8) as char).to_string(),
        c if (0x41..=0x5A).contains(&c) => ((c as u8) as char).to_string(),
        c if (0x70..=0x87).contains(&c) => format!("F{}", c - 0x6F),
        other => format!("VK 0x{other:02X}"),
    }
}

pub fn combo_label(key_code: u16, ctrl: bool, shift: bool, alt: bool) -> String {
    let mut parts: Vec<String> = Vec::new();
    if ctrl {
        parts.push("Ctrl".into());
    }
    if shift {
        parts.push("Shift".into());
    }
    if alt {
        parts.push("Alt".into());
    }
    parts.push(vk_name(key_code));
    parts.join("+")
}
