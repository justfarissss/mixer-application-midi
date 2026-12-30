//! `--selftest`: verifies the WASAPI control path against the live audio
//! system (enumerate, apply the same fader->volume math as MIDI Mixer, toggle
//! mute, restore). Uses an inactive session and restores its state.

use crate::audio::{AudioSystem, ComGuard, DeviceFlow};
use crate::config::*;
use crate::engine::*;
use crossbeam_channel::unbounded;
use std::collections::BTreeMap;

fn report(ok: bool, msg: &str) -> bool {
    println!("[{}] {}", if ok { "PASS" } else { "FAIL" }, msg);
    ok
}

pub fn run() -> i32 {
    let _com = ComGuard::new();
    let mut all_ok = true;
    let mut audio = match AudioSystem::new() {
        Ok(a) => a,
        Err(e) => {
            println!("[FAIL] AudioSystem::new: {e}");
            return 1;
        }
    };
    audio.refresh_devices();
    audio.refresh_sessions();

    let devices = audio.devices();
    all_ok &= report(!devices.is_empty(), &format!("Found {} audio endpoints", devices.len()));
    let default_render = audio.default_device_id(DeviceFlow::Render).map(|s| s.to_string());
    all_ok &= report(default_render.is_some(), &format!("Default output device: {:?}", default_render));

    let sessions = audio.sessions();
    println!("Found {} audio sessions", sessions.len());
    // Pick an inactive session belonging to another process (least intrusive).
    let candidate = sessions
        .iter()
        .find(|s| {
            s.exe.is_some()
                && !s.is_active
                && !s
                    .exe
                    .as_deref()
                    .map(|p| p.to_lowercase().contains("midi-mixer-rs"))
                    .unwrap_or(false)
        })
        .or_else(|| sessions.iter().find(|s| s.exe.is_some() && !s.is_active));
    let Some(candidate) = candidate.cloned() else {
        println!("[FAIL] No suitable audio session found for testing");
        return 1;
    };
    let exe = candidate.exe.clone().unwrap();
    let orig_volume = candidate.volume;
    let orig_mute = candidate.mute;
    println!("Using session: {} ({}) vol={:.4} mute={}", candidate.name, exe, orig_volume, orig_mute);

    // Build a synthetic config in a temp directory.
    let tmp = std::env::temp_dir().join(format!("mm-rs-selftest-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let _ = std::fs::create_dir_all(&tmp);
    let mut cfg = ConfigStore::load(Some(tmp.clone()));
    cfg.user.settings.logarithmic = true;
    cfg.user.settings.logarithmic_curve = 3.0;
    cfg.user.settings.osd.enabled = false;
    let profile_id = "SELFTESTPROFILE".to_string();
    let mut profile = Profile::new_custom();
    profile.name = "Selftest".into();
    profile.groups.insert(
        "G1".into(),
        GroupConfig {
            name: "Test group".into(),
            faders: vec!["F1".into()],
            mute: vec!["B1".into()],
            ..Default::default()
        },
    );
    profile.controls.insert(
        "F1".into(),
        ControlConfig {
            name: "Fader".into(),
            kind: KIND_FADER.into(),
            command: Some("cc".into()),
            channel: Some(0),
            control: Some(32),
            ..Default::default()
        },
    );
    profile.controls.insert(
        "B1".into(),
        ControlConfig {
            name: "Mute".into(),
            kind: KIND_BUTTON.into(),
            command: Some("cc".into()),
            channel: Some(0),
            control: Some(0),
            ..Default::default()
        },
    );
    cfg.custom_profiles.insert(profile_id.clone(), profile.clone());
    let mut assignments = Vec::new();
    assignments.push(GroupAssignment::session(vec![exe.clone()]));
    cfg.user.device.entry(profile_id.clone()).or_default().groups.insert("G1".into(), assignments);

    let (tx_midi, rx_midi) = unbounded();
    let (tx_cmd, rx_cmd) = unbounded();
    let (tx_event, _rx_event) = unbounded();
    let snapshot = std::sync::Arc::new(parking_lot::RwLock::new(Snapshot {
        config: std::sync::Arc::new(cfg.clone()),
        sessions: vec![],
        devices: vec![],
        default_render: None,
        default_capture: None,
        midi_ports: Default::default(),
        active: BTreeMap::new(),
        midi_log: vec![],
        learn: None,
        osd: None,
        audio_error: None,
        config_rev: 0,
    }));
    let mut engine = Engine::new_for_test(cfg, audio, tx_midi, rx_midi, rx_cmd, tx_event, snapshot);
    engine.test_insert_device(&profile_id, profile);
    let _ = &tx_cmd;

    // 1) Fader CC 32 = 110 -> expected volume = (110/127)^3
    engine.test_midi(&profile_id, &[0xB0, 32, 110]);
    let expected = (110.0f32 / 127.0).powf(3.0);
    let got = engine.test_session_volume(&exe);
    let ok = got.map(|v| (v - expected).abs() < 0.002).unwrap_or(false);
    all_ok &= report(ok, &format!("Fader CC32=110 -> volume {:.5} (expected {:.5})", got.unwrap_or(-1.0), expected));

    // 2) Mute button press toggles mute
    let before_mute = engine.test_session_mute(&exe);
    engine.test_midi(&profile_id, &[0xB0, 0, 127]);
    let after_mute = engine.test_session_mute(&exe);
    all_ok &= report(before_mute != after_mute, &format!("Mute button toggled mute {:?} -> {:?}", before_mute, after_mute));

    // 3) Release does nothing, second press toggles back
    engine.test_midi(&profile_id, &[0xB0, 0, 0]);
    let still = engine.test_session_mute(&exe);
    all_ok &= report(still == after_mute, "Button release does not change mute");
    engine.test_midi(&profile_id, &[0xB0, 0, 127]);
    let back = engine.test_session_mute(&exe);
    all_ok &= report(back == before_mute, &format!("Second press toggles mute back ({:?})", back));

    // 4) Curve disabled: volume == fraction
    engine.test_set_curve(false, 3.0);
    engine.test_midi(&profile_id, &[0xB0, 32, 64]);
    let got2 = engine.test_session_volume(&exe);
    let exp2 = 64.0f32 / 127.0;
    all_ok &= report(
        got2.map(|v| (v - exp2).abs() < 0.002).unwrap_or(false),
        &format!("Linear curve CC32=64 -> volume {:.5} (expected {:.5})", got2.unwrap_or(-1.0), exp2),
    );

    // Restore the original state.
    engine.test_audio_set_volume(&exe, orig_volume);
    engine.test_audio_set_mute(&exe, orig_mute);
    let restored = engine.test_session_volume(&exe);
    all_ok &= report(
        restored.map(|v| (v - orig_volume).abs() < 0.002).unwrap_or(false),
        &format!("Restored original volume {:.4} (now {:.4})", orig_volume, restored.unwrap_or(-1.0)),
    );

    // 5) Default device no-op (verifies IPolicyConfig vtable without changing anything).
    if let Some(d) = &default_render {
        match engine.test_set_default(d) {
            Ok(()) => {
                let still_default = engine.test_default_render();
                all_ok &= report(still_default.as_deref() == Some(d.as_str()), &format!("IPolicyConfig::SetDefaultEndpoint no-op OK (default still {})", d));
            }
            Err(e) => {
                all_ok &= report(false, &format!("IPolicyConfig::SetDefaultEndpoint failed: {e}"));
            }
        }
    }

    println!("{}", if all_ok { "ALL PASS" } else { "SOME CHECKS FAILED" });
    let _ = std::fs::remove_dir_all(&tmp);
    if all_ok { 0 } else { 1 }
}
