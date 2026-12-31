# Mixer Application MIDI (MAM) v1.3.2

**Created by F4R1S** (https://github.com/justfarissss) · **AI contribution: OpenCode (AI coding agent)**
· MIT License · Reverse engineered and rebuilt from MIDI Mixer 2.7.3 by Jack Williams (https://www.midi-mixer.com)

## Download

Download **`mam.exe`** below and run it. It is a single portable executable.

## What's new in 1.3.2

### Fixed: the OSD blinked when triggered rapidly by a MIDI controller

**Cause:** the OSD stored one timestamp (`shown_at`) on every volume/mute event and used it
for both the 100 ms fade-in and the 1.9 s fade-out countdown. Turning a knob sends MIDI
messages faster than the fade-in, so every message restarted the fade-in from fully transparent
— the OSD appeared to blink between transparent and opaque while the knob moved.

**Fix:** the OSD now tracks two timestamps:
- `appeared_at` – start of the fade-in (kept while the OSD stays visible),
- `last_event_at` – start of the fade-out countdown (updated on every event).

Rapid events only extend the visible time; the fade-in runs once per OSD session.

Verified by injecting CC 33 every 120 ms for 3.6 s: the OSD captured during the burst is fully
opaque and identical to the OSD after the burst (previously it was dim/transparent or missing).

### Also included (from 1.3.1)

- OSD now also appears while the main window is minimized to the taskbar (not only when hidden in the tray).
- Endless encoder / knob fix: auto-detection of absolute endless encoders (0–127 position) and
  relative marker encoders, corrected *Infinite rotary* decoding, *Encoder: Relative / Absolute endless*
  selector, `steps` = total steps (default 127), smoother OSD bar.

## Credits

- Creator / author: **F4R1S** – https://github.com/justfarissss
- AI contribution: **OpenCode** (AI coding agent)
- Original software reverse engineered: **MIDI Mixer 2.7.3** by Jack Williams –
  https://www.midi-mixer.com · https://github.com/midi-mixer
- License: MIT (see `LICENSE`)
