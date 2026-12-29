# Puts "Quartz (local build)" in the Start menu, for the copy that tools/live.ps1 keeps up to date. The installer's is called "Quartz".
$exe = (Resolve-Path "$PSScriptRoot\..\target\live\quartz.exe").Path
$to = Join-Path ([Environment]::GetFolderPath('Programs')) 'Quartz (local build).lnk'
$link = (New-Object -ComObject WScript.Shell).CreateShortcut($to)
$link.TargetPath = $exe
$link.WorkingDirectory = Split-Path $exe
$link.IconLocation = "$exe,0"
$link.Description = 'The bar, built on this PC'
$link.Save()
"$to -> $exe"
