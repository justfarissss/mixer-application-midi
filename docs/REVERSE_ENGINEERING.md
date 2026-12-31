# Reverse engineering notes: MIDI Mixer 2.7.3 → Mixer Application MIDI

This document records how the original MIDI Mixer installation was
reverse-engineered and where every behaviour implemented by Mixer Application MIDI
comes from. All observations were made on this machine (Windows 11 x64).

## 1. Target artifacts

| Artifact | Size (bytes) | SHA-256 |
|---|---|---|
| `C:\Users\JustF4R1S\AppData\Local\Programs\midi-mixer-app\MIDI Mixer.exe` | 139,631,896 | `925CBE231EFAFF9EE82CCD46413556089E42AEBAE2B7948F4976958B28240013` |
| `...\resources\app.asar` (modified 2026-12-12) | 35,215,125 | `47D9F8167FBD577A2A2D687CCE4383FD5553DB75750618E1B24B9D3DEFCC48D6` |
| `...\resources\app.asar.backup-20261212-182041` (original 2022-09-26) | 35,142,662 | `E12134C104D449BD9BE339DE7B005D89AA20EB1387BEDB4B73EA12932C302E7D` |
| `...\resources\MIDI Mixer Core.exe` | 69,912,784 | `C37A3905DF40612826063214EFE9219DBA85610B7E3BFD8D77190DE066473D3C` |
| `...\resources\rust-keys.exe` | 629,888 | `C763628D41014087837C2FE04D953AE034493B5CF814257F45127C0A72CCED32` |
| `MIDI Mixer Core.dll` (extracted from the .NET bundle) | 523,776 | `BE3FEB7978D698C84B6CCC45F416168A9CCB1A313FEC7413B14FAA84DFDE5671` |
| `background.compiled.jsc` (V8 bytecode, inside app.asar) | 4,573,096 | `FFCDADD8A32796F60D69E0F598EEC62B42E2B74ED4485BD7CE025E7480189948` |

Version info (`(Get-Item 'MIDI Mixer.exe').VersionInfo`): `ProductName: MIDI Mixer`,
`FileVersion: 2.7.3`, `CompanyName: Jack Williams`.

`resources\app-update.yml`:

```yaml
provider: spaces
name: midi-mixer-storage
region: fra1
path: releases/
updaterCacheDirName: midi-mixer-app-updater
publisherName:
  - Jack Williams
```

The installed application weighs **319.5 MB in 79 files** (`Get-ChildItem -Recurse | Measure-Object Length -Sum`).

## 2. Electron shell (`MIDI Mixer.exe` + `app.asar`)

`MIDI Mixer.exe` is Electron **16.0.5** / Chromium **96.0.4664.55** (from the user agent logged by the harness:
`midi-mixer-app/2.7.3 Chrome/96.0.4664.55 Electron/16.0.5`).

### 2.1 ASAR extraction

An ASAR file starts with a pickle header:

```
offset 0: uint32 = 4
offset 4: uint32 = header_pickle_size      (330668 in app.asar)
offset 8: uint32 = header_pickle_payload  (330664)
offset 12: uint32 = header_json_length    (330659)
offset 16: JSON header (header_json_length bytes), zero padded to 4 bytes
file data starts at align4(16 + header_json_length) = 330676
```

(The first quick parse of the raw JSON header printed `a=4 b=330668 c=330664 d=330659`.)
Each entry in the JSON tree has `size` and a byte `offset` relative to the data start.
Extracting the original backup (`app.asar.backup-20261212-182041`) gives `base = 68660`.

`package.json` (912 bytes):

```json
{
  "name": "midi-mixer-app",
  "version": "2.7.3",
  "private": true,
  "description": "MIDI Mixer",
  "author": { "name": "Jack Williams", "email": "jack@jpwilliams.dev", "url": "https://jpwilliams.dev" },
  "resolutions": { "node-abi": "3.5.0" },
  "main": "background.js",
  "dependencies": {
    "cookie": "^0.4.1", "get-port": "5.1.1", "keytar": "7.7.0", "lodash.debounce": "4.0.8",
    "midi": "1.0.0", "remark-external-links": "8.0.0", "remark-html": "13.0.1",
    "remark-parse": "9.0.0", "tar": "^6.1.0", "unified": "9.2.0"
  },
  "homepage": "https://www.midi-mixer.com",
  "repository": { "type": "git", "url": "git+https://github.com/jpwilliams/midi-mixer-vue.git" }
}
```

(The repository is not public: GitHub search for `midi-mixer-vue` returns only an unrelated repository.)

`background.js` is a small webpack loader that initialises `bytenode` and requires `./background.compiled`
(`background.compiled.jsc`), i.e. the Electron main process is V8 bytecode. The current `app.asar`
(2026-12-12) additionally contains a `pathpin shim` (not from the original author) that tries to
re-bind stale session assignments every 10 s and logs to `%APPDATA%\midi-mixer-app\pathpin.log`;
`background.js.orig` is the clean loader. The presets, fonts, renderer bundle and `node_modules` are unchanged.

### 2.2 Renderer (`js/index.2dc47fe2.js`, 216,601 bytes, Vue 2)

IPC methods invoked through `ipcRenderer.invoke` (extracted from the bundle):

```
openUrl, openUrlAsWindow, getGroups, getSessions, getDevices, assignGroup, unassignGroup, assignButton,
getProfile, getButtons, dialog, getPresets, getProfileConfig, saveProfile, getActiveProfileName,
getActiveProfileIds, getAllMidiDevices, loadProfile, unloadProfile, removeProfile, getNextMidiMessage,
createShareLink, getScreens, getVersion, checkForUpdates, installUpdate, downloadUpdate, setPassthruDevice,
sendTestOutput, getPlugins, loadPlugin, unloadPlugin, getPluginAssignments, getPluginPage, getProfilePage,
getPluginStats, openPluginFolder, getPluginButtonTypes, getPluginIcon, getPluginSettingStatus,
pressPluginSettingButton, getAuthState, reloadEmailVerificationState, refreshPlugins, getReleaseChannel,
setReleaseChannel, removePlugin, screenView
```

Events sent from the main process to the renderer (`$api.on(...)`):

```
activeDeviceChanged, loadSharedProfile, buttonAssigned, deviceCreated, deviceUpdated, deviceRemoved,
pluginsChanged, sessionCreated, sessionUpdated, sessionRemoved, faderAssigned, updateError,
updateAvailable, updateNotAvailable, updateDownloaded, updateDownloading, devicesChanged, authChanged
```

Renderer constants:

- Control types: `Fader = "input-fader"`, `Button = "input-button"`, `Indicator = "output"`.
- MIDI commands (`command` field): `noteon`, `noteoff`, `poly aftertouch`, `cc`, `program`,
  `channel aftertouch`, `pitch`, `position`, `mtc`, `select`, `clock`, `start`, `continue`, `stop`,
  `activesense`, `reset`.
- Button types: `Media: Play`, `Media: Pause`, `Media: Stop`, `Media: Previous`, `Media: Next`,
  `Run file`, `Set default output device`, `Set default input device`, `Send key combination`.
- OSD positions: `topLeft`, `topRight`, `bottomLeft`, `bottomRight`.
- Settings defaults used by the renderer: `logarithmic = true`, `logarithmicCurve = 3` (steepness 2–10),
  `startOnBoot = true`, `startMinimised = false`, `updateHeartbeat = false`, `osd.enabled = true`,
  `osd.position = "topLeft"`, `autoUpdate = true`; settings keys are `settings.*`, `settings.osd.*`,
  `activeMidiDevices`, `activePassthruDevice`, `device.<profileId>.groups|buttons`.
- Channel is stored 0-based in JSON and displayed 1–16 in the UI
  (`sanitiseCurrentConfig`: `channel = clamp((a.channel ?? 1) - 1, 0, 15)`).

### 2.3 Main process strings (`background.compiled.jsc`)

Extracted printable strings (10,502 entries) show the main process implementation:

- Core helper path: `./resources/netcoreapp3.1/win-x64/MIDI Mixer Core.exe`, fallback `MIDI Mixer Core.exe`,
  argument/field `connectionPath`.
