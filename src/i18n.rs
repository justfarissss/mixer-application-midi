//! Lightweight internationalisation.
//!
//! English strings are the keys (and the default language). Additional
//! languages live in `translate()` below. `settings.language` in
//! `user-settings.json` stores the selected language code ("en", "id").
//! Unknown keys simply fall back to the English text.

use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    En,
    Id,
}

impl Lang {
    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Id => "id",
        }
    }
    /// Name of the language in its own language.
    pub fn native_name(self) -> &'static str {
        match self {
            Lang::En => "English",
            Lang::Id => "Bahasa Indonesia",
        }
    }
    pub fn from_code(s: &str) -> Option<Lang> {
        match s.trim().to_lowercase().as_str() {
            "en" | "en-us" | "en-gb" => Some(Lang::En),
            "id" | "id-id" | "in" => Some(Lang::Id),
            _ => None,
        }
    }
}

pub const ALL_LANGUAGES: [Lang; 2] = [Lang::En, Lang::Id];

static CURRENT: AtomicU8 = AtomicU8::new(0);

pub fn set_lang(lang: Lang) {
    CURRENT.store(match lang {
        Lang::En => 0,
        Lang::Id => 1,
    }, Ordering::SeqCst);
}

pub fn lang() -> Lang {
    match CURRENT.load(Ordering::SeqCst) {
        1 => Lang::Id,
        _ => Lang::En,
    }
}

