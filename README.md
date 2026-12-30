# MIDI Mixer RS

**Dibuat oleh F4R1S** ([github.com/justfarissss](https://github.com/justfarissss))
· Repo: [github.com/justfarissss/midi-mixer-rs](https://github.com/justfarissss/midi-mixer-rs)
· Reimplementasi native **Rust** dari MIDI Mixer v2.7.3 (Electron + Vue + .NET Core)
· Kontribusi AI: **OpenCode** (AI coding agent)

MIDI Mixer RS adalah aplikasi kecil untuk mengontrol volume aplikasi & perangkat audio Windows
dengan controller MIDI apa pun. Aplikasi ini di-reverse engineer dari MIDI Mixer 2.7.3 lalu
dibangun ulang sepenuhnya dalam Rust (egui + WASAPI + midir), tanpa Electron, tanpa helper .NET,
tanpa auto-update, dan tanpa telemetry.

- **Tanpa auto-update** – tidak ada updater dan tidak ada koneksi ke server rilis MIDI Mixer asli.
  Update hanya terjadi saat kamu mengganti file `.exe`-nya sendiri.
- **Tanpa telemetry / jaringan** – tidak ada Sentry, Google Analytics, Firebase login, share link,
  atau widget changelog. Aplikasi tidak membuka koneksi jaringan sama sekali.
- **Kompatibel dengan data MIDI Mixer** – membaca & menulis
  `%APPDATA%\midi-mixer-app\user-settings.json` dan `profiles\<id>\spec.json` yang sama.

## Plus & minus dibanding MIDI Mixer 2.7.3 (Electron)

| | MIDI Mixer 2.7.3 (Electron) | MIDI Mixer RS (Rust) |
|---|---|---|
| Ukuran terpasang | 319,5 MB (79 file) + data user | **7,14 MB (1 file `.exe`)** |
| Proses | 6 × `MIDI Mixer.exe` + `MIDI Mixer Core.exe` | 1 × `midi-mixer-rs.exe` |
| RAM (working set) | ± 536 MB (Electron ± 454 MB + Core ± 82 MB) | **± 74 MB** di tray, **± 80–87 MB** dengan UI terbuka |
| CPU rata-rata | Core terus-menerus polling & menulis log ("Foreground checking for session…") | **± 2–3,6 %** satu core di tray, **± 19 %** UI Profiles (30 fps), **± 24 %** Live mixer (60 fps) |
| Update | Otomatis dari server asli (`app-update.yml`, Spaces `midi-mixer-storage`) | **Manual saja** — tidak ada updater |
| Privasi | Sentry, Firebase Auth, Google Analytics, Headway, share link | **Tidak ada koneksi jaringan sama sekali** |
| Preset | 14 preset bawaan per merk controller | **Tidak ada preset merk** — semua profil buatanmu sendiri, universal |
| Multi controller | 1 profil per device; device bisa beberapa | **Ya** – beberapa profil aktif sekaligus + beberapa *extra MIDI input* dalam satu profil |
| Plugin Node.js | Ada | **Tidak didukung** |
| UI | Electron/Vue | egui native, layout ringkas ala MIDI Mixer (ungu gelap + aksen kuning) |

Kelebihan singkat: jauh lebih kecil, lebih hemat RAM/CPU, tanpa update/telemetry paksa, universal
untuk semua MIDI controller, auto-start langsung ke tray, path assignment Discord/Roblox/WebView2
mengikuti update aplikasi, OSD & meter 60 fps.
Kekurangan singkat: plugin Node.js tidak ada, akun/MIDI Mixer Plus/share link tidak ada,
tampilan egui tidak 100 % pixel-identik dengan Electron, dan hanya untuk Windows 10/11 x64.

## Fitur

- **Controller preset (per MIDI controller)** – setiap profil adalah preset untuk satu controller:
  pilih MIDI input-nya, atur kontrol & grup, dan profil tersimpan otomatis secara mandiri.
  Profil bernama generik "New profile" otomatis diberi nama sesuai controller (mis. `SMC-PAD`),
  dan profil otomatis aktif saat controller-nya tersambung
  (*Settings → MIDI → Auto-load controller presets when connected*, default aktif).
- **Banyak MIDI controller sekaligus**
  - *Extra MIDI inputs*: satu profil bisa mendengarkan lebih dari satu port MIDI (`+ Extra input`
    di header profil, disimpan sebagai field `extraInputs` di `spec.json`).
  - Beberapa profil bisa aktif bersamaan (masing-masing terikat ke controller-nya sendiri),
    jadi 2+ controller bisa dipakai bersamaan.
- **Fader & tombol universal** – tidak ada daftar preset merk; buat control sendiri:
  Fader, Button, Indicator; command `cc`, `noteon`, `noteoff`, `poly aftertouch`, `program`,
  `channel aftertouch`, `pitch`, `position`, `mtc`, `select`, `clock`, `start`, `continue`,
  `stop`, `activesense`, `reset`; channel 1–16; nomor control 0–127.
- **MIDI learn** – tombol *Learn control* (dan *Learn up/down* untuk infinite rotary) mengisi
  command/channel/nomor otomatis dari controller.
- **Kurva volume logaritmik** – `volume = fraksi ^ curve`, `curve = logarithmicCurve`
  (default 3, rentang 2–10) atau `1` bila dimatikan. Sama persis dengan MIDI Mixer asli
  (CC 32 = 110 → volume `0.64978`).
- **Grup** – volume, indikator volume, peak meter, mute, mute LED, assign, assign LED, run,
  run LED. Assignment ke aplikasi (banyak path sekaligus), device audio (output/input),
  atau *Focus* (aplikasi yang sedang aktif).
- **Path following** – assignment otomatis di-bind ulang ke path `.exe` baru setelah update
  Discord / Discord Canary / Roblox / Edge WebView2 / dll. (bisa dimatikan di Settings).
- **Tombol aksi** – Media Play/Pause/Stop/Next/Previous, Run file, Set default output/input
  device, Send key combination.
- **Live mixer** – kontrol langsung semua session audio & endpoint (volume, mute, peak meter
  60 fps, set default device).
- **OSD** – overlay transparan click-through di sudut layar dengan fade-in/out halus,
  nama monitor asli (EDID, mis. `VG249QM5A`, `DELL U2412M`, `24G2W1G5`), posisi & monitor
  bisa dipilih di Settings.
- **System tray & auto-start** – klik X = sembunyi ke tray; aplikasi mendaftarkan dirinya di
  `HKCU\…\Run` sebagai `MIDI Mixer RS` dengan argumen `--minimised` (menggantikan entri
  MIDI Mixer lama) sehingga setelah Windows boot langsung jalan di system tray.
- **Single instance** – menjalankan `.exe` lagi akan memunculkan jendela yang sudah ada.
- **Auto reconnect** – controller USB/Bluetooth yang terputus lalu tersambung lagi akan
  otomatis di-load kembali.

### Halaman UI

1. **Profiles** – daftar profil milikmu; tab *Assignments* (aplikasi/device/Focus, duplikat
   digabung menjadi satu baris), *Groups* (pemetaan control ke tiap peran grup),
   *Controls* (edit control + MIDI learn + test output).
2. **Buttons** – aksi media/run file/default device/key combination untuk tombol yang tidak
   dipakai grup.
3. **Live mixer** – kontrol semua aplikasi & device audio + MIDI monitor.
4. **Settings** – kurva volume, OSD, MIDI (auto-load, passthru), startup, info update & privasi,
   log.
5. **About** – identitas, kredit, plus/minus, data & diagnostik.

## Hasil reverse engineering

Detail bukti & perintah lengkap ada di
[`docs/REVERSE_ENGINEERING.md`](docs/REVERSE_ENGINEERING.md).

| Bagian asli | Temuan | Di MIDI Mixer RS |
|---|---|---|
| `MIDI Mixer.exe` (Electron 16.0.5, v2.7.3) | Paket `midi-mixer-app`; main process = V8 bytecode `background.compiled.jsc` (bytenode); renderer Vue 2 `js/index.2dc47fe2.js` | Diganti 100% Rust (egui + engine) |
| `app.asar` (35 MB) | ASAR pickle header 16 byte, `data_start = align4(16 + header_size)` = 330676; berisi 14 preset, font, Firebase/electron-updater/Sentry | **Preset tidak dibundel** – semua profil buatan user |
| `MIDI Mixer Core.exe` (69,9 MB) | Bundle single-file .NET Core 3.1.29; manifest bundle di `0x042A96FE` (155 file); `MIDI Mixer Core.dll` (523.776 byte) | Diganti WASAPI langsung (`windows` crate) |
| `MIDI Mixer Core.dll` | 116 type / 791 method. Perintah: `ListenToAudioDevices`, `GetSessionList`, `GetDeviceList`, `GetDefaultDeviceList`, `GetSessionInFocus`, `UpdateGeneric`, `UpdateSession`, `UpdateDevice`, `UpdateFocus`, `SetDefaultAudioDevice`, `CycleDefaultAudioDevice`, `Action_MediaPlay/Stop/Next/Previous/RunStoreApp`, `MidiDevicesChanged`, `Log`, `BulkUpdate`, `UpdateSessionMeter`, `UpdateDeviceMeter` | Dipetakan ke `audio.rs`, `actions.rs`, `engine.rs` |
| `rust-keys.exe` (630 KB) | "Jack's Input Simulator" (Rust + clap + `SendInput`/`MapVirtualKeyW`) | Diganti `actions::send_key_combination` (`SendInput`) |
| `electron-updater` | `app-update.yml`: provider `spaces`, `midi-mixer-storage`, region `fra1` | **Dihapus total** |
| Sentry / Firebase Auth / Google Analytics / Headway | Endpoint di bundle (`midi-mixer-prod`, `versatile-now-310610`, `www.google-analytics.com`, `cdn.headwayapp.co`) | **Dihapus total** |

Perilaku yang direplikasi persis dan diuji dengan meng-inject MIDI ke aplikasi asli:

- CC 32 = 111 → `UpdateGeneric {"volume":0.8740157480314961,"curve":3,"sessionPaths":[…]}` →
  volume session `0.6676637 = (111/127)^3`; CC 32 = 110 → `0.6497808`.
- Tombol mute → `UpdateGeneric {"mute":true,"sessionPaths":[…]}`, release tidak mengirim apa-apa,
  tekan lagi → `{"mute":false,…}`.
- Indikator LED → output MIDI `[176,40,110]` (= fraksi × (max − min)); automatic indicator → `[176,0,127]`
  saat mute, `[176,0,0]` saat tidak.
- Heartbeat (`updateHeartbeat`): nilai indikator dikirim ulang tiap 150 ms + SysEx `F0 00 00 F7`
  tiap 5 detik.
- Media key: `keybd_event(0xB3)` Play/Pause, `0xB2` Stop, `0xB0` Next, `0xB1` Previous.

## Cara build

Prasyarat: Rust stable (target `x86_64-pc-windows-msvc`) + Visual Studio Build Tools (linker MSVC).

```powershell
cd midi-mixer-rs
cargo build --release
# hasil: target\release\midi-mixer-rs.exe
```

Test:

```powershell
cargo test
.\target\release\midi-mixer-rs.exe --selftest
```

## Cara pakai / install

1. Tutup MIDI Mixer asli kalau masih jalan (tray → Quit).
2. Jalankan `dist\MIDI Mixer RS.exe`, atau install dengan:

   ```powershell
   powershell -ExecutionPolicy Bypass -File .\install.ps1
   ```

   Script ini menyalin exe ke `%LOCALAPPDATA%\Programs\midi-mixer-rs\midi-mixer-rs.exe` dan membuat
   shortcut Start Menu (tidak menyentuh aplikasi MIDI Mixer asli).
3. Saat pertama jalan, aplikasi langsung memakai profil & assignment dari
   `%APPDATA%\midi-mixer-app`, dan mendaftarkan dirinya sebagai auto-start (`MIDI Mixer RS`,
   `--minimised`), menggantikan entri `MIDI Mixer` lama. Setelah boot, aplikasi sudah aktif di tray.
4. Karena `startMinimised` aktif, jendela tersembunyi di tray — klik ikon tray atau jalankan exe
   lagi untuk membukanya.
5. Untuk controller baru: **+ New profile** → pilih *Input* (controller-nya) → tab *Controls*
   tambah Fader/Button/Indicator → *Learn control* → tab *Groups* petakan control → tab
   *Assignments* pilih aplikasi/device → **Load profile**. Profil tersimpan otomatis sebagai preset
   controller tersebut.

`uninstall.ps1` menghapus salinan terinstall, shortcut, dan Run key `MIDI Mixer RS`
(konfigurasi di `%APPDATA%\midi-mixer-app` tetap disimpan).

## Update manual

Tidak ada mekanisme update otomatis:

1. Build versi baru (`cargo build --release`) atau ambil `midi-mixer-rs.exe` baru.
2. Tutup aplikasi (tray → Quit), ganti file `midi-mixer-rs.exe`.
3. Jalankan lagi — konfigurasi tidak hilang.

## Kredit

- **Pencipta MIDI Mixer RS**: F4R1S — [github.com/justfarissss](https://github.com/justfarissss)
- **Kontribusi AI / pasangan coding**: OpenCode (AI coding agent)
- **Software asli yang di-reverse engineer**: MIDI Mixer v2.7.3 oleh Jack Williams
  ([midi-mixer.com](https://www.midi-mixer.com), [github.com/midi-mixer](https://github.com/midi-mixer))
- **Lisensi**: MIT (lihat [`LICENSE`](LICENSE))

## Opsi command line

```
midi-mixer-rs.exe [--minimised]
  --minimised        mulai tersembunyi di system tray
  --dump-config      cetak konfigurasi yang terbaca lalu keluar
  --dump-audio       cetak daftar session & device audio lalu keluar
  --dump-midi        cetak daftar port MIDI lalu keluar
  --dump-monitors    cetak daftar monitor (dengan nama EDID asli) lalu keluar
  --selftest         uji kontrol audio (volume/mute/curve/default device) ke WASAPI asli
  --version           cetak versi
  --help              bantuan
```

(Mode CLI mencetak ke stdout — jalankan dari terminal atau redirect output-nya.)

## Data & log

- Konfigurasi: `%APPDATA%\midi-mixer-app\user-settings.json`
- Profil (controller preset): `%APPDATA%\midi-mixer-app\profiles\<id>\spec.json`
- Log: `%APPDATA%\midi-mixer-app\logs\midi-mixer-rs.log` (rotasi ke `.old.log` di atas 2 MB)
- Tidak ada preset bawaan yang di-embed di executable — daftar Profiles hanya berisi profil
  yang kamu buat sendiri.

### Variabel lingkungan untuk development / test

- `MM_RS_CONFIG_DIR` – pakai folder konfigurasi lain (mis. untuk test tanpa menyentuh config asli).
- `MM_RS_NO_AUTOSTART=1` – jangan ubah entri auto-start Windows saat start.
- `MM_RS_INSTANCE_SUFFIX` – suffix nama mutex single-instance (menjalankan instance test berdampingan).
- `MM_RS_DEBUG_FPS=1` – tulis frame rate UI ke log.
- `MM_RS_DEBUG_PAGE=profiles|buttons|live|settings|about`, `MM_RS_DEBUG_PROFILE=<id>`,
  `MM_RS_DEBUG_TAB=assignments|groups|controls` – memilih halaman awal untuk screenshot/test.
- Build debug saja: `MM_RS_TEST_INPUT=<file>` – inject baris MIDI mentah
  (`<profile_id> B0 20 6E`) untuk test end-to-end.

## Struktur project

```
src/
  main.rs          entry point, CLI, single instance, auto-start
  app.rs           eframe::App: navigasi, tray, window, OSD viewport, toast
  config.rs        model konfigurasi kompatibel MIDI Mixer + store (user-settings.json, spec.json)
  engine.rs        engine: MIDI -> control -> grup/tombol -> audio, indicator, heartbeat,
                    path-follow, MIDI learn, auto-load controller, snapshot untuk UI
  audio.rs         WASAPI: session, endpoint, volume/mute/meter, IPolicyConfig (default device)
  midi.rs          midir (multiple input per profil, output, passthru)
  midi_msg.rs      parsing/encoding pesan MIDI & nama command
  actions.rs       media key, key combination, run file, fokus jendela
  autostart.rs     Run key HKCU (MIDI Mixer RS + --minimised, hapus entri lama)
  file_dialog.rs   dialog pilih file native (IFileOpenDialog)
  icon.rs           ikon aplikasi/tray yang digambar programatis
  monitors.rs       daftar monitor + nama asli (QueryDisplayConfig / EDID)
  keys.rs           mapping tombol egui <-> virtual-key Windows
  logging.rs       logger file ringan
  ulid.rs           generator ID format ULID (sama seperti MIDI Mixer asli)
  selftest.rs      implementasi `--selftest`
  ui/               halaman egui: theme, profiles, buttons, live, settings, about, osd
tools/ildump.py    alat bantu disassembly IL .NET untuk menganalisis MIDI Mixer Core.dll
docs/REVERSE_ENGINEERING.md
install.ps1 / uninstall.ps1
dist/MIDI Mixer RS.exe
```

## Batasan / perbedaan yang diketahui

- **Plugin Node.js** MIDI Mixer (`plugin-obs`, `plugin-hue`, `plugin-discord`, dll.) tidak
  didukung; assignment bertipe plugin tetap terbaca tetapi tidak menjalankan apa-apa.
- **Akun / MIDI Mixer Plus / share link** tidak ada (fitur online versi asli).
- **OSD screen** disimpan sebagai nama device Windows (`\\.\DISPLAY1`); nilai lama berupa ID
  display Electron (mis. `1133551107`) akan fallback ke monitor utama sampai kamu memilih monitor
  di Settings.
- **Hanya Windows 10/11 x64**.
- Icon aplikasi/device tidak diambil dari file `.exe`; aplikasi ditampilkan dengan nama dan warna.