- Core request types: `ListenToAudioDevices`, `GetDeviceList`, `GetSessionList`, `GetDefaultDeviceList`,
  `GetSessionInFocus`, `UpdateGeneric`, `UpdateSession`, `UpdateDevice`, `UpdateFocus`,
  `SetDefaultAudioDevice`, `CycleDefaultAudioDevice`, `Reboot`, `MidiDevicesChanged`, `Log`,
  `BulkUpdate`, `UpdateDeviceMeter`, `UpdateSessionMeter`, `Action_MediaPlay`, `Action_MediaStop`,
  `Action_MediaNext`, `Action_MediaPrevious`, `Action_RunStoreApp`.
- Button types & Core actions: `Media: Play` / `MediaPlay`, `Media: Stop` / `MediaStop`,
  `Media: Pause`, `Media: Previous` / `MediaPrev`, `Media: Next` / `MediaNext`, `Run file` / `RunFile`,
  `Set default output device` / `SetDefaultOutputDevice`, `Set default input device` /
  `SetDefaultInputDevice`, `Send key combination` / `SendKeyCombination`.
- Key-combination helper: `./inputbot/target/release/rust-keys.exe` with `keyCode`, `ctrlKey`,
  `shiftKey`, `altKey`.
- Fader algorithm identifiers: `getInfiniteStepVal`, `totalSteps`, `volumeSteps`, `lastDistance`,
  `nearestStepIndexC`, `upDirection`, `downDirection`, `lastLevel`.
- Indicator / heartbeat identifiers: `indicator`, `muteIndicators`, `assignIndicators`, `runIndicators`,
  `meters`, `updateHeartbeat`, `meterThrottle`, `meterResetTimeoutDuration`,
  `meterThrottleTimeoutDuration`, `faderWatchTimeout`.

## 3. MIDI Mixer Core (.NET Core 3.1)

`MIDI Mixer Core.exe` is a self-contained .NET Core 3.1 single-file bundle (PE x86_64, product
`midi-mixer`, original filename `MIDI Mixer Core.dll`, version 1.0.1.0).

- `hostfxr_main` string present; bundle marker `8b1202b9 6a612038 727b9302 14d7a032 13f5b9e6 efae3318 ee3b2dce 24b36aae`.
- Bundle manifest at file offset `0x042A96FE`: marker `1`, **155 files**, bundle id `ehuuvpvo.vlq`.
  Each entry is `int64 offset, int64 size, uint8 type, 7-bit encoded length + UTF-8 path`, and the offsets
  are absolute file offsets.
  - `MIDI Mixer Core.runtimeconfig.json` @ `0x8F000`, 186 bytes:
    `{"runtimeOptions":{"tfm":"netcoreapp3.1","includedFrameworks":[{"name":"Microsoft.NETCore.App","version":"3.1.29"}]}}`
  - `MIDI Mixer Core.dll` @ `0x2EF1137`, 523,776 bytes (extracted to disk; SHA-256 above).
- The assembly has a CLI header, IL-only, one module, **116 TypeDefs / 791 MethodDefs**, MVID
  `a0d10225-4df1-45f7-9081-32a6a3b6a1bc`, target `.NETCoreApp,Version=v3.1`.
- It uses `ElectronCgi.DotNet` (JSON messages over the child process stdin/stdout) and `NAudio.CoreAudioApi`
  plus the `SoundSwitch` interop library (`IPolicyConfig`, `IPolicyConfigVista`, `IPolicyConfigX`,
  `IAudioPolicyConfigFactory`, `Windows.Media.Internal.AudioPolicyConfig`) to change the default endpoint.

### 3.1 IL disassembly (tools/ildump.py)

`tools/ildump.py` is a small .NET metadata + CIL disassembler (streams `#~`, `#Strings`, `#US`, `#Blob`;
tables Module, TypeRef, TypeDef, Field, MethodDef, MemberRef, AssemblyRef, NestedClass …).
Selected findings:

`Actions.Core::MediaPlay`:

```
newobj  <idn>              ; 179
stloc.0
call    keybd_event(179, 0, 0, 0)     ; 0xB3 = VK_MEDIA_PLAY_PAUSE
call    keybd_event(179, 0, 2, 0)     ; KEYEVENTF_KEYUP
ret
```

`Actions.Core::MediaStop` → `keybd_event(178, …)` (`0xB2` = VK_MEDIA_STOP),
`MediaNext` → `176` (`0xB0` = VK_MEDIA_NEXT_TRACK), `MediaPrevious` → `177` (`0xB1` = VK_MEDIA_PREV_TRACK),
`RunStoreApp` → shell launch (`Process.Start`).

`MixerWatcher.Core::ApplyGenericChange(GenericUpdateArgs change)` reads the properties
`SessionIds`, `SessionPaths`, `DeviceIds`, `Focus`, `Volume`, `VolumeSteps`, `Mute`, `Curve`
and applies them through `ApplyDeviceChange`, `ApplySessionChange` and `ApplyFocusChange`.
`ApplyFocusChange` resolves `GetForegroundSessionId` and then calls `ApplySessionChange`.

`MixerWatcher.Core::ApplySessionChange` computes the target volume with:

```
Math.Min(1.0, Math.Max(0.0, Math.Pow(volume, curve ?? 1.0)))
```

then (when `volumeSteps` is set) quantises with `StepsVolumeChange`, and calls
`AudioSessionControl.SimpleAudioVolume.set_Volume` and `SimpleAudioVolume.set_Mute`.
`ApplyDeviceChange` does the same for `AudioEndpointVolume`.

## 4. Runtime observation of the original app (instrumented copy)

Because the main process is V8 bytecode, a copy of the installation was run with an
instrumented `resources/app` directory (the original installation was not modified):

- `resources/app` = extracted `app.asar`.
- `background.js` prepended with a shim that wraps `ipcMain.handle`/`ipcMain.on`, `child_process.spawn`
  (logging the Core's stdin/stdout JSON), and the `midi` npm module prototypes (logging and injecting
  fake MIDI input messages). `app.setPath('userData', …)` was redirected to a copy of the real
  `%APPDATA%\midi-mixer-app` and `reg.exe` autostart writes were stubbed.
- `index.html` got a small script polling a command file to call `ipcRenderer.invoke(...)`
  from the real main process.

### 4.1 Observed data shapes

MIDI ports (`getAllMidiDevices`):

```json
{"inputs":["SMC-PAD-bt-2","SMC-PAD-bt-2-DAW","SMC-PAD-bt","SMC-PAD-bt-DAW","SMC-PAD","MIDIIN2 (SMC-PAD)","MIDIIN3 (SMC-PAD)"],
 "outputs":["Microsoft GS Wavetable Synth","SMC-PAD-bt-2","SMC-PAD-bt-2-DAW","SMC-PAD-bt","SMC-PAD-bt-DAW","SMC-PAD","MIDIOUT2 (SMC-PAD)","MIDIOUT3 (SMC-PAD)"]}
```

`getSessions` (map `sessionId → session`):

```json
{"sessionId":"\\Device\\HarddiskVolume2\\Program Files\\Google\\Chrome\\Application\\chrome.exe%b{00000000-0000-0000-0000-000000000000}",
 "name":"Google Chrome",
 "paths":["C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe"],
 "path":null,"icon":"data:image/png;base64,…","storeAppId":null,"volumeSteps":null,
 "volume":0.6497808,"curve":null,"mute":false,"isFocus":null,"removed":null,"created":true}
```

`getDevices` (map `deviceId → device`):

```json
{"name":"Line 3/4 (2- Audient EVO8)","icon":"data:image/png;base64,…","type":"output",
 "deviceId":"{0.0.0.00000000}.{19e8e38e-c409-4668-9862-89e6aa5c566a}",
 "volume":0,"volumeSteps":null,"curve":null,"mute":false,"removed":null,"created":true}
```

`getGroups` (map `profileId → [{id, name, assignments, volume, muted}]`):

