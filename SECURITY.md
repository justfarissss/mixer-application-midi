# Security Policy

## Supported versions

| Version | Supported |
|---------|-----------|
| Latest release (1.3.x) | Yes |
| Older versions | Obsolete – update first. The app updates itself from GitHub Releases at startup. |

## Reporting a vulnerability

Please report security issues privately:

- Open a **private** security advisory at
  https://github.com/justfarissss/mixer-application-midi/security/advisories/new
  (or e-mail the maintainer through the contact address on
  https://github.com/justfarissss).

Include the version (`mam.exe --version`), Windows version, reproduction steps and
any relevant log lines (`%APPDATA%\midi-mixer-app\logs\mam.log`).

Do not open a public issue for security problems before a fix is released.

## What MAM does with your system and your data

- **No telemetry, no analytics, no crash reporting, no accounts.**
- The only network access is the GitHub Releases update check:
  `https://api.github.com/repos/justfarissss/mixer-application-midi/releases/latest`
  and the release asset download from `https://github.com/.../releases/download/...`.
  HTTPS is handled by Windows WinHTTP.
- Downloaded updates are verified against the SHA-256 `digest` published by the
  GitHub API for the release asset when it is present.
- Auto-update is always enabled and cannot be disabled from the UI by design.
  `MM_RS_NO_UPDATE=1` exists only for development/testing.
- Configuration is stored locally in `%APPDATA%\midi-mixer-app` and is shared with
  MIDI Mixer 2.7.3 (same JSON format). Nothing is uploaded.
- The app registers an auto-start entry at
  `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` (value `Mixer Application MIDI`)
  and replaces the old `MIDI Mixer` / `MIDI Mixer RS` entries.
- MAM runs with the same privileges as the user; it does not request administrator
  rights and does not install drivers or services.
