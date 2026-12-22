# Removes the app for the current user. Settings are kept unless -Settings.
param([switch]$Settings)
$to = Join-Path $env:LOCALAPPDATA 'DynamicIslet'
$exe = Join-Path $to 'island.exe'
Get-Process island -ErrorAction SilentlyContinue | Stop-Process
Start-Sleep -Milliseconds 500
# Takes our entries out of the AI tool's settings, and ends the voice chat sign-in.
if (Test-Path $exe) { Start-Process $exe '--disconnect' -Wait }
Remove-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' DynamicIslet -ErrorAction SilentlyContinue
Remove-Item (Join-Path ([Environment]::GetFolderPath('Programs')) 'Dynamic Islet.lnk') -ErrorAction SilentlyContinue
& (Join-Path $PSScriptRoot 'path.ps1') -Remove $to
foreach ($f in 'island.exe', 'island-hook.exe', 'islet.exe') { Remove-Item (Join-Path $to $f) -ErrorAction SilentlyContinue }
if ((Test-Path $to) -and -not (Get-ChildItem $to)) { Remove-Item $to }
if ($Settings) {
    foreach ($f in 'settings.txt', 'usage.json') {
        Remove-Item (Join-Path $env:APPDATA "Dynamic Islet\$f") -ErrorAction SilentlyContinue
    }
}
'Removed.'
