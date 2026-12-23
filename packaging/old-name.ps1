# Takes away the install from when the app was called Dynamic Islet. The app
# itself moves the settings over when it opens.
# AI sessions that are open now still call the old hook program. With -Hook it is
# replaced by that one, so they keep working; the next install or uninstall removes it.
param([string]$Hook)
$was = Join-Path $env:LOCALAPPDATA 'DynamicIslet'
if (-not (Test-Path $was)) { return }
$app = Join-Path $was 'island.exe'
$first = Test-Path $app
Get-Process island -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $app } | Stop-Process
Start-Sleep -Milliseconds 500
& (Join-Path $PSScriptRoot 'path.ps1') -Remove $was
Remove-Item (Join-Path ([Environment]::GetFolderPath('Programs')) 'Dynamic Islet.lnk') -ErrorAction SilentlyContinue
$base = 'HKCU:\Software\Microsoft\Windows\CurrentVersion'
Remove-ItemProperty "$base\Run" DynamicIslet -ErrorAction SilentlyContinue
# Keep it off if it was switched off in the list Windows has.
$list = "$base\Explorer\StartupApproved\Run"
$mark = (Get-ItemProperty $list -ErrorAction SilentlyContinue).DynamicIslet
if ($mark) {
    if ($Hook) { Set-ItemProperty $list Skylight ([byte[]]$mark) -Type Binary }
    Remove-ItemProperty $list DynamicIslet
}
foreach ($f in 'island.exe', 'islet.exe') { Remove-Item (Join-Path $was $f) -ErrorAction SilentlyContinue }
$call = Join-Path $was 'island-hook.exe'
if ($Hook -and $first) {
    Copy-Item $Hook $call -Force -ErrorAction SilentlyContinue
} else {
    Remove-Item $call -ErrorAction SilentlyContinue
}
if (-not (Get-ChildItem $was -Force)) { Remove-Item $was }
