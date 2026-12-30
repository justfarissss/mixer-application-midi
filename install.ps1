# Installs Mixer Application MIDI (MAM) into %LOCALAPPDATA%\Programs\mixer-application-midi
# Usage: powershell -ExecutionPolicy Bypass -File .\install.ps1 [-StartOnBoot] [-NoShortcut]
param(
  [switch]$StartOnBoot,
  [switch]$NoShortcut
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $MyInvocation.MyCommand.Path
$candidates = @(
  (Join-Path $root 'target\release\mam.exe'),
  (Join-Path $root 'dist\MAM.exe'),
  (Join-Path $root 'mam.exe')
)
$src = $candidates | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $src) {
  throw "mam.exe not found. Run 'cargo build --release' first."
}
$destDir = Join-Path $env:LOCALAPPDATA 'Programs\mixer-application-midi'
New-Item -ItemType Directory -Force $destDir | Out-Null
Get-Process -Name 'mam' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
$dest = Join-Path $destDir 'mam.exe'
Copy-Item $src $dest -Force
Write-Host "Installed: $dest"

if (-not $NoShortcut) {
  $lnk = Join-Path ([Environment]::GetFolderPath('Programs')) 'Mixer Application MIDI.lnk'
  $sh = New-Object -ComObject WScript.Shell
  $sc = $sh.CreateShortcut($lnk)
  $sc.TargetPath = $dest
  $sc.WorkingDirectory = $destDir
  $sc.Description = 'Mixer Application MIDI (MAM)'
  $sc.Save()
  Write-Host "Start Menu shortcut: $lnk"
}

if ($StartOnBoot) {
  $run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
  Set-ItemProperty -Path $run -Name 'Mixer Application MIDI' -Value ('"' + $dest + '" --minimised')
  Write-Host "Autostart enabled: HKCU\...\Run -> Mixer Application MIDI"
}

Write-Host ""
Write-Host "Mixer Application MIDI uses the same config folder as MIDI Mixer: $env:APPDATA\midi-mixer-app"
Write-Host "On first start it registers itself for autostart (unless disabled in Settings) and removes the old 'MIDI Mixer' / 'MIDI Mixer RS' autostart entries."
