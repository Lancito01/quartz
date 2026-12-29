# The owner's own copy, at the top of the main monitor: updates it from target\release and starts it again.
# It runs from target\live, so builds aren't blocked. Tests have settings folders of their own and don't touch it.
$ErrorActionPreference = 'Stop'
Remove-Item Env:QUARTZ_* -ErrorAction Ignore
$live = "$PSScriptRoot\..\target\live\quartz.exe"
New-Item -ItemType Directory -Force (Split-Path $live) | Out-Null
# A program with windows is only waited for when its output is read.
function Test-Running { (Test-Path $live) -and (& $live status 2>$null | Out-String).StartsWith('{') }
if (Test-Running) { & $live quit | Out-Host }
Copy-Item "$PSScriptRoot\..\target\release\quartz.exe" $live -Force
# By Explorer, so that it outlives this shell and has normal rights and priority.
explorer.exe (Resolve-Path $live).Path
foreach ($try in 1..50) {
    Start-Sleep -Milliseconds 200
    if (Test-Running) { return 'started' }
}
throw "it didn't start; see ~\.quartz\quartz.log"
