# Builds the programs and packs them for others, as target\skylight.zip.
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$cargo = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
# Without this the programs would contain the folders of whoever built them.
$sep = [string][char]0x1f
$env:CARGO_ENCODED_RUSTFLAGS = "--remap-path-prefix=$cargo=cargo$sep--remap-path-prefix=$root=src$sep--remap-path-prefix=$env:USERPROFILE=home"
Push-Location $root
try { cargo build --release --workspace } finally { Pop-Location; Remove-Item Env:CARGO_ENCODED_RUSTFLAGS }
if ($LASTEXITCODE) { throw 'The build failed.' }
$built = Join-Path $root 'target\release'
$files = @('skylight.exe', 'skylight-hook.exe', 'sky.exe' | ForEach-Object { Join-Path $built $_ })
foreach ($f in $files) {
    $text = [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes($f))
    if ($text.Contains($env:USERPROFILE)) { throw "$f still contains $env:USERPROFILE" }
}
$files += 'Install.cmd', 'install.ps1', 'uninstall.ps1', 'path.ps1', 'old-name.ps1' | ForEach-Object { Join-Path $PSScriptRoot $_ }
$files += (Join-Path $root 'README.md'), (Join-Path $root 'crates\skylight\assets\ui-font-license.txt'), (Join-Path $root 'crates\skylight\assets\khmer-font-license.txt')
$zip = Join-Path $root 'target\skylight.zip'
Compress-Archive $files $zip -Force
"Packed $zip"
