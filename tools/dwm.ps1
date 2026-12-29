<#
What Quartz adds to dwm.exe, which draws every program's windows and so is never still: many short pairs of with and without,
and the middle of their differences. Uses the settings of QUARTZ_HOME if that's set. Takes about 5 seconds a pair.
#>
param([int]$Pairs = 9, [string]$Exe = "$PSScriptRoot\..\target\release\quartz.exe")
$id = (Get-Process dwm | Where-Object SessionId -eq (Get-Process -Id $PID).SessionId).Id
function Get-Load {
    $read = { Get-CimInstance Win32_PerfRawData_PerfProc_Process -Filter "IDProcess=$id" -Property PercentProcessorTime, Timestamp_Sys100NS }
    $a = & $read; Start-Sleep -Milliseconds 1700; $b = & $read
    100.0 * ($b.PercentProcessorTime - $a.PercentProcessorTime) / ($b.Timestamp_Sys100NS - $a.Timestamp_Sys100NS)
}
$with = @(); $differences = @()
for ($i = 0; $i -lt $Pairs; $i++) {
    $without = Get-Load
    Start-Process $Exe; Start-Sleep -Milliseconds 1200
    $on = Get-Load
    & $Exe quit | Out-Null
    $with += $on; $differences += $on - $without
}
$sorted = $differences | Sort-Object
'dwm.exe with Quartz: {0:N1}% of a core. Difference: {1:N1} in the middle, half of them from {2:N1} to {3:N1}' -f `
    ($with | Sort-Object)[[int][Math]::Floor($Pairs / 2)], $sorted[[int][Math]::Floor($Pairs / 2)], $sorted[[int][Math]::Floor($Pairs / 4)], $sorted[[int][Math]::Floor($Pairs * 3 / 4)]
