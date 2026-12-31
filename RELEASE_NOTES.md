# Mixer Application MIDI (MAM) v1.4.0

**Created by F4R1S** (https://github.com/justfarissss) · MIT License · Reverse engineered and rebuilt from MIDI Mixer 2.7.3 by Jack Williams (https://www.midi-mixer.com)

## Download

Download **`MAM-Setup.exe`** (recommended) or **`MAM.exe`** below.

- **`MAM-Setup.exe`** – installer: double-click it to open the installer window.
- **`MAM.exe`** – portable executable; run it directly, or run `MAM.exe --install` for the installer.

## What's new in 1.4.0

### Built-in installer and uninstaller (no separate setup tool needed)

MAM now installs itself:

- **`MAM.exe --install`** opens an installer window (and an exe named `*Setup*`/`*Installer*` does the same automatically).
- Choose the **install location** (default `%LOCALAPPDATA%\Programs\MixerApplicationMIDI`; *Browse…* picks any folder, *Default* resets it).
- Toggle **Start Menu shortcut**, **Desktop shortcut**, and **run after installing**.
- The installer copies `mam.exe`, creates the shortcuts, registers MAM in Windows **Apps & features** (with an uninstaller) and sets auto-start (`Mixer Application MIDI`, `--minimised`, replacing old `MIDI Mixer` / `MIDI Mixer RS` entries).
- Silent mode: `mam.exe --install --silent --dir "D:\Apps\MixerApplicationMIDI" [--no-shortcuts] [--run]`.
- Uninstall: Windows Settings → Apps → Installed apps → Mixer Application MIDI, or `mam.exe --uninstall` / `mam.exe --uninstall --silent [--remove-config]`. Removes program files, shortcuts, auto-start entry and the Apps & features entry (config folder kept unless requested).

### Removed AI attribution

All references to AI tooling have been removed from the source, documentation, release notes and the GitHub repository. The sole contributor is F4R1S.

### Also included (from 1.3.x)

- OSD no longer blinks when triggered rapidly by a MIDI controller (fade-in runs once per OSD session).
- OSD appears while the main window is minimized to the taskbar.
- Endless encoder / knob auto-detection and relative/absolute handling.
- Dark/light theme, English/Bahasa Indonesia, GitHub Releases auto-update (always on).

## Credits

- Creator / author: **F4R1S** – https://github.com/justfarissss
- Original software reverse engineered: **MIDI Mixer 2.7.3** by Jack Williams –
  https://www.midi-mixer.com · https://github.com/midi-mixer
- License: MIT (see `LICENSE`)