```json
[{"id":"01M81DBCR3QTY1CP0T9HGN3D3N","name":"BROWSER",
  "assignments":[{"type":"session","paths":["C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe"]},
                   {"type":"session","paths":["C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe"]}],
  "volume":0.6497808,"muted":false},
 {"id":"01M909796V5CVMFSYW0FPKZANZ","name":"SPEAKER",
  "assignments":[{"type":"device","id":"{0.0.0.00000000}.{df770afc-4e30-4015-81de-ec5f0c2f629f}"},
                   {"type":"device","id":"{0.0.0.00000000}.{19e8e38e-c409-4668-9862-89e6aa5c566a}"}],
  "volume":0,"muted":false}]
```

`getButtons` (map `profileId → [{id, type, typeData}]`): buttons that are **not** used by a group:

```json
{"01M81DA8GVRDH78N214ADWDN95":[
  {"id":"01M92MSA06YTCV5DSGYGFSS1VG","type":"Media: Pause","typeData":{}},
  {"id":"01M92MSG4E7N3QF70RP2ZT71WT","type":"Media: Stop","typeData":{}},
  {"id":"01M92MSTD4MW6P0CPRYM35FRDA","type":"Media: Next","typeData":{}},
  {"id":"01M92MV3BR3D2QJ5P0X12K92FB","type":"Media: Previous","typeData":{}}]}
```

Config files (`%APPDATA%\midi-mixer-app\user-settings.json` and `profiles/<id>/spec.json`):

- `user-settings.json`: `userId`, `upgradedLegacyProfiles`, `settings{startOnBoot, releaseChannel,
  startMinimised, updateHeartbeat, osd{enabled, extended, position, screen}, logarithmic,
  logarithmicCurve, analytics, autoUpdate}`, `activeMidiDevices{<profileId>: true}`,
  `activePassthruDevice`, `device{<profileId>{groups{<groupId>:[assignment,…]},
  buttons{<controlId>{type,data}}}}`.
- `spec.json`: `name`, `input`, `output`, `preset` (only in memory), `groups{<id>{name, faders,
  indicators, meters, mute, muteIndicators, assign, assignIndicators, run, runIndicators}}`,
  `controls{<id>{name,type,command,channel,control,minValue,maxValue,pushValue,velocitySensitive,
  automaticIndicator,delta{up,down,steps,upDirection,downDirection},isTrusted}}`.
- 14 bundled presets in `app.asar/profiles/<id>/spec.json` (Akai LPD8, Akai MPK Mini mkII,
  Behringer X-TOUCH MINI, Behringer X-Touch Extender, Behringer X32 Producer, iCON Platform M+,
  iCON QCON Pro G2, Intech Studio PO16, Korg nanoKONTROL2, Korg nanoKONTROL Studio,
  Akai Professional Fire, Teenage Engineering OP-1, Ungodly Design Launch Pad,
  Worlde EasyControl.9).
  *(These presets are **not** bundled in Mixer Application MIDI – see section 7.)*

### 4.2 Observed MIDI → Core behaviour

Injecting MIDI messages into the real main process (`midi` module prototype patched to emit
`'message'` events) produced these Core requests (`CORE>` lines) and MIDI output (`MIDIOUT`):

| Injected MIDI | Core request from main process | Effect |
|---|---|---|
| `B0 20 6F` (CC 32 = 111, fader of group BROWSER) | `UpdateGeneric {"volume":0.8740157480314961,"curve":3,"sessionPaths":["C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe","C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe"]}` | Core replies `{"result":true}`; Chrome session volume becomes `0.6676637` = `(111/127)^3` |
| `B0 00 7F` (button assigned as group Mute) | `UpdateGeneric {"mute":true,"sessionPaths":[…]}` | Chrome becomes muted |
| `B0 00 00` (release) | *(none)* | nothing |
| `B0 00 7F` (second press) | `UpdateGeneric {"mute":false,"sessionPaths":[…]}` | unmuted |
| `B0 20 6E` (CC 32 = 110) | `UpdateGeneric {"volume":0.8661417322834646,"curve":3,…}` | volume `0.6497808` = `(110/127)^3` |

Volume indicators (control `LED CH1`, output CC 40 ch 0, min 0 max 127):

```
MIDIOUT [176,40,109.99999846959777]     ; 0.8661417 * 127  (CC 40, channel 0)
MIDIOUT [176,0,127]                      ; automatic indicator of the mute button while muted
MIDIOUT [176,0,0]                        ; …while unmuted
```

Heartbeat with `settings.updateHeartbeat = true`:

- the current indicator values (`[176,0,0]`) were re-sent every ~150 ms,
- `MIDIOUT ["240",0,0,247]` (SysEx `F0 00 00 F7`) was sent exactly every 5 s
  (15:02:40.260, 15:02:45.853, 15:02:50.853, 15:02:55.853, 15:03:00.852).

Core → main events observed (same JSON-line protocol):

```
{"type":"REQUEST","request":{"type":"UpdateSessionMeter","id":"<uuid>","args":{"sessionId":"…","meterLevel":0.20785522,"isFocus":false,"paths":["…"],"volume":0.7620137,"mute":false}}}
{"type":"REQUEST","request":{"type":"UpdateDeviceMeter","id":"<uuid>","args":{"deviceId":"{0.0.0.00000000}.{…}","meterLevel":0.008000518}}}
{"type":"REQUEST","request":{"type":"BulkUpdate","id":"<uuid>","args":{"sessions":{…},"devices":{},"defaultDevices":{},"midiDevicesChanged":…}}}
```

Main → Core requests observed at startup: `ListenToAudioDevices` with args `{"deviceIds":[]}`,
responses `{"type":"RESPONSE","response":{"id":"<uuid>","result":"null"}}`.

The Core log (`%APPDATA%\midi-mixer-app\logs\main.log`) was flooded with
`Foreground checking for session … took longer than expected; event overwritten with later event`
(1,394 of 1,424 log blocks in the sample).

### 4.3 Network / account features removed

- `electron-updater` with `app-update.yml` (Spaces provider `midi-mixer-storage`, region `fra1`,
  path `releases/`), `checkForUpdates`, `downloadUpdate`, `installUpdate`, release channels
  (`latest`/`alpha`), `settings.autoUpdate`.
- Sentry (`sentry.compiled.jsc`, `sentry-electron.scope`/`ping` IPC, `sentry/` cache dir).
- Firebase Auth/Firestore bundle in `auth.html`/`js/auth.*.js` (`midi-mixer-prod`, `versatile-now-310610`,
  Stripe/Patreon/Ko-fi account UI).
- Google Analytics (`www.google-analytics.com` requests every ~4 minutes in `main.log`).
- Headway changelog widget (`https://cdn.headwayapp.co/widget.js`, account `7LZ5Zy`).
- Share links (`https://share.midi-mixer.com/`), downloads (`https://download.midi-mixer.com`),
  help (`https://docs.midi-mixer.com`), plugin marketplace / Node plugin host.

## 5. Mapping to Mixer Application MIDI (Rust)

