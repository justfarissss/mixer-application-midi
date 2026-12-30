# Removes MIDI Mixer RS (installed copy, shortcut and its autostart entry).
# The shared configuration in %APPDATA%\midi-mixer-app is kept.
$ErrorActionPreference = 'Continue'
Get-Process -Name 'midi-mixer-rs' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
$destDir = Join-Path $env:LOCALAPPDATA 'Programs\midi-mixer-rs'
$lnk = Join-Path ([Environment]::GetFolderPath('Programs')) 'MIDI Mixer RS.lnk'
if (Test-Path $lnk) { Remove-Item $lnk -Force; Write-Host "Removed shortcut: $lnk" }
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
if (Get-ItemProperty -Path $run -Name 'MIDI Mixer RS' -ErrorAction SilentlyContinue) {
  Remove-ItemProperty -Path $run -Name 'MIDI Mixer RS'
  Write-Host "Removed autostart entry: MIDI Mixer RS"
}
if (Test-Path $destDir) { Remove-Item $destDir -Recurse -Force; Write-Host "Removed: $destDir" }
Write-Host "Config kept in: $env:APPDATA\midi-mixer-app"
