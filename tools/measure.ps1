<#
What a program costs, with everything it started: processor (100% is one core), private memory and graphics card.
  tools/measure.ps1 window                 tools/measure.ps1 zebar, window, dwm -Seconds 20
Several names are measured over the same seconds, so that they can be compared.
#>
param([Parameter(Mandatory)][string[]]$Names, [int]$Seconds = 15)

$all = Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId, Name, CreationDate
function Get-Family([string]$name) {
    $family = @($all | Where-Object Name -eq "$name.exe")
    for ($i = 0; $i -lt $family.Count; $i++) {
        $parent = $family[$i]
        # An id can be used again, so a child has to be younger.
        $family += @($all | Where-Object { $_.ParentProcessId -eq $parent.ProcessId -and $_.CreationDate -ge $parent.CreationDate -and $_.ProcessId -notin $family.ProcessId })
    }
    $family.ProcessId
}
$families = [ordered]@{}
foreach ($name in $Names) {
    $ids = @(Get-Family $name)
    if ($ids) { $families[$name] = $ids } else { Write-Warning "$name isn't running" }
}
# Some system processes only show their times through the counters, which are per second.
function Get-Raw { Get-CimInstance Win32_PerfRawData_PerfProc_Process | Select-Object IDProcess, PercentProcessorTime, PrivateBytes, Timestamp_Sys100NS }
function Get-Gpu { Get-CimInstance Win32_PerfRawData_GPUPerformanceCounters_GPUEngine | Select-Object Name, RunningTime, Timestamp_Sys100NS }

$before = Get-Raw; $gpuBefore = Get-Gpu
Start-Sleep $Seconds
$after = Get-Raw; $gpuAfter = Get-Gpu
$memory = Get-CimInstance Win32_PerfFormattedData_GPUPerformanceCounters_GPUProcessMemory

$old = @{}; $before | ForEach-Object { $old[[int]$_.IDProcess] = $_ }
$gpuOld = @{}; $gpuBefore | ForEach-Object { $gpuOld[$_.Name] = $_ }
foreach ($name in $families.Keys) {
    $cpu = 0.0; $private = 0.0; $gpu = 0.0; $video = 0.0
    foreach ($id in $families[$name]) {
        $now = $after | Where-Object IDProcess -eq $id
        $then = $old[[int]$id]
        if ($now -and $then) {
            $cpu += 100.0 * ($now.PercentProcessorTime - $then.PercentProcessorTime) / ($now.Timestamp_Sys100NS - $then.Timestamp_Sys100NS)
            $private += $now.PrivateBytes / 1MB
        }
        foreach ($engine in $gpuAfter | Where-Object { $_.Name -like "pid_${id}_*engtype_3D*" }) {
            $was = $gpuOld[$engine.Name]
            if ($was) { $gpu += 100.0 * ($engine.RunningTime - $was.RunningTime) / ($engine.Timestamp_Sys100NS - $was.Timestamp_Sys100NS) }
        }
        $video += ($memory | Where-Object { $_.Name -like "pid_${id}_*" } | Measure-Object LocalUsage -Sum).Sum / 1MB
    }
    [pscustomobject]@{
        Program = $name; Processes = $families[$name].Count; 'CPU %' = [Math]::Round($cpu, 2)
        'Private MB' = [Math]::Round($private, 1); 'GPU 3D %' = [Math]::Round($gpu, 2); 'GPU MB' = [Math]::Round($video, 1)
    }
}