| Original behaviour | Mixer Application MIDI implementation |
|---|---|
| Electron main process + renderer IPC | `src/app.rs` (eframe/egui) + `src/engine.rs` (engine thread) |
| `MIDI Mixer Core.exe` WASAPI sessions | `src/audio.rs`: `IAudioSessionManager2` → `IAudioSessionEnumerator` → `IAudioSessionControl2` (PID → `QueryFullProcessImageNameW`), `ISimpleAudioVolume`, `IAudioMeterInformation` |
| `MIDI Mixer Core.exe` devices | `IMMDeviceEnumerator::EnumAudioEndpoints`, `IMMDevice::OpenPropertyStore(PKEY_Device_FriendlyName)`, `IAudioEndpointVolume`, `IAudioMeterInformation` |
| `SoundSwitch`/`Windows.Media.Internal.AudioPolicyConfig` | `src/audio.rs`: custom `IPolicyConfig` COM interface (`f8679f50-850a-41cf-9c72-430f290290c8`, CLSID `870af99c-171d-4f9e-af0d-e63df40c2bc9`) `SetDefaultEndpoint` for Console/Multimedia/Communications roles |
| `midi` npm package (RtMidi) | `src/midi.rs` (`midir`) |
| MIDI message parsing (`midi-mixer` main process) | `src/midi_msg.rs` |
| `UpdateGeneric` volume/curve/mute | `Engine::apply_group_volume` / `toggle_group_mute` in `src/engine.rs` (`volume = fraction^curve`) |
| `Actions.MediaPlay…` keybd_event | `src/actions.rs` `media_play_pause`, `media_stop`, `media_next`, `media_previous` |
| `rust-keys.exe` | `src/actions.rs` `send_key_combination` (`SendInput`) |
| `RunFile`, `RunStoreApp` | `src/actions.rs` `run_file`, `run_store_app` |
| Indicators / heartbeat / SysEx | `Engine::update_indicators`, `Engine::tick` (150 ms / 5 s, `HEARTBEAT_SYSEX`) |
| `electron-store` config + `spec.json` profiles | `src/config.rs` (same JSON schema, unknown keys preserved) |
| `app.setLoginItemSettings` / `reg.exe ADD …Run` | `src/autostart.rs` (`HKCU\…\Run` value `Mixer Application MIDI`) |
| `pathpin shim` added to `app.asar` in 2026-12 | `Engine::follow_paths` (normalised path / exe-name matching, de-duplication, persisted) |
| Preset profiles in `app.asar/profiles` | **Removed** – no device presets are bundled; every profile is created by the user (universal for any MIDI controller) |
| `osd.html` + `js/osd.*.js` OSD window | `src/ui/osd.rs` (transparent click-through egui viewport) |
| Tray menu (`Open UI`, `Restart`, `Quit`) | `src/app.rs` + `tray-icon` / `muda` |
| ULID IDs | `src/ulid.rs` |

## 6. Verification of Mixer Application MIDI

### 6.1 Unit tests

```
cargo test
running 44 tests
test autostart::tests::run_command_starts_minimised ... ok
test config::tests::assignment_roundtrip ... ok
test config::tests::curve_defaults ... ok
test config::tests::extra_inputs_roundtrip ... ok
test config::tests::path_keys ... ok
test config::tests::preserves_unknown_fields ... ok
test engine::tests::auto_detects_absolute_endless_encoder ... ok
test engine::tests::auto_detects_relative_encoder ... ok
test config::tests::no_bundled_presets ... ok
test engine::tests::control_matching ... ok
test engine::tests::delta_fraction_moves_smoothly ... ok
test engine::tests::rebind_does_not_cross_discord_and_canary ... ok
test engine::tests::rebind_matches_normalised_discord_path ... ok
test engine::tests::rebind_skips_when_path_already_live ... ok
test engine::tests::signed_diff_and_relative_clicks ... ok
test engine::tests::volume_curve ... ok
test engine::tests::dedupe_merges_same_exe ... ok
test engine::tests::osd_fade_in_not_restarted_by_new_events ... ok
test i18n::tests::english_is_default_and_identity ... ok
test i18n::tests::indonesian_lookup ... ok
test ui::profiles::tests::controller_name_from_port ... ok
test i18n::tests::language_codes ... ok
test midi_msg::tests::config_names_roundtrip ... ok
test config::tests::custom_profile_roundtrip ... ok
test i18n::tests::format_placeholders ... ok
test midi_msg::tests::encode_cc ... ok
test midi_msg::tests::parse_cc ... ok
test midi_msg::tests::parse_pitch ... ok
test midi_msg::tests::sysex_is_ignored ... ok
test ui::control::tests::midi_summary_formats ... ok
test ui::control::tests::usage_summary_merges_group_roles_and_action ... ok
test ui::profiles::tests::assignment_rows_merge_devices_by_id ... ok
test ui::profiles::tests::assignment_rows_merge_duplicate_exe_paths ... ok
test midi_msg::tests::parse_note_on_off ... ok
test midi_msg::tests::parse_program_and_aftertouch ... ok
test ulid::tests::encode_known_value ... ok
test ulid::tests::ulid_format ... ok
test updater::tests::draft_and_prerelease_are_ignored ... ok
test updater::tests::release_json_parsing ... ok
test updater::tests::sha256_known_value ... ok
test updater::tests::tag_parsing ... ok
test updater::tests::url_splitting ... ok
test updater::tests::version_comparison ... ok
test audio::tests::can_enumerate_audio ... ok
test result: ok. 44 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.07s
```

### 6.2 Live WASAPI self-test (`midi-mixer-rs.exe --selftest`, release build)

```
[PASS] Found 16 audio endpoints
[PASS] Default output device: Some("{0.0.0.00000000}.{19e8e38e-c409-4668-9862-89e6aa5c566a}")
Found 19 audio sessions
Using session: opencode-desktop (C:\Users\JustF4R1S\AppData\Local\Programs\ai.opencode.desktop\opencode-desktop.exe) vol=1.0000 mute=false
[PASS] Fader CC32=110 -> volume 0.64978 (expected 0.64978)
[PASS] Mute button toggled mute Some(false) -> Some(true)
[PASS] Button release does not change mute
[PASS] Second press toggles mute back (Some(false))
[PASS] Linear curve CC32=64 -> volume 0.50394 (expected 0.50394)
[PASS] Restored original volume 1.0000 (now 1.0000)
[PASS] IPolicyConfig::SetDefaultEndpoint no-op OK (default still {0.0.0.00000000}.{19e8e38e-c409-4668-9862-89e6aa5c566a})
ALL PASS
```

The test uses an inactive session, restores its original volume/mute, and calls
`SetDefaultEndpoint` with the already-default device (no change).

### 6.3 End-to-end UI test (debug build, injected MIDI input)

The debug build accepts raw MIDI lines from a file (`MM_RS_TEST_INPUT`, debug builds only) and feeds
them through the same `handle_midi_message` path as a real MIDI port. With a copy of the user's
configuration (plus a mute button and an indicator control):

- injecting `B0 20 6E` (CC 32 = 110) → profile page shows `BROWSER 65%` and sidebar
  `last: CC 32 (ch 1) = 110`; OSD window appears with `BROWSER 49%` (actual volume `0.64978`),
  bar at the fader position; the Core-equivalent WASAPI calls set Chrome's volume to `0.64978`.
- injecting `B0 00 7F` (mute button) → main UI shows `BROWSER MUTED 49%`; OSD shows the red
  `MUTED` badge; subsequent WASAPI calls set `mute = true`.
- screenshots of every page were captured with `CopyFromScreen` and reviewed.

Other window-behaviour checks (with `user32` enumeration):

- `--minimised`: main window `vis=False` after 4 s, process alive, tray icon created.
- MIDI input while hidden: OSD window `vis=True 'Mixer Application MIDI OSD'`, main window still `vis=False`.
- second instance: exits with code 0, first instance's window becomes `vis=True`.
- `WM_CLOSE` on the main window: process stays alive, window becomes `vis=False` (hide to tray).

### 6.4 Performance measurements (release build)

```
release exe: 7,808,000 bytes (7.45 MB)
hidden (--minimised), no MIDI input: working_set=78.7MB private=75.9MB cpu_avg=1.88%
hidden (--minimised), active profile: working_set=78.9MB private=75.8MB cpu_avg=2.97%
UI visible, Profiles page (30 fps):   working_set=90.3MB private=89.4MB cpu_avg=16.41%
UI visible, Control page (30 fps):    working_set=89MB private=87.1MB cpu_avg=9.06%
UI visible, Live mixer (60 fps):      working_set=89.7MB private=86.2MB cpu_avg=20%
```

Measured on v1.3.2 (Mixer Application MIDI) while the original Electron app was still running in the
background. Peak meters and the OSD run at 60 fps while visible (the user asked for smoother
visuals even at the cost of some GPU/CPU); Profiles and Control run at 30 fps, Settings and About
at 10 fps.

Original MIDI Mixer on the same machine: 6 `MIDI Mixer.exe` processes with working sets
89.3 + 82.0 + 105.6 + 41.6 + 111.4 + 24.4 = 454.3 MB plus `MIDI Mixer Core.exe` 82.1 MB
≈ 536 MB, 319.5 MB on disk.

