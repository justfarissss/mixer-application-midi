fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/icon.ico");

    #[cfg(target_os = "windows")]
    {
        let major = std::env::var("CARGO_PKG_VERSION_MAJOR").unwrap_or_else(|_| "0".into());
        let minor = std::env::var("CARGO_PKG_VERSION_MINOR").unwrap_or_else(|_| "0".into());
        let patch = std::env::var("CARGO_PKG_VERSION_PATCH").unwrap_or_else(|_| "0".into());
        let version = format!("{major}.{minor}.{patch}.0");

        let mut res = winresource::WindowsResource::new();
        if std::path::Path::new("assets/icon.ico").exists() {
            res.set_icon("assets/icon.ico");
        }
        res.set_language(0x0409);
        res.set("ProductName", "Mixer Application MIDI");
        res.set("FileDescription", "Mixer Application MIDI (MAM)");
        res.set("InternalName", "mam");
        res.set("OriginalFilename", "mam.exe");
        res.set("CompanyName", "F4R1S");
        res.set("LegalCopyright", "Copyright (c) 2026 F4R1S");
        res.set("FileVersion", &version);
        res.set("ProductVersion", &version);
        res.compile().expect("failed to compile Windows resources (icon/version info)");
    }
}
