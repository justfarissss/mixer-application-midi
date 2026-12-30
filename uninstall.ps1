# Removes Mixer Application MIDI (MAM) – installed copy, shortcut and its autostart entry.
# The shared configuration in %APPDATA%\midi-mixer-app is kept.
$ErrorActionPreference = 'Continue'
Get-Process -Name 'mam' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
$destDir = Join-Path $env:LOCALAPPDATA 'Programs\mixer-application-midi'
$lnk = Join-Path ([Environment]::GetFolderPath('Programs')) 'Mixer Application MIDI.lnk'
if (Test-Path $lnk) { Remove-Item $lnk -Force; Write-Host "Removed shortcut: $lnk" }
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
foreach ($name in @('Mixer Application MIDI', 'MIDI Mixer RS')) {
  if (Get-ItemProperty -Path $run -Name $name -ErrorAction SilentlyContinue) {
    Remove-ItemProperty -Path $run -Name $name
    Write-Host "Removed autostart entry: $name"
  }
}
if (Test-Path $destDir) { Remove-Item $destDir -Recurse -Force; Write-Host "Removed: $destDir" }
Write-Host "Config kept in: $env:APPDATA\midi-mixer-app"
