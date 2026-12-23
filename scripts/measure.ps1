# Runs the release build and reports its memory and CPU use.
param([string]$Mode = '', [int]$Seconds = 15)
$exe = Join-Path $PSScriptRoot '..\target\release\skylight.exe'
$run = @{ FilePath = $exe; PassThru = $true }
if ($Mode) { $run.ArgumentList = $Mode }
$p = Start-Process @run
try {
    Start-Sleep 4
    $p.Refresh()
    if ($p.HasExited) { throw "skylight exited early, code $($p.ExitCode) (already running?)" }
    $cpu = $p.TotalProcessorTime.TotalMilliseconds
    Start-Sleep $Seconds
    $p.Refresh()
    $used = $p.TotalProcessorTime.TotalMilliseconds - $cpu
    $private = (Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -Filter "IDProcess=$($p.Id)").WorkingSetPrivate
    [pscustomobject]@{
        Mode             = if ($Mode) { $Mode } else { 'idle' }
        PrivateWorkingMB = [math]::Round($private / 1MB, 1)
        CommitMB         = [math]::Round($p.PrivateMemorySize64 / 1MB, 1)
        WorkingSetMB     = [math]::Round($p.WorkingSet64 / 1MB, 1)
        CpuPercent       = [math]::Round($used / ($Seconds * 10) / [Environment]::ProcessorCount, 3)
        Threads          = $p.Threads.Count
        ExeKB            = [math]::Round((Get-Item $exe).Length / 1KB)
    }
} finally {
    if (-not $p.HasExited) { $p.Kill() }
}
