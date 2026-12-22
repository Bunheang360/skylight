# Installs for the current user. No administrator rights needed.
# Build first: cargo build --release --workspace
param([switch]$StartWithWindows, [switch]$NoLaunch)
$ErrorActionPreference = 'Stop'
$from = Join-Path $PSScriptRoot '..\target\release'
$to = Join-Path $env:LOCALAPPDATA 'DynamicIslet'
$exe = Join-Path $to 'island.exe'
foreach ($f in 'island.exe', 'island-hook.exe') {
    if (-not (Test-Path (Join-Path $from $f))) { throw "$f is missing. Run: cargo build --release --workspace" }
}
Get-Process island -ErrorAction SilentlyContinue | Stop-Process
Start-Sleep -Milliseconds 500
New-Item -ItemType Directory -Force $to | Out-Null
Copy-Item (Join-Path $from 'island.exe'), (Join-Path $from 'island-hook.exe') $to -Force
$link = (New-Object -ComObject WScript.Shell).CreateShortcut(
    (Join-Path ([Environment]::GetFolderPath('Programs')) 'Dynamic Islet.lnk'))
$link.TargetPath = $exe
$link.Save()
if ($StartWithWindows) {
    Set-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' DynamicIslet "`"$exe`""
}
if (-not $NoLaunch) { Start-Process $exe }
"Installed to $to"
