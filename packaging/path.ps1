# Adds a folder to the user's PATH or takes it out. Other entries, and
# variables inside them, stay exactly as they are.
param([string]$Add, [string]$Remove, [string]$Key = 'Environment')
$ErrorActionPreference = 'Stop'
$folder = "$Add$Remove"
$reg = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($Key, $true)
$old = [string]$reg.GetValue('Path', '', 'DoNotExpandEnvironmentNames')
$kind = if ($reg.GetValueNames() -contains 'Path') { $reg.GetValueKind('Path') } else { 'ExpandString' }
$there = @($old -split ';' | Where-Object { $_.TrimEnd('\') -eq $folder }).Count -gt 0
if ($Add -and -not $there) {
    $new = if ($old) { $old.TrimEnd(';') + ';' + $folder } else { $folder }
} elseif ($Remove -and $there) {
    $new = @($old -split ';' | Where-Object { $_.TrimEnd('\') -ne $folder }) -join ';'
} else {
    $reg.Close()
    return
}
$reg.SetValue('Path', $new, $kind)
$reg.Close()
# Clearing a variable that does not exist tells open programs about the change.
[Environment]::SetEnvironmentVariable('DynamicIsletNone', $null, 'User')
