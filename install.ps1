# Installs MIDI Mixer RS into %LOCALAPPDATA%\Programs\midi-mixer-rs
# Usage: powershell -ExecutionPolicy Bypass -File .\install.ps1 [-StartOnBoot] [-NoShortcut]
param(
  [switch]$StartOnBoot,
  [switch]$NoShortcut
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $MyInvocation.MyCommand.Path
$candidates = @(
  (Join-Path $root 'target\release\midi-mixer-rs.exe'),
  (Join-Path $root 'dist\MIDI Mixer RS.exe'),
  (Join-Path $root 'midi-mixer-rs.exe')
)
$src = $candidates | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $src) {
  throw "midi-mixer-rs.exe not found. Run 'cargo build --release' first."
}
$destDir = Join-Path $env:LOCALAPPDATA 'Programs\midi-mixer-rs'
New-Item -ItemType Directory -Force $destDir | Out-Null
Get-Process -Name 'midi-mixer-rs' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
$dest = Join-Path $destDir 'midi-mixer-rs.exe'
Copy-Item $src $dest -Force
Write-Host "Installed: $dest"

if (-not $NoShortcut) {
  $lnk = Join-Path ([Environment]::GetFolderPath('Programs')) 'MIDI Mixer RS.lnk'
  $sh = New-Object -ComObject WScript.Shell
  $sc = $sh.CreateShortcut($lnk)
  $sc.TargetPath = $dest
  $sc.WorkingDirectory = $destDir
  $sc.Description = 'MIDI Mixer RS'
  $sc.Save()
  Write-Host "Start Menu shortcut: $lnk"
}

if ($StartOnBoot) {
  $run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
  Set-ItemProperty -Path $run -Name 'MIDI Mixer RS' -Value ('"' + $dest + '"')
  Write-Host "Autostart enabled: HKCU\...\Run -> MIDI Mixer RS"
}

Write-Host ""
Write-Host "MIDI Mixer RS uses the same config as MIDI Mixer: $env:APPDATA\midi-mixer-app"
Write-Host "If the original MIDI Mixer still starts with Windows, open MIDI Mixer RS -> Settings -> Original MIDI Mixer -> 'Remove old MIDI Mixer autostart'."
