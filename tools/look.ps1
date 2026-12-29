# Saves a picture of the running bar, wherever it is, or of its flyout while one is open: tools/look.ps1 out.png [-Zoom 3]
param([Parameter(Mandatory)][string]$Out, [int]$Zoom = 3, [string]$Exe = "$PSScriptRoot\..\target\release\quartz.exe")
$status = & $Exe status | Out-String | ConvertFrom-Json
if ($status.flyout) {
    # Just its body, as whatever is around it is someone else's.
    $x, $y, $width, $height = $status.flyout.place
    return & $PSScriptRoot\shot.ps1 $Out -X $x -Y $y -Width $width -Height $height
}
$first = $status.islands[0]; $last = $status.islands[-1]
$x = $first[0] - 20
& $PSScriptRoot\shot.ps1 $Out -X $x -Y ($first[1] - 12) -Width ($last[0] + $last[2] + 20 - $x) -Height ($first[3] + 20) -Zoom $Zoom