### 6.5 Config compatibility check

Running the release build against the real `%APPDATA%\midi-mixer-app` (with autostart writes
disabled via `MM_RS_NO_AUTOSTART=1`):

```
Config directory: C:\Users\JustF4R1S\AppData\Roaming\midi-mixer-app
Start minimised: true
Activated profile "New profile" (01M81DA8GVRDH78N214ADWDN95): input "MIDIIN2 (SMC-PAD)", output "MIDIOUT2 (SMC-PAD)"
user-settings unchanged: True
WS=76.4MB Private=77MB Threads=18
```

The same config written back by Mixer Application MIDI still contains all original keys (including
`userId`, `releaseChannel`, unknown/future keys preserved through `#[serde(flatten)]`).

## 7. Changes requested by the user

### 7.1 Bundled device presets removed

The original MIDI Mixer ships 14 device presets (section 4.1). At the user's request those presets
were **removed** from Mixer Application MIDI so the app is fully universal – any MIDI controller can be used
by creating controls (fader / button / indicator) in a profile, with optional MIDI learn:

- deleted `assets/presets/*.json` (14 files) and `src/presets.rs`;
- `ConfigStore` no longer has a `preset_profiles` map or `is_preset()`; only profiles found in
  `%APPDATA%\midi-mixer-app\profiles\<id>\spec.json` are loaded;
- the UI no longer shows PRESET badges / "Copy to my profiles"; every profile is editable and
  deletable;
- the `preset` field of `Profile` is kept only for JSON compatibility with the original app
  and is always written as `false`;
- tests: `config::tests::no_bundled_presets` (the original preset IDs are unknown and the
  profile list is empty on a fresh config) and `config::tests::custom_profile_roundtrip`
  (create → rename → add group → save → reload).

`--dump-config` on the real machine after the change lists only the user's profile:

```
errors: []
profile 01M81DA8GVRDH78N214ADWDN95 preset=false name="New profile" input="MIDIIN2 (SMC-PAD)" groups=6 controls=11
```


### 7.2 Assignments: duplicate entries merged into one row

- The Assignments tab now groups the assignment entries of a group by executable file name
  (sessions), device id, or `focus` before rendering: one row per application/device, with a
  `· N paths` hint when several config entries (e.g. 9 different DiscordCanary version paths)
  belong to the same app (image 1).
- `ui::profiles::build_assignment_rows` is a pure function (unit tested):
  - `C:\…\Discord\app-1.0.9270\Discord.exe`, `…\app-1.0.9271\Discord.exe`,
    `…\phoenix-2.0.102170\Discord.exe` → one `Discord.exe` row with 3 entries.
  - Duplicate device entries → one row with 2 entries.
- `Remove` removes every folded entry at once. `GroupState.targets` is de-duplicated too, so the
  group header shows `Discord, lightcord, DiscordPTB, …` once each.
- Tests: `ui::profiles::tests::assignment_rows_merge_duplicate_exe_paths`,
  `ui::profiles::tests::assignment_rows_merge_devices_by_id`.

### 7.3 Smoother audio visualisation + OSD

- **Engine** (`src/engine.rs`): peak meters are sampled every 16 ms (`PEAK_INTERVAL`) while
  visible (Live mixer page, OSD, or a group with meter indicators) and smoothed with an instant
  attack + exponential release (`PEAK_HALF_LIFE_SECS = 0.14`).
- **UI** (`src/app.rs`): 60 fps repaint while the OSD is visible or the Live mixer page is open,
  30 fps on Profiles/Buttons, 10 fps on Settings/About. Hidden in the tray, the full egui pass only
  runs while the OSD is active (`RequestPaintWhileHidden`), otherwise `App::logic` ticks cheaply.
- **OSD** (`src/ui/osd.rs`): fade-in over 100 ms, fade-out over 350 ms, slide-in ease-out, and a
  time-based low-pass filter for the volume bar, so the bar glides instead of jumping.
- Observed frame rate with `MM_RS_DEBUG_FPS=1` on the Profiles page: 30 fps idle, rising to
  50–57 fps (1-second buckets) while the OSD was shown.
- OSD duration: 1.9 s after the last change.

### 7.4 UI redesign with the anti-slop rules