/// Translate a UI string. `key` is the English text.
pub fn tr(key: &'static str) -> &'static str {
    match lang() {
        Lang::En => key,
        Lang::Id => translate_id(key).unwrap_or(key),
    }
}

/// Translate and fill `{}` placeholders from left to right.
pub fn tr_fmt(key: &'static str, args: &[&str]) -> String {
    let mut s = tr(key).to_string();
    for a in args {
        if let Some(pos) = s.find("{}") {
            s.replace_range(pos..pos + 2, a);
        }
    }
    s
}

/// Indonesian translations (English key -> Indonesian text).
fn translate_id(key: &str) -> Option<&'static str> {
    Some(match key {
        // Generic buttons / words
        "Remove" => "Hapus",
        "Click to remove" => "Klik untuk menghapus",
        "New group" => "Grup baru",
        "Set default" => "Jadikan default",
        "ON" => "AKTIF",
        "Profiles:" => "Profil:",
        "Auto-update:" => "Auto-update:",
        "Update channel:" => "Saluran update:",
        "This release has no Windows .exe asset" => "Rilis ini tidak punya file .exe untuk Windows",
        "v{} · native Rust build" => "v{} · build Rust native",
        "Clear" => "Bersihkan",
        "Delete" => "Hapus",
        "Cancel" => "Batal",
        "Save" => "Simpan",
        "Close" => "Tutup",
        "Open" => "Buka",
        "Show" => "Tampilkan",
        "Learn" => "Learn",
        "Test" => "Tes",
        "Browse…" => "Cari…",
        "Duplicate" => "Duplikat",
        "Duplicate profile" => "Duplikat profil",
        "Delete profile" => "Hapus profil",
        "Delete group" => "Hapus grup",
        "Delete control" => "Hapus kontrol",
        "None" => "Tidak ada",
        "Yes" => "Ya",
        "No" => "Tidak",
        // Navigation
        "Profiles" => "Profil",
        "Control" => "Kontrol",
        "Live mixer" => "Mixer langsung",
        "Settings" => "Pengaturan",
        "About" => "Tentang",
        "ACTIVE CONTROLLERS" => "CONTROLLER AKTIF",
        "None loaded" => "Tidak ada yang aktif",
        "Native Rust build" => "Build Rust native",
        // Tray
        "Open Mixer Application MIDI" => "Buka Mixer Application MIDI",
        "Restart" => "Mulai ulang",
        "Quit" => "Keluar",
        // Profiles page
        "Profile" => "Profil",
        "Select a profile…" => "Pilih profil…",
        "+ New profile" => "+ Profil baru",
        "New profile" => "Profil baru",
        "No profiles yet" => "Belum ada profil",
        "Press “+ New profile” to create your first controller preset."
            => "Tekan “+ Profil baru” untuk membuat preset controller pertamamu.",
        "Select a profile" => "Pilih profil",
        "Pick a profile from the dropdown above, or create a new one."
            => "Pilih profil dari dropdown di atas, atau buat profil baru.",
        "LOADED" => "AKTIF",
        "WAITING FOR MIDI" => "MENUNGGU MIDI",
        "Input" => "Input",
        "Output" => "Output",
        "+ Extra input" => "+ Input tambahan",
        "No other MIDI inputs connected" => "Tidak ada input MIDI lain yang terhubung",
        "Load profile" => "Aktifkan profil",
        "Load (choose input)" => "Aktifkan (pilih input)",
        "Unload" => "Nonaktifkan",
        "Waiting for MIDI input “{}” – the profile connects automatically when the device is available."
            => "Menunggu input MIDI “{}” – profil akan tersambung otomatis saat perangkat tersedia.",
        "Delete this profile?" => "Hapus profil ini?",
        "The profile and its assignments are removed from disk. This cannot be undone."
            => "Profil dan assignment-nya dihapus dari disk. Tindakan ini tidak bisa dibatalkan.",
        "Assignments" => "Assignment",
        "Groups" => "Grup",
        "{} groups · {} controls" => "{} grup · {} kontrol",
        "Click a group to show or hide its assignments"
            => "Klik grup untuk menampilkan atau menyembunyikan assignment-nya",
        "Expand all" => "Buka semua",
        "Collapse all" => "Tutup semua",
        "unassigned" => "belum ada",
        "{} assigned" => "{} assignment",
        "{} active · {} assigned" => "{} aktif · {} assignment",
        "No application or device assigned." => "Belum ada aplikasi atau perangkat yang di-assign.",
        "No audio applications found yet" => "Belum ada aplikasi audio yang terdeteksi",
        "+ Assign application…" => "+ Assign aplikasi…",
        "+ Assign audio device…" => "+ Assign perangkat audio…",
        "Focus (app in foreground)" => "Focus (aplikasi yang sedang aktif)",
        "running" => "berjalan",
        "not running" => "tidak berjalan",
        "connected" => "terhubung",
        "not connected" => "tidak terhubung",
        "NOT RUNNING" => "TIDAK BERJALAN",
        "MUTED" => "MUTE",
        " · {} paths" => " · {} path",
        "· {} paths" => "· {} path",
        "audio device" => "perangkat audio",
        "app in foreground" => "aplikasi yang sedang aktif",
        "This profile is not loaded. Load it to control apps; assignments can still be edited and saved."
            => "Profil ini belum aktif. Aktifkan untuk mengontrol aplikasi; assignment tetap bisa diedit dan disimpan.",
        "This profile has no groups yet. Add groups in the Groups tab."
            => "Profil ini belum punya grup. Tambahkan grup di tab Grup.",
        "Targets: {}" => "Target: {}",
        "+ New group" => "+ Grup baru",
        "No groups yet." => "Belum ada grup.",
        "Create a group to map controls to it." => "Buat grup untuk memetakan kontrol ke sana.",
        "Group name" => "Nama grup",
        "No available controls" => "Tidak ada kontrol yang tersedia",
        "+ Add" => "+ Tambah",
        // Group roles
        "Volume" => "Volume",
        "Volume LEDs" => "LED volume",
        "Peak meters" => "Peak meter",
        "Mute" => "Mute",
        "Mute LEDs" => "LED mute",
        "Assign" => "Assign",
        "Assign LEDs" => "LED assign",
        "Run" => "Run",
        "Run LEDs" => "LED run",
        // Control page
        "Every MIDI control of this profile in one place: the CC / note / channel it uses, its last value, and where it is used (group role or button action)."
            => "Semua kontrol MIDI di profil ini dalam satu tempat: CC / note / channel yang dipakai, nilai terakhir, dan dipakai di mana (peran grup atau aksi tombol).",
        "Select a profile first (Profiles page)." => "Pilih profil terlebih dahulu (halaman Profil).",
        "Profile not found." => "Profil tidak ditemukan.",
        "Loading profile…" => "Memuat profil…",
        "Controls: {} · inputs: {}" => "Kontrol: {} · input: {}",
        "+ Fader" => "+ Fader",
        "+ Button" => "+ Tombol",
        "+ Indicator" => "+ Indikator",
        "Name" => "Nama",
        "Click a row to edit it below" => "Klik baris untuk mengeditnya di bawah",
        "No controls yet. Press “+ Fader”, “+ Button” or “+ Indicator”, then use “Learn” while moving the control on your MIDI device."
            => "Belum ada kontrol. Tekan “+ Fader”, “+ Tombol” atau “+ Indikator”, lalu pakai “Learn” sambil menggerakkan kontrol di perangkat MIDI.",
        "last {}" => "terakhir {}",
        "—" => "—",
        "Unassigned" => "Belum dipakai",
        "Action · {}" => "Aksi · {}",
        "Selected control" => "Kontrol terpilih",
        "used by: {}" => "dipakai di: {}",
        "Type" => "Tipe",
        "Fader" => "Fader",
        "Button" => "Tombol",
        "Indicator" => "Indikator",
        "Command" => "Command",
        "Channel" => "Channel",
        "Note" => "Note",
        "CC #" => "CC #",
        "Program" => "Program",
        "Pressure" => "Pressure",
        "Number" => "Nomor",
        "Learn control" => "Learn kontrol",
        "Listening for MIDI…" => "Menunggu MIDI…",
        "Move the fader / press the button on your MIDI device now."
            => "Gerakkan fader / tekan tombol di perangkat MIDI-mu sekarang.",
        "Fader options" => "Opsi fader",
        "Infinite rotary (relative encoder)" => "Rotary tanpa batas (encoder relatif)",
        "Encoder" => "Encoder",
        "Relative" => "Relatif",
        "Absolute endless" => "Absolut (0–127)",
        "Absolute endless: the encoder sends an absolute 0–127 position; the movement between messages changes the volume."
            => "Absolut (0–127): encoder mengirim posisi absolut 0–127; pergerakan antar pesan yang mengubah volume.",
        "Relative: the encoder sends up/down marker values (use Learn up / Learn down to capture them)."
            => "Relatif: encoder mengirim nilai penanda naik/turun (pakai Learn up / Learn down untuk menangkapnya).",
        "Up" => "Naik",
        "Down" => "Turun",
        "Steps" => "Langkah",
        "Learn up" => "Learn naik",
        "Learn down" => "Learn turun",
        "Up value = up" => "Nilai naik = volume naik",
        "Up value = down" => "Nilai naik = volume turun",
        "Down value = up" => "Nilai turun = volume naik",
        "Down value = down" => "Nilai turun = volume turun",
        "Absolute fader: MIDI value 0–127 maps to 0–100% volume, with the logarithmic curve from Settings."
            => "Fader absolut: nilai MIDI 0–127 dipetakan ke volume 0–100%, dengan kurva logaritmik dari Pengaturan.",
        "Button input options" => "Opsi input tombol",
        "Push value" => "Push value",
        "Velocity sensitive" => "Sensitif velocity",
        "Automatic indicator (button LED usable as an indicator)"
            => "Indikator otomatis (LED tombol bisa dipakai sebagai indikator)",
        "Indicator options" => "Opsi indikator",
        "Min" => "Min",
        "Max" => "Maks",
        "Send test value" => "Kirim nilai tes",
        "The indicator receives values from Min to Max, mapped from the group's volume (or mute state)."
            => "Indikator menerima nilai dari Min ke Maks, dipetakan dari volume grup (atau status mute).",
        "Button action" => "Aksi tombol",
        "What this button does when pressed (in addition to any group role)."
            => "Yang dilakukan tombol ini saat ditekan (selain peran grupnya).",
        "Action" => "Aksi",
        "None (no action)" => "Tidak ada (tanpa aksi)",
        "File" => "File",
        "C:\\Path\\to\\program.exe" => "C:\\Path\\ke\\program.exe",
        "Selected devices (each press switches to the next connected one):"
            => "Perangkat terpilih (setiap tekan berpindah ke perangkat terhubung berikutnya):",
        "Select the device to set as the Windows default:"
            => "Pilih perangkat yang dijadikan default Windows:",
        "Combination" => "Kombinasi tombol",
        "Press the key combination now…" => "Tekan kombinasi tombol sekarang…",
        "Not set" => "Belum diatur",
        "Set key combination…" => "Atur kombinasi tombol…",
        "Cancel capture" => "Batal menangkap",
        "Sends the Windows media key when pressed. No further configuration needed."
            => "Mengirim media key Windows saat ditekan. Tidak perlu konfigurasi lain.",
        "No configuration needed for \"{}\"." => "Tidak perlu konfigurasi untuk \"{}\".",
        "No matching audio devices connected." => "Tidak ada perangkat audio yang cocok.",
        // Button action types
        "Media: Play" => "Media: Play",
        "Media: Pause" => "Media: Pause",
        "Media: Stop" => "Media: Stop",
        "Media: Next" => "Media: Next",
        "Media: Previous" => "Media: Previous",
        "Run file" => "Jalankan file",
        "Set default output device" => "Jadikan output device default",
        "Set default input device" => "Jadikan input device default",
        "Send key combination" => "Kirim kombinasi tombol",
        // MIDI commands (display names)
        "NoteOn" => "NoteOn",
        "NoteOff" => "NoteOff",
        "PolyAftertouch" => "PolyAftertouch",
        "CC" => "CC",
        "ChannelAftertouch" => "ChannelAftertouch",
        "Pitch" => "Pitch",
        "Position" => "Position",
        "MTC" => "MTC",
        "Select" => "Select",
        "Clock" => "Clock",
        "Start" => "Start",
        "Continue" => "Continue",
        "Stop" => "Stop",
        "ActiveSense" => "ActiveSense",
        "Reset" => "Reset",
        // MIDI monitor
        "MIDI monitor" => "Monitor MIDI",
        "last {} messages" => "{} pesan terakhir",
        "No MIDI messages yet. Move a fader or press a pad on your controller."
            => "Belum ada pesan MIDI. Gerakkan fader atau tekan pad di controller-mu.",
        // Live mixer
        "Direct control over every Windows audio session and endpoint. Changes are applied immediately."
            => "Kontrol langsung setiap session audio dan endpoint Windows. Perubahan langsung diterapkan.",
        "{} apps" => "{} aplikasi",
        "{} outputs" => "{} output",
        "{} inputs" => "{} input",
        "Applications" => "Aplikasi",
        "No audio applications detected." => "Tidak ada aplikasi audio yang terdeteksi.",
        "Output devices" => "Perangkat output",
        "Input devices" => "Perangkat input",
        "Unmute" => "Unmute",
        "Audio error: {}" => "Error audio: {}",
        // Settings

        "NO TELEMETRY" => "TANPA TELEMETRI",

        "Logarithmic volume curve" => "Kurva volume logaritmik",
        "More resolution at the low end. Fader position v maps to volume = v ^ steepness."
            => "Lebih banyak resolusi di volume rendah. Posisi fader v menjadi volume = v ^ steepness.",
        "Steepness" => "Kecuraman",
        "Appearance" => "Tampilan",
        "Theme" => "Tema",
        "Dark" => "Gelap",
        "Light" => "Terang",
        "Dark theme (default) or the light look of the original MIDI Mixer."
            => "Tema gelap (default) atau tampilan terang seperti MIDI Mixer asli.",
        "Language" => "Bahasa",
        "English" => "English",
        "Bahasa Indonesia" => "Bahasa Indonesia",
        "OSD" => "OSD",
        "Show on-screen display on volume change" => "Tampilkan OSD saat volume berubah",
        "OSD position" => "Posisi",
        "Top left" => "Kiri atas",
        "Top right" => "Kanan atas",
        "Bottom left" => "Kiri bawah",
        "Bottom right" => "Kanan bawah",
        "Monitor" => "Monitor",
        "Main display" => "Monitor utama",
        "Main display (saved monitor not found)" => "Monitor utama (monitor tersimpan tidak ditemukan)",
        "primary" => "utama",
        "MIDI" => "MIDI",
        "Auto-load controller presets when connected"
            => "Muat otomatis preset controller saat tersambung",
        "Every profile is a preset for the MIDI controller selected as its input. When the controller is connected, its profile is loaded automatically – plug in two controllers and both profiles work at the same time."
            => "Setiap profil adalah preset untuk controller MIDI yang dipilih sebagai input-nya. Saat controller tersambung, profilnya otomatis aktif – sambungkan dua controller dan kedua profil bekerja bersamaan.",
        "Passthru" => "Passthru",
        "No passthrough" => "Tanpa passthrough",
        "Forwards every MIDI message received on an active input to the selected output port."
            => "Meneruskan setiap pesan MIDI dari input aktif ke port output yang dipilih.",
        "Startup" => "Startup",
        "Start automatically with Windows" => "Mulai otomatis saat Windows menyala",
        "Mixer Application MIDI (MAM) registers itself in HKCU\\…\\Run as “Mixer Application MIDI” with --minimised, replacing the old MIDI Mixer entries. After a Windows boot it is already running in the system tray."
            => "Mixer Application MIDI (MAM) mendaftarkan dirinya di HKCU\\…\\Run sebagai “Mixer Application MIDI” dengan --minimised, menggantikan entri MIDI Mixer lama. Setelah Windows menyala, aplikasi sudah berjalan di system tray.",
        "Run entry:" => "Entri Run:",
        "not registered" => "belum terdaftar",
        "Start minimised to the system tray" => "Mulai tersembunyi di system tray",
        "LED heartbeat (150 ms LED refresh + SysEx keep-alive)"
            => "Heartbeat LED (refresh LED 150 ms + SysEx keep-alive)",
        "Follow app paths automatically" => "Ikuti path aplikasi otomatis",
        "Re-binds assignments when an app updates to a new version folder (Discord, Roblox, WebView2, …)."
            => "Mengikat ulang assignment saat aplikasi update ke folder versi baru (Discord, Roblox, WebView2, …).",
        "Updates & privacy" => "Update & privasi",
        "Updates" => "Update",
        "AUTO-UPDATE" => "AUTO-UPDATE",
        "TELEMETRY" => "TELEMETRI",
        "NETWORK" => "JARINGAN",
        "Auto-update from GitHub Releases is always on." => "Auto-update dari GitHub Releases selalu aktif.",
        "Mixer Application MIDI has no crash reporter and no analytics. It never contacts midi-mixer.com, the original update servers, Sentry, Firebase or Google Analytics. Updates are downloaded only from the official GitHub Releases."
            => "Mixer Application MIDI tidak punya crash reporter maupun analytics. Aplikasi ini tidak pernah menghubungi midi-mixer.com, server update asli, Sentry, Firebase, atau Google Analytics. Update hanya diunduh dari GitHub Releases resmi.",
        "{} v{} – Rust reimplementation of MIDI Mixer v{} by Jack Williams (midi-mixer.com)."
            => "{} v{} – reimplementasi Rust dari MIDI Mixer v{} oleh Jack Williams (midi-mixer.com).",
        "Config:" => "Konfigurasi:",
        "Log:" => "Log:",
        "Log" => "Log",
        "No log entries yet." => "Belum ada entri log.",
        // About
        "Lightweight native Rust reimplementation of MIDI Mixer v{}: one small executable, no Electron, no .NET helper, no telemetry."
            => "Reimplementasi Rust native yang ringan dari MIDI Mixer v{}: satu executable kecil, tanpa Electron, tanpa helper .NET, tanpa telemetri.",
        "Created by" => "Dibuat oleh",
        "Built with" => "Dibangun dengan",
        "(AI coding agent) – reverse engineered from MIDI Mixer 2.7.3 by Jack Williams (midi-mixer.com), rebuilt in Rust with egui + WASAPI + midir."
            => "(AI coding agent) – di-reverse engineer dari MIDI Mixer 2.7.3 karya Jack Williams (midi-mixer.com), dibangun ulang dalam Rust dengan egui + WASAPI + midir.",
        "Plus (advantages)" => "Plus (kelebihan)",
        "Minus (limitations)" => "Minus (kekurangan)",
        "Data & configuration" => "Data & konfigurasi",
        "Diagnostics" => "Diagnostik",
        "Refresh MIDI ports" => "Refresh port MIDI",
        "Audio: OK (WASAPI direct, no helper process)"
            => "Audio: OK (WASAPI langsung, tanpa proses helper)",
        "MIDI inputs: {} · MIDI outputs: {} · Active profiles: {} · Config revision: {}"
            => "Input MIDI: {} · Output MIDI: {} · Profil aktif: {} · Revisi config: {}",
        // Engine toasts / bot messages
        "Profile created" => "Profil dibuat",
        // Updater
        "Checking for updates…" => "Memeriksa update…",
        "Update available: v{} (you have v{})" => "Update tersedia: v{} (kamu punya v{})",
        "Update now" => "Update sekarang",
        "Later" => "Nanti",
        "Downloading update… {}%" => "Mengunduh update… {}%",
        "Up to date (v{})" => "Sudah versi terbaru (v{})",
        "Update check failed: {}" => "Gagal memeriksa update: {}",
        "Update downloaded, restarting…" => "Update selesai diunduh, memulai ulang…",
        "Check for updates" => "Periksa update",
        "You are running the latest version (v{})." => "Kamu memakai versi terbaru (v{}).",
        "Auto-update from GitHub Releases: ON (cannot be disabled)"
            => "Auto-update dari GitHub Releases: AKTIF (tidak bisa dimatikan)",
        "Updates are checked at startup and periodically in the background. When a new GitHub release exists, the app downloads it silently at startup, or offers “Update now / Later” while running."
            => "Update diperiksa saat startup dan berkala di background. Jika ada rilis GitHub baru, aplikasi mengunduhnya diam-diam saat startup, atau menawarkan “Update sekarang / Nanti” saat sedang berjalan.",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_is_default_and_identity() {
        set_lang(Lang::En);
        assert_eq!(tr("Profiles"), "Profiles");
        assert_eq!(tr("Some string that has no translation"), "Some string that has no translation");
    }

    #[test]
    fn indonesian_lookup() {
        set_lang(Lang::Id);
        assert_eq!(tr("Profiles"), "Profil");
        assert_eq!(tr("Live mixer"), "Mixer langsung");
        assert_eq!(tr("Some string that has no translation"), "Some string that has no translation");
        set_lang(Lang::En);
    }

    #[test]
    fn format_placeholders() {
        set_lang(Lang::En);
        assert_eq!(tr_fmt("{} groups · {} controls", &["6", "11"]), "6 groups · 11 controls");
        set_lang(Lang::Id);
        assert_eq!(tr_fmt("{} groups · {} controls", &["6", "11"]), "6 grup · 11 kontrol");
        set_lang(Lang::En);
    }

    #[test]
    fn language_codes() {
        assert_eq!(Lang::from_code("ID"), Some(Lang::Id));
        assert_eq!(Lang::from_code("en-US"), Some(Lang::En));
        assert_eq!(Lang::from_code("xx"), None);
    }
}
