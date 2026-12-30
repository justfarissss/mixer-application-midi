# Mixer Application MIDI (MAM) v1.3.1

**Created by F4R1S** (https://github.com/justfarissss) · **AI contribution: OpenCode (AI coding agent)**
· MIT License · Reverse engineered and rebuilt from MIDI Mixer 2.7.3 by Jack Williams (https://www.midi-mixer.com)

Mixer Application MIDI (MAM) is a lightweight, native Rust reimplementation of MIDI Mixer 2.7.3.
It controls the volume and mute of Windows applications and audio devices with **any** MIDI controller.

## Download

Download **`mam.exe`** below and run it. It is a single portable executable.

- Reads your existing MIDI Mixer configuration from `%APPDATA%\midi-mixer-app`.
- Registers itself for startup (`Mixer Application MIDI`, `--minimised`) and replaces old
  `MIDI Mixer` / `MIDI Mixer RS` auto-start entries, so it is already running in the system tray
  after a Windows boot.
- **Auto-update from GitHub Releases is always on**: at startup a newer release is downloaded,
  verified (SHA-256), installed and started silently; while running you get an
  "Update now / Later" banner.

## What's new in 1.3.1

- **Fixed: OSD did not appear when the main window was minimized.**
  The app now keeps rendering the OSD viewport while the main window is minimized to the taskbar
  or hidden in the tray.
- **Fixed: endless-encoder knobs made the volume jump up and down**
  ("ngecil–gede") and the OSD bar blink:
  - plain faders now auto-detect endless encoders: an absolute 0–127 endless encoder
    (M-VAVE SMC-PAD knob factory default) switches to relative movement after two wrap-arounds,
    and relative marker encoders (1/65 or 1/127 style) are detected from their repeated values;
  - the *Infinite rotary* mode (`delta`) was fixed: `upDirection`/`downDirection` are read,
    `steps` is now the total step count across the range (default 127), and both common relative
    conventions (two's complement `1/127` and offset binary `1/65`) decode correctly;
  - a new *Encoder* selector in Control → Fader options lets you choose *Relative* or
    *Absolute endless (0–127)*;
  - OSD bar smoothing no longer freezes while events arrive faster than the frame rate.

All earlier features remain: light/dark theme, English/Bahasa Indonesia, per-controller presets
with auto-load, extra MIDI inputs and multiple active profiles, Control page, collapsible
assignments, 60 fps peak meters and OSD, real monitor names, path following, GitHub Releases
auto-update, and compatibility with MIDI Mixer 2.7.3 configuration files.

## Credits

- Creator / author: **F4R1S** – https://github.com/justfarissss
- AI contribution: **OpenCode** (AI coding agent)
- Original software reverse engineered: **MIDI Mixer 2.7.3** by Jack Williams –
  https://www.midi-mixer.com · https://github.com/midi-mixer
- License: MIT (see `LICENSE`)