The skill [`miqdadbadjuber/anti-slop`](https://github.com/miqdadbadjuber/anti-slop)
(`skills/antislop-ui/SKILL.md`, fetched and read in full) was applied while keeping the original
MIDI Mixer identity (deep purple surfaces, "bright sun" yellow accent):

- **One accent**: bright-sun yellow `#FBBF24` for the active navigation item, active tab
  underline, toggle and meter indicators; purple is now only a muted selection/logo colour instead
  of a gradient on everything. Semantic colours (green/red/blue) only mark real state.
- **No emoji as decoration**: the emoji nav icons (🎵 🔘 🔊 ⚙ ℹ) were dropped; the sidebar is
  text-only with a drawn 3-fader logo mark.
- **No pill badges**: `PRESET`/`CUSTOM`/`LOADED` capsules were replaced with small coloured
  status text (`LOADED`, `MUTED`, `NOT RUNNING`, percentages).
- **Fewer boxes / no nested cards**: each page is now a flat list on the background with hairline
  separators; one panel level only (`theme::panel`), inner sections use `section_title` +
  `Separator`. Role rows in Groups are single-line (label · chips · "+ Add"), so all 9 roles fit on
  one screen without scrolling.
- **Smaller radii & densities**: radii 5–8 px (no 12 px cards + pill everything), spacing 6/5,
  button padding 9/4, interaction height 24 px, smaller font sizes (13.5 body / 11.5 muted).
- **Meaningful dots only**: every coloured dot marks a real state (running app, loaded profile,
  control type).
- **Compact pages**: Live mixer rows are one line each (name, path, slider, %, mute, peak bar);
  Settings is a two-column layout; the "Original MIDI Mixer" card is gone (see 7.6).
- **Quiet destructive actions**: Delete/Clear/Remove are text buttons instead of red filled
  buttons everywhere.

### 7.5 Real monitor names in the OSD screen selector

`src/monitors.rs` uses `QueryDisplayConfig` + `DisplayConfigGetDeviceInfo` for both
`DISPLAYCONFIG_SOURCE_DEVICE_NAME` (GDI name like `\\.\DISPLAY1`) and
`DISPLAYCONFIG_TARGET_DEVICE_NAME` (`monitorFriendlyDeviceName`, i.e. the EDID monitor name).

```
> midi-mixer-rs.exe --dump-monitors
"\\\\.\\DISPLAY1" | name="VG249QM5A" | 1920x1080 at 0,0 | primary=true
"\\\\.\\DISPLAY5" | name="DELL U2412M" | 1200x1920 at -1200,-569 | primary=false
"\\\\.\\DISPLAY2" | name="24G2W1G5" | 1920x1080 at 1920,116 | primary=false
```

The dropdown shows `VG249QM5A (1920×1080) · primary`, `DELL U2412M (1200×1920)`,
`24G2W1G5 (1920×1080)`; the selection is stored by GDI device name in `settings.osd.screen`.

### 7.6 "Original MIDI Mixer" section removed – auto-start is replaced automatically

- The "Original MIDI Mixer" settings card (remove legacy autostart / disable original auto-update)
  was removed from the UI.
- On every start (unless `MM_RS_NO_AUTOSTART=1`) the app:
  - deletes the legacy `MIDI Mixer` value from `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`
    and logs `Removed the original MIDI Mixer auto-start entry (replaced by Mixer Application MIDI)`;
  - writes `Mixer Application MIDI` = `"<exe path>" --minimised` when `settings.startOnBoot` is true
    (default `true`), or removes its own value when false.
- `settings.startMinimised` now defaults to `true`, and the auto-start command line always
  contains `--minimised`, so after a Windows boot the app is already running in the system tray
  (`main.rs`, `autostart.rs`, unit test `autostart::tests::run_command_starts_minimised`).
- `--minimised` + `RequestPaintWhileHidden` is verified: the main window stays `vis=False` while the
  OSD window `Mixer Application MIDI OSD` is `vis=True`.

### 7.7 Controller presets & extra MIDI inputs

- **No bundled presets** (section 7.1). Every profile is the user's own controller preset.
- A profile can listen to **several MIDI inputs at once**: `Profile::extra_inputs()` reads
  `extraInputs` from the profile JSON (an extra field the original app ignores),
  `set_extra_inputs()` writes it, `all_inputs()` returns primary + extras.
  `MidiDevice` now holds a list of `midir` input connections; `Engine::load_profile` opens the
  primary input (required) plus every extra input that is present, and `reconnect_devices` opens /
  closes individual inputs as devices come and go.
  UI: `+ Extra input` combo box in the profile header; the profile list and "Active controllers"
  footer show e.g. `MIDIIN2 (SMC-PAD) + MIDIIN3 (SMC-PAD)`.
- **Auto-load controller presets**: new setting `autoLoadControllers` (default `true`).
  `Engine::reconnect_devices` loads any profile whose MIDI controller is connected unless it was
  explicitly unloaded (`activeMidiDevices[id] = false`), so plugging in two controllers loads
  both profiles and both work at the same time. Tested with `activeMidiDevices = {}`:
  the log shows `Activated profile "New profile" (…): inputs ["MIDIIN2 (SMC-PAD)", "MIDIIN3 (SMC-PAD)"], …`.
- **Auto-naming**: profiles still called "New profile" are renamed after their controller on
  startup or when an input is selected in the UI:
  `MIDIIN2 (SMC-PAD)` → `SMC-PAD` (`config::controller_name`, logged as
  `Naming profile <id> after its controller: "SMC-PAD"`).
- Tests: `config::tests::extra_inputs_roundtrip`, `config::tests::custom_profile_roundtrip`.

### 7.8 Credits and GitHub

- `LICENSE` (MIT) and `README.md` credit: **Created by F4R1S** (github.com/justfarissss),
  **AI contribution: OpenCode (AI coding agent)**, reverse engineered from MIDI Mixer 2.7.3 by
  Jack Williams.
- The About page lists the same credits plus a plus/minus comparison.
- Repository: `https://github.com/justfarissss/midi-mixer-rs`.

## 8. Second round of user requests (v1.2.0)

### 8.1 Profiles: dropdown instead of a long list

`src/ui/profiles.rs` – `profile_selector()` is an `egui::ComboBox` ("Profile") at the top of the
Profiles page and of the Control page; it lists every profile as `<name> · <inputs>` and replaces
the left-hand profile list. Creating a profile ("+ New profile") selects it automatically via
`EngineEvent::ProfileCreated`.

### 8.2 Assignments: collapsible groups

Each group in the Assignments tab is now a collapsible row with a triangle
(`collapse_arrow`), the group name, live volume / muted state and a summary
(`N active · N assigned`). Clicking the row expands or collapses its assignment list
(state kept in `UiState::expanded_groups`); *Expand all* / *Collapse all* buttons
toggle every group. All groups start collapsed, so the page is a few rows tall instead of a
long scroll. *Assign application / audio device* combos and *Clear* are only shown while the
group is expanded.

### 8.3 Duplicate assignments merged (image 1)

`build_assignment_rows()` folds all assignment entries of a group that share the same
executable file name (sessions), the same device id, or `focus` into one visual row. The row
shows the number of distinct paths (`· 9 paths`, hover shows every path) and its *Remove*
button removes all folded entries. Group targets are de-duplicated too. Tests:
`ui::profiles::tests::assignment_rows_merge_duplicate_exe_paths`,
`ui::profiles::tests::assignment_rows_merge_devices_by_id`.

### 8.4 "Buttons" page → unified "Control" page (image 3)

The old Buttons page and the Controls tab of Profiles were merged into one page,
`src/ui/control.rs`, named **Control** in the sidebar. The page lists **every control of the
selected profile** in a table:

| Name | Type | MIDI | last | Used by | Learn |
|---|---|---|---|---|---|
| PAUSE | BUTTON | CC · 3 · Ch 14 | — | Action · Media: Pause | Learn |
| PLAY | BUTTON | CC · 0 · Ch 1 | — | BROWSER · Mute; BROWSER · Mute LEDs; Action · Media: Play | Learn |
| CH 1 | FADER | CC · 32 · Ch 1 | last 110 | BROWSER · Volume | Learn |
| LED CH1 | LED | NoteOn · 40 · Ch 1 | — | BROWSER · Volume LEDs | |

- `midi_summary()` formats the command, number and channel (`CC · 32 · Ch 1`,
  `NoteOn · 60 · Ch 10`, `Pitch · Ch 9`, plus `rotary` / `push N` hints).
- `usage_summary()` lists every group role (`BROWSER · Volume`, `MUSIC · Volume LEDs`, …) and
  the global button action (`Action · Media: Play`).
- The last value column is filled from `ActiveProfileInfo::values` (new: the engine stores the
  last raw MIDI value per control id in `ActiveDevice::control_values`).
- Clicking a row opens the full control editor below the table (name, type, command, channel,
  number, MIDI learn, delta / infinite rotary, push value, velocity sensitive, automatic
  indicator, min/max, test output, delete).
- For buttons the editor also contains the **Button action** section (same actions as before:
  Media Play/Pause/Stop/Next/Previous, Run file, Set default output/input device, Send key
  combination, with their configuration UI) – so Play/Pause/… can be changed in the same place.
- The MIDI monitor is shown at the bottom of the Control page (and of the Live mixer page).

Tests: `ui::control::tests::midi_summary_formats`,
`ui::control::tests::usage_summary_merges_group_roles_and_action`.

### 8.5 New name and icon: Mixer Application MIDI (MAM)

- Product name: **Mixer Application MIDI**, short name **MAM**
  (`config::APP_NAME`, `config::APP_SHORT`). The executable is now `mam.exe`, the log file
  `mam.log`, the single-instance mutex `Local\Mixer Application MIDI Single Instance`, the
  Run key value `Mixer Application MIDI`, the window title "Mixer Application MIDI", tray
  tooltip "Mixer Application MIDI (MAM) v1.2.0", and the sidebar header
  "Mixer Application / MIDI · MAM".
- New icon drawn analytically by `examples/make_icon.rs` (signed-distance fields, 512×512 →
  downsampled): a dark purple rounded tile with three fader tracks and yellow / white / green
  knobs. It writes:
  - `assets/icon.png` (256×256, 13,579 bytes) – embedded at runtime with `include_bytes!` in
    `src/icon.rs`, decoded with the `image` crate and used for the tray icon, the window icon
    and the sidebar logo;
  - `assets/icon.ico` (16/24/32/48/64/128/256 px, 55,183 bytes) – embedded as the Windows
    executable icon and version resource by `build.rs` using `winresource`
    (ProductName "Mixer Application MIDI", FileDescription "Mixer Application MIDI (MAM)",
    CompanyName "F4R1S", OriginalFilename "mam.exe").
- `--dump-monitors` was added while testing the monitor-name feature (see 7.5).

### 8.6 Verification for v1.2.0

- `cargo test`: 29 passed, 0 failed.
- `mam.exe --selftest` (release): ALL PASS.
- Screenshots reviewed: Profiles (collapsed / expanded), Control, Live mixer, Settings, About.
- Release exe: 7,605,248 bytes (7.25 MB).
- The profile editor still writes the same JSON schema; `extraInputs` and all other unknown keys
  are preserved (`config::tests::extra_inputs_roundtrip`).

## 9. Third round of user requests (v1.3.0)

### 9.1 Dark mode + light mode (original MIDI Mixer look)

- `src/ui/theme.rs` now holds two `Palette` tables (`DARK` = default, `LIGHT`) and a runtime
  `ThemeMode` (`set_mode`, `mode`, `pal()`). Every UI colour is read through accessors such as
  `c_text()`, `c_surface()`, `c_accent()`, `c_sidebar()`, so all pages follow the active theme.
- **Light theme** follows the original MIDI Mixer renderer: martinique purple sidebar
  (`#3B2A50`, light text), near-white content area (`#F4F2F8`), white panels (`#FFFFFF`),
  dark text (`#1F1A2B`), amber accent (`#B45309`) and the MIDI Mixer yellow bar on the active
  navigation item. OSD also becomes a white card in light mode (like `osd.html` in the original).
- Stored as `settings.theme` = `"dark"` | `"light"` in `user-settings.json` (unknown to the
  original app, ignored by it). Switchable in **Settings → Appearance**.
- `src/ui/theme.rs` also replaced the old flat constant names with functions, so there are no
  theme-specific colours baked into pages anymore.

### 9.2 English by default + language picker

- New `src/i18n.rs`: English strings are the keys and the default language; a
  `translate_id()` match table holds Bahasa Indonesia translations (~280 entries).
  `tr("…")` and `tr_fmt("… {}", &[args])` are used for every user-visible string in
  `app.rs`, `ui/profiles.rs`, `ui/control.rs`, `ui/live.rs`, `ui/settings.rs`,
  `ui/about.rs`, `ui/osd.rs`.
- `settings.language` = `"en"` (default) | `"id"`, selectable in **Settings → Appearance**
  as *English* / *Bahasa Indonesia* (native names, never translated).
- The tray menu, window title, toasts, group role labels, button action types and MIDI
  command names are translated too; dynamic strings such as button types go through
  `ui::control::tr_static()`.
- Tests: `i18n::tests::english_is_default_and_identity`,
  `i18n::tests::indonesian_lookup`, `i18n::tests::format_placeholders`,
  `i18n::tests::language_codes`.

### 9.3 Online auto-update via GitHub Releases (always on)

- New `src/updater.rs` using **WinHTTP** (`Win32_Networking_WinHttp`, no extra TLS crate)
  and `sha2` for SHA-256 verification. Constants:
  `REPO = "justfarissss/mixer-application-midi"`,
  `API_LATEST = "https://api.github.com/repos/justfarissss/mixer-application-midi/releases/latest"`,
  `RELEASES_PAGE = "https://github.com/justfarissss/mixer-application-midi/releases"`,
  `ASSET_NAME = "MAM.exe"`.
- `check_latest()` downloads the latest-release JSON, `parse_release()` reads
  `tag_name`, `name`, `body`, `html_url` and the assets (`name`, `browser_download_url`,
  `size`, `digest` = `sha256:…`), ignoring draft/pre-release releases, preferring the asset
  named `MAM.exe` (case-insensitive) and falling back to the first `.exe` asset.
- `version_newer(latest, current)` compares the numeric major.minor.patch version
  (leading `v` stripped, pre-release suffix ignored).
- **Silent startup update**: in `main()` (before the UI and the engine start),
  `updater::silent_update_at_startup()` checks GitHub; when a newer release exists it
  downloads the asset to `%LOCALAPPDATA%\MixerApplicationMIDI\update\MAM-update.exe`
  (`http_download` via WinHTTP), verifies the SHA-256 digest when the API provides one,
  renames the running exe to `.old`, copies the new exe in place, starts it with the same
  arguments and exits. No prompt, no click.
- **While running**: a background updater thread (`spawn_updater`) is checked every 30 minutes
  (first after 5 seconds); when a newer version is found the UI shows a banner
  “Update available: vX (you have vY)” with **Update now** / **Later**, and a progress bar while
  downloading. Pressing *Update now* downloads, verifies, swaps the exe and restarts.
- The Settings → Updates section always shows *Auto-update from GitHub Releases: ON (cannot be
  disabled)*; there is no UI switch to disable it.
- CLI diagnostic: `mam.exe --check-update` prints the latest release metadata.
- Tests: `updater::tests::version_comparison`, `tag_parsing`, `release_json_parsing`,
  `draft_and_prerelease_are_ignored`, `url_splitting`, `sha256_known_value`.

**End-to-end verification** (v1.2.9 test build against the real v1.3.0 GitHub release):

```
[info] Mixer Application MIDI (MAM) v1.2.9 starting (pid 10900)
[info] Checking GitHub Releases for updates (current v1.2.9)
[info] Silent update: v1.2.9 -> v1.3.0 (https://github.com/justfarissss/mixer-application-midi/releases/tag/v1.3.0)
[info] Update v1.3.0 downloaded to …\MixerApplicationMIDI\update\MAM-update.exe
[info] Update installed, restarting …\updtest\mam.exe
[info] Started updated version (pid 21900); exiting old version
[info] Mixer Application MIDI (MAM) v1.3.0 starting (pid 21900)
[info] Checking GitHub Releases for updates (current v1.3.0)
[info] Already up to date (latest release v1.3.0)
[info] Start minimised: true
```

The replaced file's SHA-256 matched the release asset digest returned by the GitHub API at the
time of the test (the asset was re-uploaded after small UI fixes; the current digest is
`a8bbdb4ea6b72d4e8f6c198233bfa1f819c466dc93661900525205feef530ce8`).

`mam.exe --check-update` on v1.3.0:

```
latest release: v1.3.0
name: Mixer Application MIDI (MAM) v1.3.0
url: https://github.com/justfarissss/mixer-application-midi/releases/tag/v1.3.0
asset: Some("mam.exe") (7788544 bytes)
download: Some("https://github.com/justfarissss/mixer-application-midi/releases/download/v1.3.0/mam.exe")
sha256: Some("a8bbdb4ea6b72d4e8f6c198233bfa1f819c466dc93661900525205feef530ce8")
update available: false
```

### 9.4 Public GitHub repository, release and security docs

- Repository renamed to `justfarissss/mixer-application-midi` and made **public**.
- Release `v1.3.0` published with the asset `mam.exe` (7,794,688 bytes) and the release
  notes in `RELEASE_NOTES.md`.
- `LICENSE` (MIT, Copyright (c) 2026 F4R1S) and `SECURITY.md` (vulnerability reporting, data
  handling, network use, auto-update policy).
- `README.md` rewritten in English: what MAM is, reverse-engineering summary, full feature
  list, installation, step-by-step usage, plus/minus table, comparison with other tools, CLI,
  config format, project structure, credits and the release procedure for the auto-updater.
- Credits everywhere (README, About page, release notes, repo description):
  *Created by F4R1S (github.com/justfarissss)*, *AI contribution: OpenCode (AI coding agent)*,
  *reverse engineered from MIDI Mixer 2.7.3 by Jack Williams (midi-mixer.com)*.

### 9.5 Verification for v1.3.0

- `cargo test`: 39 passed, 0 failed.
- `mam.exe --selftest` (release): ALL PASS.
- Screenshots reviewed: Profiles / Control / Live mixer / Settings / About in dark + light theme,
  English + Bahasa Indonesia.
- Release exe: 7,794,688 bytes (7.43 MB).

## 10. Fourth round (v1.3.1): OSD while minimized + knob / endless encoder fix

### 10.1 OSD did not appear when the window was minimized

- **Cause**: `eframe` only calls `App::logic` (not `App::ui`) while the root window is not
  painted – this happens when the window is hidden in the tray (`self.hidden = true`) **and also
  when it is minimized to the taskbar** (the minimize button, `IsIconic`). `logic()` only sent
  `ViewportCommand::RequestPaintWhileHidden` when `self.hidden && self.osd_active()`, so a
  taskbar-minimized window never produced the OSD viewport.
  Reproduced: `ShowWindow(hwnd, SW_MINIMIZE)` → inject MIDI → no OSD window appeared.
- **Fix** (`src/app.rs`):
  - `logic()` now sends `RequestPaintWhileHidden` + `request_repaint_after(16 ms)` whenever the
    OSD is active, regardless of why the main window is not painted;
  - `ui()` treats `self.hidden || ctx.input(|i| i.viewport().minimized.unwrap_or(false))` as
    "suppressed": the main UI and toasts are skipped, but the OSD viewport is still rendered and
    keeps requesting `RequestPaintWhileHidden` while it is active.
- **Verified**: main window minimized (`iconic=True`, window at `-32000,-32000`), MIDI injected →
  `vis=True 'Mixer Application MIDI OSD' 24,24 340x84`, main window stays minimized; OSD closes
  again after 1.9 s.

### 10.2 Knob / endless encoder made the volume jump up and down

- **Cause**: the M-VAVE SMC-PAD has 8 endless encoders. A profile fader mapped to an encoder CC
  receives the encoder's absolute 0–127 position (factory default), which wraps from 127 to 0;
  `volume = (value/127)^curve` therefore swept the volume from 100 % back to 0 % on every wrap
  ("ngecil–gede"), and the OSD bar + percentage jumped with it.
  In addition, the "Infinite rotary" (`delta`) path had these defects:
  - `DeltaConfig` did not use `#[serde(rename_all = "camelCase")]`, so `upDirection` /
    `downDirection` from the original preset files were ignored;
  - the magnitude was computed as `distance-to-marker / 127 * steps` with default `steps = 1`, so
    the "Steps" field (default 127, one original preset uses 74) multiplied a per-message step
    instead of describing the number of steps of the encoder;
  - the marker distance did not handle the two common relative conventions
    (two's complement `up=1, down=127` and offset binary `up=1, down=65`) correctly.
- **Fixes**:
  - `DeltaConfig` now has camelCase serde and a new optional `mode` field:
    `"relative"` (default) or `"absolute"`.
  - `relative_clicks(raw, up, down)`: exact marker values give ±1; otherwise the magnitude is the
    distance to the nearest marker + 1 (works for `up=1/down=127` and `up=1/down=65`); value 0 is
    ignored and 64 is the centre in offset-binary mode.
  - `delta_fraction(prev, raw, last_raw, delta)`: in `"absolute"` mode the signed difference
    between consecutive 0–127 positions is used (`signed_diff_7bit`, wrap-safe);
    `steps` is the total number of steps across the full range (default 127).
  - The UI (Control page → Fader options) lets you choose *Relative* or *Absolute endless* when
    *Infinite rotary* is enabled; *Steps* shows 127 by default.
  - **Automatic detection for plain faders** (`auto_fader_step` in `src/engine.rs`): every fader
    control without `delta` is watched. Two wrap-arounds (≥ 96 ↔ ≤ 31) within 30 s switch that
    control to *Endless* (relative movement, 1/127 per raw step) and a repeated pair of far-apart
    marker values (e.g. 1 and 65, or 1 and 127) switches it to *Relative* with those markers.
    The mode is session-only and logged, e.g.
    `Auto-detected endless encoder (0-127 position) on "CH 1": using relative movement`.
  - OSD bar smoothing no longer resets its clock when a new MIDI event arrives
    (`src/ui/osd.rs`), so the bar keeps moving smoothly even while messages arrive faster than
    the frame rate.
- **Tests**: `engine::tests::signed_diff_and_relative_clicks`,
  `engine::tests::delta_fraction_moves_smoothly`,
  `engine::tests::auto_detects_absolute_endless_encoder`,
  `engine::tests::auto_detects_relative_encoder` (plus the existing
  `config::tests::extra_inputs_roundtrip` etc.).
- **Verified**: a test profile with a plain fader on CC 32 assigned to Chrome received
  `0..127`, `0`, `1..127`, `0`, `127`, `126`, `125`. The log showed
  `Auto-detected endless encoder (0-127 position) on "CH 1": using relative movement` and the
  resulting Chrome volume was `0.953` = `(124/127)^2` (curve 2) – i.e. the wrap and the
  following down-steps moved the volume smoothly instead of jumping to 0 % / 100 %.

### 10.3 Release

- GitHub release **v1.3.1**: https://github.com/justfarissss/mixer-application-midi/releases/tag/v1.3.1
  with asset `mam.exe` (7,807,488 bytes,
  `sha256:1c9b82d41564c8f0201072bc2390164be2d1ab41bf62971ce9e98649ae2460d2`).
- Verified: a v1.3.0 test copy started, recognised v1.3.1, downloaded it, verified the hash,
  replaced itself and restarted as `Mixer Application MIDI (MAM) v1.3.1`, then logged
  `Already up to date (latest release v1.3.1)` and `Start minimised: true`.

## 11. Fifth round (v1.3.2): OSD blinking when triggered rapidly by the MIDI controller

### 11.1 Troubleshooting the screen recording

The video `bandicam 2026-12-31 10-38-33-950.mp4` (1920×1080, 30 fps, 238 frames, 7.96 s) was
analyzed frame by frame (ffmpeg crop of the OSD region `340×84+24+24` → raw RGB → per-frame
yellow/brightness counters):

- The OSD appeared only for 2–4 frames at a time and vanished again while the knob was moving:
  e.g. frame 84–87 shows `MUSIC 25%`, frames 88–119 show no OSD at all, frames 120–123 show
  `MUSIC 25%` again, frame 164 shows `MUSIC 27%`, frame 206 shows `MUSIC 8%`.
- The appearing frames were semi-transparent (desktop icons visible through the OSD card), while
  the final, stable OSD (frames 206–237, after the knob stopped) was fully opaque.

### 11.2 Root cause

`Engine::show_osd()` stored a single timestamp (`shown_at = Instant::now()`) on **every**
volume/mute event, and `ui/osd.rs` derived **both** the fade-in and the fade-out from it:

```rust
let elapsed = osd.shown_at.elapsed().as_secs_f32();
let fade_in = (elapsed / 0.10).clamp(0.0, 1.0);
let fade_out = ((OSD_DURATION_SECS - elapsed) / 0.35).clamp(0.0, 1.0);
let alpha = fade_in.min(fade_out);
```

Turning a controller knob produces a stream of MIDI messages faster than the 100 ms fade-in.
Every message reset `shown_at`, so `elapsed` restarted at 0 and the OSD's opacity was reset
to 0 (fully transparent) followed by a 100 ms fade-in – i.e. a sawtooth alpha = the observed
blinking. The fade-in itself was only introduced in the v1.2 UI redesign, so this bug did not exist
in v1.0/v1.1.

### 11.3 Fix

- `OsdMessage` now has two timestamps:
  - `appeared_at` – when the OSD session first became visible (start of the fade-in),
  - `last_event_at` – when the last volume/mute change happened (start of the fade-out countdown,
    used by `is_active()`).
- `next_osd_timing(prev, now)` keeps `appeared_at` while the previous OSD is still active
  (`now - last_event_at < 1.9 s`); otherwise a new OSD session starts.
- `ui/osd.rs` computes `fade_in` from `appeared_at` and `fade_out` from `last_event_at`.
  Rapid MIDI events now only extend the visible time; the fade-in runs once per OSD session.
- Unit test: `engine::tests::osd_fade_in_not_restarted_by_new_events` (rapid events keep
  `appeared_at`, restart the countdown; events after expiry start a fresh fade-in).

### 11.4 Verification

Injected CC 33 (CH 2 → MUSIC) every 120 ms for 3.6 s into a test profile and captured the OSD
region during the burst and 150 ms after it:

- `osd_during.png` and `osd_after.png` are both fully opaque `MUSIC 13%` with the same bar
  (previously the during-burst capture was dim/transparent or missing).
- `cargo test`: 44 passed, 0 failed.
- `mam.exe --selftest` (release): ALL PASS.
- Release exe: 7,808,000 bytes (7.45 MB).

### 11.5 Release

- GitHub release **v1.3.2**:
  https://github.com/justfarissss/mixer-application-midi/releases/tag/v1.3.2
  – asset `mam.exe` (7,808,000 bytes,
  `sha256:140ed4b55836bb2dc8368335b43d9936545bd62cdb1a08b78bc86bc7a501b6b2`).
- Verified silent update **v1.3.1 → v1.3.2** with a v1.3.1 copy:
  `Silent update: v1.3.1 -> v1.3.2` → `Update v1.3.2 downloaded` →
  `Update installed, restarting` → `Started updated version` →
  `Mixer Application MIDI (MAM) v1.3.2 starting` → `Already up to date (latest release v1.3.2)` →
  `Start minimised: true`. The replaced file's SHA-256 equals the release asset digest above.
