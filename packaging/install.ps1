# Installs for the current user. No administrator rights needed.
# Uses the programs beside this script, or else the ones just built.
# When it opens, the island connects to your AI tool by adding entries to that
# tool's settings file. Its settings can undo that.
# Opens at sign-in, unless that was turned off in the island or with -NoStartup.
param([switch]$NoStartup, [switch]$NoLaunch)
$ErrorActionPreference = 'Stop'
$from = $PSScriptRoot
if (-not (Test-Path (Join-Path $from 'island.exe'))) { $from = Join-Path $PSScriptRoot '..\target\release' }
$to = Join-Path $env:LOCALAPPDATA 'DynamicIslet'
$exe = Join-Path $to 'island.exe'
$files = 'island.exe', 'island-hook.exe', 'islet.exe'
foreach ($f in $files) {
    if (-not (Test-Path (Join-Path $from $f))) { throw "$f is missing. Run: cargo build --release --workspace" }
}
Get-Process island -ErrorAction SilentlyContinue | Stop-Process
Start-Sleep -Milliseconds 500
New-Item -ItemType Directory -Force $to | Out-Null
foreach ($f in $files) { Copy-Item (Join-Path $from $f) $to -Force }
& (Join-Path $PSScriptRoot 'path.ps1') -Add $to
$link = (New-Object -ComObject WScript.Shell).CreateShortcut(
    (Join-Path ([Environment]::GetFolderPath('Programs')) 'Dynamic Islet.lnk'))
$link.TargetPath = $exe
$link.Save()
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$settings = Join-Path $env:APPDATA 'Dynamic Islet\settings.txt'
$off = (Test-Path $settings) -and (Select-String -Path $settings -Pattern '^\s*start_with_windows\s*=\s*no' -Quiet)
if ($NoStartup -or $off) {
    Remove-ItemProperty $run DynamicIslet -ErrorAction SilentlyContinue
} else {
    Set-ItemProperty $run DynamicIslet "`"$exe`""
}
if (-not $NoLaunch) { Start-Process $exe }
"It connects to your AI tool through that tool's settings file. Turn that off under AI tools."
"Installed to $to. Open a new terminal to use the islet command."
if (-not ($NoStartup -or $off)) { "It opens when you sign in. Turn that off in its settings, under General." }
