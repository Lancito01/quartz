# Runs something on screen when no other test does: tools/alone.ps1 { ... }
# The tests of the real program wait for the same turn, also those of another copy of the project.
param([Parameter(Mandatory)][scriptblock]$Do)
$turn = [Threading.Mutex]::new($false, 'Local\Quartz.Tests.Screen')
try { $got = $turn.WaitOne([TimeSpan]::FromMinutes(10)) } catch [Threading.AbandonedMutexException] { $got = $true }
if (-not $got) { throw 'other tests kept the screen for ten minutes' }
try { & $Do } finally { $turn.ReleaseMutex(); $turn.Dispose() }
