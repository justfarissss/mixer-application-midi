# Mixer Application MIDI (MAM)

**Created by F4R1S** · [github.com/justfarissss](https://github.com/justfarissss)
· Repository: [github.com/justfarissss/mixer-application-midi](https://github.com/justfarissss/mixer-application-midi)
· License: MIT

> A lightweight, native **Rust** reimplementation of **MIDI Mixer 2.7.3**
> (originally by Jack Williams, [midi-mixer.com](https://www.midi-mixer.com)).
> MAM controls the volume of Windows applications and audio devices with **any**
> MIDI controller. It was reverse engineered from the original Electron + Vue + .NET
> Core application and rebuilt from scratch with Rust, egui, WASAPI and midir.

The name says what it is: **M**ixer **A**pplication **MIDI — MAM**. There are no
brand-specific device presets: any MIDI controller can be used by creating controls
(fader, button, indicator) yourself, with MIDI learn.

---

## What is Mixer Application MIDI?

MIDI Mixer (the original) lets you control per-application volume on Windows with a
MIDI controller (faders, knobs, pads, motorised faders, LED rings…). MAM does the same
thing as a single small native executable:

- **MIDI in → volume / mute / actions** for any running Windows audio session
  (Chrome, Discord, Spotify, games, …) or any playback / recording device.
- **Groups**: map a fader to a group, assign the group to one or many applications,
  an audio device, or to the app currently in focus.
- **Controller presets**: each profile is the preset of one MIDI controller, saved
  on its own, loaded automatically when the controller is connected.
- **Multiple controllers at once**: extra MIDI inputs per profile and several
  profiles loaded at the same time.
- **Unlimited mapping**: MIDI learn fills in CC / note / channel from your
  controller; you decide what each control does.

### Screenshots

![Profiles tab](docs/screenshots/main.png)

**Profiles** – create/load profiles per MIDI controller, groups, assignments (application session, audio device, focus).

![Control tab](docs/screenshots/control.png)

**Control** – all controls of the active profile in one place: faders, buttons, indicators, MIDI learn, per-control CC/note/channel, last value, where it is used.

![Live mixer tab](docs/screenshots/live.png)

**Live** – live mixer meters, peak levels per group, quick volume/mute.

![Settings tab](docs/screenshots/settings.png)

**Settings** – appearance (dark/light), language (English/Bahasa Indonesia), audio devices, OSD, auto-start, update status.

![About tab](docs/screenshots/about.png)

**About** – identity, credits, plus/minus vs. MIDI Mixer 2.7.3, data paths, diagnostics.

![Installer window](docs/screenshots/installer.png)

The installer (opened by `MAM-Setup.exe` or `MAM.exe --install`): choose the install folder, toggle Start Menu / Desktop shortcuts and "run after installing", then *Install*.

![On-screen display (OSD)](docs/screenshots/osd.png)

The OSD appears on top of everything (even over fullscreen) when a mapped control moves; it shows the group name, volume and mute state, and fades out after ~1.9 s.

### Where it came from (reverse engineering)

The original application (v2.7.3) was analysed as follows (full evidence in
[`docs/REVERSE_ENGINEERING.md`](docs/REVERSE_ENGINEERING.md)):

| Original component | Reverse engineering finding | In MAM |
|---|---|---|
| `MIDI Mixer.exe` (Electron 16.0.5) | `midi-mixer-app` package, main process compiled to V8 bytecode (`background.compiled.jsc` via bytenode), Vue 2 renderer | Rebuilt 100% in Rust (egui + own engine) |
| `app.asar` (35 MB) | ASAR pickle header, `data_start = align4(16 + header_size)`; contained 14 device presets, fonts, Firebase, electron-updater, Sentry | No bundled presets; all profiles are yours |
| `MIDI Mixer Core.exe` (69.9 MB) | .NET Core 3.1.29 single-file bundle; bundle manifest at `0x042A96FE`; `MIDI Mixer Core.dll` (523,776 bytes, 116 types, 791 methods) | Replaced by direct WASAPI calls (`windows` crate) |
| `MIDI Mixer Core.dll` | `UpdateGeneric`, `UpdateSession`, `UpdateDevice`, `UpdateFocus`, `SetDefaultAudioDevice`, `CycleDefaultAudioDevice`, `Action_MediaPlay/Stop/Next/Previous/RunStoreApp`, … | Mapped to `audio.rs`, `actions.rs`, `engine.rs` |
| `rust-keys.exe` | "Jack's Input Simulator" (`SendInput` / `MapVirtualKeyW`) for key-combination buttons | `actions::send_key_combination` |
| `electron-updater` | `app-update.yml` (Spaces provider, `midi-mixer-storage`, `fra1`) | Replaced by GitHub Releases auto-update |
| Sentry / Firebase Auth / Google Analytics / Headway | Endpoints in the bundle | Removed – no telemetry |

Behaviour replicated exactly and verified by injecting MIDI into the original app:

- **Volume curve**: `volume = fader_fraction ^ curve` (`curve = logarithmicCurve`,
  default 3, range 2–10, or 1 when disabled). CC 32 = 110 → `0.64978 = (110/127)^3`.
- **MIDI message names**: `cc`, `noteon`, `noteoff`, `poly aftertouch`, `program`,
  `channel aftertouch`, `pitch`, `position`, `mtc`, `select`, `clock`, `start`,
  `continue`, `stop`, `activesense`, `reset`; channel stored 0-based (1–16 in UI).
- **Control types**: `input-fader`, `input-button`, `output` (indicator) with
  `minValue`, `maxValue`, `pushValue`, `velocitySensitive`, `automaticIndicator`,
  `delta` (infinite rotary: `up`, `down`, `steps`, `upDirection`, `downDirection`).
- **Group roles**: `faders`, `indicators`, `meters`, `mute`, `muteIndicators`,
  `assign`, `assignIndicators`, `run`, `runIndicators`.
- **Assignments**: `{type:"session", paths:[...]}`, `{type:"device", id:"{0.0.0...}.{guid}"}`,
  `{type:"focus"}`.
- **Button actions**: Media Play / Pause / Stop / Next / Previous (same virtual keys:
  `0xB3`, `0xB2`, `0xB0`, `0xB1`), Run file, Set default output/input device,
  Send key combination.
- **Indicators**: output value = `minValue + fraction × (maxValue − minValue)`
  (default 0–127); automatic indicator LED = 127 on / 0 off; LED heartbeat
  (`updateHeartbeat`): LEDs refreshed every 150 ms and SysEx `F0 00 00 F7` every 5 s.
- **Config files**: the same `%APPDATA%\midi-mixer-app\user-settings.json` and
  `profiles\<id>\spec.json` as MIDI Mixer 2.7.3 (unknown keys preserved).

---

## Features

### Audio control (WASAPI, in-process)

- Per-application volume & mute for every Windows audio session, including apps
  running on non-default render endpoints.
- Playback/recording device volume & mute, peak meters, "set as default device".
- Focus mode: control the app that is currently in the foreground.

### MIDI (midir / WinMM)

- Any MIDI input/output device; several inputs per profile (`+ Extra input`,
  stored as `extraInputs` in the profile JSON) and several profiles active at once.
- Faders (absolute, **infinite rotary** in *Relative* or *Absolute endless (0–127)* mode),
  buttons (push value, velocity sensitive, automatic indicator), indicators/LEDs
  (min/max range, automatic indicator, test value), peak meter indicators.
- **Automatic encoder detection** – a plain fader that receives endless-encoder data is
  detected automatically: an absolute 0–127 endless encoder (the factory default of the
  M-VAVE SMC-PAD knobs) is switched to relative movement after two wrap-arounds, and a
  relative marker encoder (values such as 1/65 or 1/127) is detected from its repeated
  values. Turn the knob and the volume follows smoothly up/down instead of jumping.
- MIDI learn for command/channel/number and for rotary up/down values.
- MIDI passthru to another output port.
- Auto reconnect: a USB/Bluetooth controller that disconnects and comes back is
  re-opened automatically; profiles whose controller is connected are auto-loaded.

### Controller presets

- Every profile is a preset for its MIDI controller (`input` + optional extra
  inputs). Profiles are stored independently in
  `%APPDATA%\midi-mixer-app\profiles\<id>\spec.json`.
- A new profile is named after its controller (`MIDIIN2 (SMC-PAD)` → `SMC-PAD`).
- *Auto-load controller presets when connected* (default on): plug in the
  controller and its profile is loaded; plug in two and both work together.
- Unloading a profile is remembered (it is not auto-loaded again until you load it).

### User interface (egui / eframe)

- **Profiles** – profile dropdown, input/output/extra-input selection, collapsible
  assignments per group (duplicates merged into one row, e.g. `DiscordCanary.exe · 9 paths`),
  and the group role mapping.
- **Control** – every MIDI control of the profile in one table:
  name, type, MIDI command/channel/number, last value, where it is used
  (group role or button action) and MIDI learn. Click a row to edit the control,
  its delta/rotary options, indicator range or the button action (Media Play/Pause/…,
  Run file, default device, key combination). MIDI monitor at the bottom.
- **Live mixer** – all applications and output/input devices with volume sliders,
  mute, 60 fps peak meters and default-device buttons.
- **Settings** – appearance (dark / light theme, language), volume curve, OSD,
  MIDI auto-load & passthru, startup, updates and log viewer.
- **About** – identity, credits, plus/minus, data paths and diagnostics.
- **OSD** overlay: transparent, click-through, smooth fade/slide animation and a
  smoothed volume bar, shown on volume/mute changes – also while the main window is
  hidden in the tray **or minimized to the taskbar**; real monitor names from EDID
  (`VG249QM5A`, `DELL U2412M`, `24G2W1G5`, …).
- **System tray**: close button hides to tray; tray menu *Open Mixer Application MIDI*,
  *Restart*, *Quit*; `--minimised` starts hidden.
- **Dark theme** (default) and **light theme** modelled after the original MIDI Mixer
  (martinique purple sidebar, near-white content area).
- **Languages**: English (default) and Bahasa Indonesia, selectable in
  Settings → Appearance. Every UI string goes through `src/i18n.rs`.
- Single instance; auto-start with Windows via `HKCU\…\Run` value
  `Mixer Application MIDI` = `"<exe>" --minimised` (the old `MIDI Mixer` /
  `MIDI Mixer RS` entries are removed automatically).

### Updates — online from GitHub Releases, always on

- At startup MAM asks
  `https://api.github.com/repos/justfarissss/mixer-application-midi/releases/latest`.
  If a newer release exists, it is downloaded, verified (SHA-256 digest from the
  GitHub API when available), installed and started **silently** – no prompt, no click.
  After a Windows boot the app is already updated and running in the tray.
- While the app is running, the check repeats every 30 minutes; when an update is
  available a banner shows **Update now** / **Later** with the download progress.
- The updater **cannot be disabled** from the UI (online update is part of the product).
- The only network traffic MAM makes is to GitHub Releases for updates. No telemetry,
  no analytics, no crash reporting, no account.

---

## Installation

### Option A – the installer (recommended)

1. Download **`MAM-Setup.exe`** from
   [GitHub Releases](https://github.com/justfarissss/mixer-application-midi/releases/latest)
   and run it (or run `MAM.exe --install`).
2. The installer window lets you:
   - choose the **install location** (default:
     `%LOCALAPPDATA%\Programs\MixerApplicationMIDI`, the *Browse…* button picks any folder,
     *Default* resets it),
   - decide whether to create a **Start Menu shortcut** and a **Desktop shortcut**,
   - decide whether to **run Mixer Application MIDI right after installing**.
3. The installer copies `mam.exe` to the chosen folder, creates the shortcuts, registers
   the app in Windows **“Apps & features”** (with an uninstaller) and registers the auto-start
   entry (`Mixer Application MIDI`, started with `--minimised`, replacing old
   `MIDI Mixer` / `MIDI Mixer RS` entries).
4. On first start MAM reads your existing MIDI Mixer configuration from
   `%APPDATA%\midi-mixer-app` (if any).
5. Because the default is to start minimised, the window may open in the system tray:
   click the tray icon (or run `mam.exe` again) to show it.

The installer can also be used without UI:

```powershell
mam.exe --install --silent --dir "D:\Apps\MixerApplicationMIDI" [--no-shortcuts] [--run]
```

Uninstall from Windows **Settings → Apps → Installed apps → Mixer Application MIDI**
(or run `mam.exe --uninstall`, or `mam.exe --uninstall --silent [--remove-config]`).
The uninstaller removes the program files, shortcuts, auto-start entry and the “Apps & features”
entry; the config folder is kept unless *“Also delete settings and profiles”* is checked.

### Option B – portable executable

Download **`MAM.exe`** from GitHub Releases and run it directly from any folder.
It uses the same configuration and works exactly like the installed version.

The repository also contains a script helper:

```powershell
powershell -ExecutionPolicy Bypass -File .\install.ps1
```

(copies the exe to `%LOCALAPPDATA%\Programs\mixer-application-midi\mam.exe`
and creates a Start Menu shortcut).

### Option C – build from source

Requirements: Rust stable (`x86_64-pc-windows-msvc`) and Visual Studio Build Tools
(MSVC linker + Windows SDK `rc.exe` for the icon/version resources).

```powershell
cd midi-mixer-rs
cargo build --release
# -> target\release\mam.exe
```

Tests and self-test:

```powershell
cargo test
.\target\release\mam.exe --selftest
```

### Moving from the original MIDI Mixer

1. Quit MIDI Mixer (tray → Quit).
2. Start `MAM.exe`. Your existing profile, groups, assignments, button actions and
   active MIDI device are read from `%APPDATA%\midi-mixer-app` as-is.
3. MAM automatically replaces the old `MIDI Mixer` auto-start entry with its own
   (`Mixer Application MIDI`, started with `--minimised`).
4. Uninstall the original MIDI Mixer if you no longer need it.

To remove MAM again: Windows **Settings → Apps → Installed apps → Mixer Application MIDI**
(or `mam.exe --uninstall`), or `uninstall.ps1`.

---

## How to use

### 1. First profile

1. Open **Profiles** → **+ New profile**.
2. Choose your controller as **Input** (e.g. `MIDIIN2 (SMC-PAD)`), optionally an
   **Output** for LEDs, and optionally **+ Extra input** for a second controller.
   The profile is named after the controller (e.g. `SMC-PAD`).
3. Press **Load profile** (it turns green / `LOADED`). Loading is remembered and the
   profile is auto-loaded whenever the controller is connected.

### 2. Add controls

1. Open **Control** → **+ Fader**, **+ Button** or **+ Indicator**.
2. Click the row, then press **Learn control** while moving the fader / pressing the
   pad on your controller. The MIDI command, channel and number are filled in.
3. Optional per type:
   - *Fader*: infinite rotary (relative encoder) with up/down values, *Relative* or
     *Absolute endless (0–127)* encoder type, steps (total steps across the full range,
     default 127) and direction inversion. Plain faders are auto-detected when they
     behave like an endless encoder.
   - *Button*: push value, velocity sensitive, automatic indicator.
   - *Indicator*: min/max output value, test value, send test value.
   - *Button action*: Media Play/Pause/Stop/Next/Previous, Run file,
     Set default output/input device, Send key combination.

### 3. Group and map

1. **Profiles → Groups**: create a group (e.g. `MUSIC`) and attach controls to the
   roles: Volume, Volume LEDs, Peak meters, Mute, Mute LEDs, Assign, Assign LEDs,
   Run, Run LEDs.
2. **Profiles → Assignments**: expand the group and assign it to
   - an **application** (session) – several programs can be assigned to one group,
   - an **audio device** (output or input) – e.g. a volume knob for your speakers,
   - **Focus** – whatever app is currently in the foreground.
3. Move the fader: volume/mute changes immediately, the OSD appears (if enabled) and
   indicators follow.

### 4. Multiple controllers

- Either load several profiles at once (one per controller, each auto-loaded when its
  controller is connected), or add `+ Extra input` to a single profile so two
  controllers feed the same mapping.

### 5. Themes and language

- **Settings → Appearance**: choose *Dark* or *Light* (the light theme follows the
  original MIDI Mixer look) and *English* / *Bahasa Indonesia*.
- Saved in `user-settings.json` as `settings.theme` and `settings.language`.

---

## Plus / Minus

### Plus (advantages)

- **Tiny**: one ~7.4 MB `.exe` instead of ~320 MB installed (Electron + `app.asar`
  + .NET Core bundle + helper exe).
- **Light**: ~74 MB RAM in the tray, ~85–89 MB with the UI open (the Electron build
  measured ~536 MB across 7 processes).
- **Low CPU**: WASAPI + WinMM directly in one process (idle ~3 % of one core in the
  tray; ~15 % with the UI at 30 fps; ~21 % on the 60 fps Live mixer).
- **Always up to date**: silent auto-update from GitHub Releases at startup, plus
  Update now / Later while running; cannot be turned off.
- **No telemetry**: no crash reporter, no analytics, no account, no ads. The only
  network access is the GitHub Releases update check/download.
- **Data compatible**: uses the same `user-settings.json` + `profiles/<id>/spec.json`
  as MIDI Mixer 2.7.3, so existing mappings and device configs survive the switch.
- **Universal**: no manufacturer presets; any MIDI controller with any CC/note/channel
  via MIDI learn; per-profile extra MIDI inputs and multiple active profiles.
- **Quality-of-life**: controller presets auto-load on connect, auto-start into the
  tray at Windows boot (replacing the old MIDI Mixer entry), path following for
  Discord/Roblox/WebView2 updates, 60 fps peak meters and OSD, real monitor names,
  dark/light theme, English/Indonesian.
- **Open source**: full source, MIT license, GitHub Releases with the build exe.

### Minus (limitations)

- MIDI Mixer **Node.js plugins** (`plugin-obs`, `plugin-hue`, `plugin-discord`, …)
  are not supported; plugin-type assignments are read but do nothing.
- **Account / MIDI Mixer Plus / share links** are not available (online services of
  the original app).
- **Windows 10/11 x64 only**.
- Rebuilt **egui UI** – follows the MIDI Mixer look (dark purple + yellow accent,
  martinique sidebar in light mode) but is not pixel-identical to the Electron/Vue UI.
- **No bundled device presets** – you map your controller yourself (MIDI learn makes
  it a few clicks).
- **OSD monitor** is stored as the Windows device name (`\\.\DISPLAY1`); an old
  Electron numeric display id from MIDI Mixer falls back to the main display until you
  choose a monitor in Settings.
- **Device/app icons** are not extracted from `.exe` files; apps are shown by name and
  colour.
- **No English/Indonesian beyond the two** languages (the i18n table in
  `src/i18n.rs` is easy to extend).

### How it differs from other tools

- Compared with the **original MIDI Mixer 2.7.3**: same job, same config format, but
  1/40 of the size, 1/7 of the memory, no Electron/.NET, no manufacturer presets, no
  telemetry, automatic updates from GitHub, multi-controller support and a modern
  native UI with theming and localisation.
- Compared with general virtual-mixer suites (e.g. Voicemeeter): MAM is not an audio
  routing mixer. It controls the Windows volume of existing applications and devices
  with MIDI controllers, exactly like MIDI Mixer – no virtual audio devices, no
  routing, no drivers to install.

---

## Command line

```
mam.exe [--minimised]
  --minimised        start hidden in the system tray
  --show              force the main window to be visible (ignore Start minimised)
  --install           open the installer window (also automatic for MAM-Setup.exe)
  --install --silent --dir <folder> [--no-shortcuts] [--run]
                      install without UI
  --uninstall         open the uninstaller window
  --uninstall --silent [--remove-config]
                      uninstall without UI
  --dump-config      print the loaded configuration and exit
  --dump-audio       print the current audio sessions / devices and exit
  --dump-midi        print the available MIDI ports and exit
  --dump-monitors    print the monitors (with real EDID names) and exit
  --check-update    check GitHub Releases for the latest version and exit
  --selftest         live WASAPI self-test (volume/mute/curve/default device)
  --version           print the version
  --help              show help
```

CLI output is printed to stdout – run from a terminal or redirect it.

## Data & files

- Config: `%APPDATA%\midi-mixer-app\user-settings.json`
- Profiles (controller presets): `%APPDATA%\midi-mixer-app\profiles\<id>\spec.json`
- Log: `%APPDATA%\midi-mixer-app\logs\mam.log` (rotated to `mam.old.log` at 2 MB)
- Update cache: `%LOCALAPPDATA%\MixerApplicationMIDI\update\`
- Default install folder (installer): `%LOCALAPPDATA%\Programs\MixerApplicationMIDI`
- Installed program entry: `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\MixerApplicationMIDI`
- Auto-start: `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`
  value `Mixer Application MIDI` = `"<exe>" --minimised`

### Settings keys added by MAM

| Key | Values | Meaning |
|---|---|---|
| `settings.theme` | `"dark"` (default) / `"light"` | UI theme |
| `settings.language` | `"en"` (default) / `"id"` | UI language |
| `settings.pathFollow` | `true` (default) | auto re-bind app paths after updates |
| `settings.autoLoadControllers` | `true` (default) | auto-load a profile when its controller connects |
| profile `extraInputs` | `["MIDIIN3 (SMC-PAD)", …]` | extra MIDI inputs of a profile |

All other keys are the original MIDI Mixer keys and are preserved untouched.

### Environment variables (development / tests)

- `MM_RS_CONFIG_DIR` – use another config folder.
- `MM_RS_NO_AUTOSTART=1` – do not touch the Windows Run entry.
- `MM_RS_NO_UPDATE=1` – skip the startup GitHub update check.
- `MM_RS_INSTANCE_SUFFIX` – suffix for the single-instance mutex/event names.
- `MM_RS_DEBUG_FPS=1` – log UI frame rate.
- `MM_RS_DEBUG_PAGE=profiles|control|live|settings|about`,
  `MM_RS_DEBUG_PROFILE=<id>`, `MM_RS_DEBUG_TAB=assignments|groups`,
  `MM_RS_DEBUG_EXPAND=all`.
- Debug builds only: `MM_RS_TEST_INPUT=<file>` – inject raw MIDI lines
  (`<profile_id> B0 20 6E`).

## Project structure

```
src/
  main.rs          entry point, CLI, single instance, auto-start, startup update
  installer.rs     installer & uninstaller UI (egui) + silent install/uninstall,
                    shortcuts, "Apps & features" registry entry
  app.rs           eframe::App: navigation, tray, window, OSD viewport, update banner, toasts
  i18n.rs          English/Indonesian translations (English strings are the keys)
  updater.rs       GitHub Releases check/download/verify/apply (WinHTTP + sha2)
  config.rs        MIDI Mixer compatible config model + store (user-settings.json, spec.json)
  engine.rs        MIDI -> controls -> groups/buttons -> audio, indicators, heartbeat,
                    path-follow, MIDI learn, controller auto-load, snapshot for the UI
  audio.rs         WASAPI: sessions, endpoints, volume/mute/meters, IPolicyConfig
  midi.rs          midir: multiple inputs per profile, output, passthru
  midi_msg.rs      MIDI message parsing/encoding and command names
  actions.rs       media keys, key combinations, run file, window focus
  autostart.rs     HKCU Run key (Mixer Application MIDI + --minimised, legacy cleanup)
  file_dialog.rs   native file / folder picker (IFileOpenDialog)
  icon.rs           embedded application icon (assets/icon.png)
  monitors.rs       monitor list + real monitor names (QueryDisplayConfig / EDID)
  keys.rs           egui key <-> Windows virtual-key mapping
  logging.rs       lightweight file logger
  ulid.rs           ULID generator (same ID format as MIDI Mixer)
  selftest.rs      `--selftest` implementation
  ui/               egui pages: theme (dark/light palettes), profiles, control, live,
                    settings, about, osd
assets/icon.png    application icon 256×256 (embedded into the executable)
assets/icon.ico    multi-size icon for the Windows exe resource (build.rs / winresource)
examples/make_icon.rs  icon generator (signed distance fields → PNG + ICO)
tools/ildump.py    IL disassembler used to analyse MIDI Mixer Core.dll
docs/REVERSE_ENGINEERING.md  full reverse engineering notes and verification evidence
CREDITS.md          credits
LICENSE              MIT license
install.ps1 / uninstall.ps1
dist/MAM.exe        latest release build
dist/MAM-Setup.exe  installer build (same binary, opens the installer)
```

## Releasing an update (for the maintainer)

The updater reads the **latest published GitHub Release** of
`justfarissss/mixer-application-midi`:

1. Bump `version` in `Cargo.toml`.
2. `cargo build --release`
3. Create a GitHub release whose tag is the version (e.g. `v1.4.1`) and attach the
   built executable as **`MAM.exe`** (the updater downloads this asset). Optionally
   attach the same file as **`MAM-Setup.exe`** for new installations. GitHub's asset
   `digest` (sha256) is verified by the app when present.
4. Connected installations pick it up automatically: silently at the next startup,
   or via the Update now / Later banner while running.

Example:

```powershell
Copy-Item .\target\release\mam.exe .\target\release\MAM-Setup.exe
gh release create v1.4.1 ".\target\release\mam.exe#MAM.exe" ".\target\release\MAM-Setup.exe#MAM-Setup.exe" --title "MAM 1.4.1" --notes "What changed…"
```

## Credits & licence

- **Creator / author**: F4R1S – [github.com/justfarissss](https://github.com/justfarissss)
- **Original software reverse engineered**: MIDI Mixer 2.7.3 by Jack Williams –
  [midi-mixer.com](https://www.midi-mixer.com), [github.com/midi-mixer](https://github.com/midi-mixer)
- **License**: MIT - see [`LICENSE`](LICENSE). Third-party crates keep their own
  licenses (eframe/egui, windows, midir, tray-icon, muda, image, winreg, etc.).
- **Full contributor list**: see [`CREDITS.md`](CREDITS.md).
