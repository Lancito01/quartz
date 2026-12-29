# Pictures of every flyout in four looks each, side by side: tools/flyouts.ps1 folder [-Exe ..]
# Saves volume.png, player.png, calendar.png, network.png, system.png and power.png there, made with stand-in devices, songs, covers, a date, adapters and a PC. Takes about a minute and waits for its
# turn on screen by itself. A new flyout gets a line of its own below.
param([Parameter(Mandatory)][string]$Out, [string]$Exe = "$PSScriptRoot\..\target\debug\quartz.exe")
Add-Type -AssemblyName System.Drawing
$Out = (New-Item -ItemType Directory -Force $Out).FullName
function New-Cover($name, $from, $to, $sun) {
    $picture = [Drawing.Bitmap]::new(320, 320); $canvas = [Drawing.Graphics]::FromImage($picture); $canvas.SmoothingMode = 'AntiAlias'
    $whole = [Drawing.Rectangle]::new(0, 0, 320, 320)
    $canvas.FillRectangle([Drawing.Drawing2D.LinearGradientBrush]::new($whole, [Drawing.Color]$from, [Drawing.Color]$to, 60.0), $whole)
    $canvas.FillEllipse([Drawing.SolidBrush]::new([Drawing.Color]$sun), 150, 40, 120, 120)
    $picture.Save("$Out\$name.png"); $picture.Dispose(); "$Out\$name.png"
}
function Join-Pictures($name) {
    $all = 1..4 | ForEach-Object { [Drawing.Image]::FromFile("$Out\$name$_.png") }
    $sheet = [Drawing.Bitmap]::new([int](($all | Measure-Object Width -Sum).Sum + 60), [int]($all | Measure-Object Height -Maximum).Maximum)
    $canvas = [Drawing.Graphics]::FromImage($sheet); $x = 0
    foreach ($one in $all) { $canvas.DrawImage($one, $x, 0, $one.Width, $one.Height); $x += $one.Width + 20; $one.Dispose() }
    $sheet.Save("$Out\$name.png"); $sheet.Dispose()
    1..4 | ForEach-Object { Remove-Item "$Out\$name$_.png" }
}
# Dark and light, the plain skin and glass. The last one has another setting of the flyout as well.
$looks = 'theme.preset=nord', 'theme.preset=catppuccin-latte', 'skin=glass', 'skin=glass,theme.preset=rose-pine-dawn'
$outputs = 1..7 | ForEach-Object { @{ id = "o$_"; name = "Output $_"; about = 'Some Audio Device'; percent = 10 * $_ } }
$outputs[1] += @{ default = $true; form = 'headphones' }; $outputs[2] += @{ muted = $true; form = 'screen' }; $outputs[3] += @{ form = 'plug' }
$devices = ConvertTo-Json -Compress @($outputs + @{ id = 'm'; name = 'Microphone'; about = 'Some Microphone'; input = $true; percent = 80; default = $true })
$playing = ConvertTo-Json -Compress @(
    @{ app = 'spotify.exe'; title = 'A song with a rather long name that has to move'; artist = 'Some Band'; album = 'The Album'; position = 65; end = 214; cover = New-Cover dark MidnightBlue HotPink Gold }
    @{ app = 'chrome.exe'; title = 'A video about something'; artist = 'A channel'; position = 900; end = 4000; paused = $true; previous = $false; cover = New-Cover light White LightYellow Tomato })
$history = 0..60 | ForEach-Object { , @((2e7 * [Math]::Exp(-[Math]::Pow(($_ - 30) / 12, 2)) + 2e4), (1e6 * [Math]::Exp(-[Math]::Pow(($_ - 45) / 5, 2)) + 8e3)) }
$cable = @{ name = 'Cable'; kind = 'wired'; main = $true; ipv4 = @('192.0.2.10'); gateway = @('192.0.2.1'); dns = @('192.0.2.53'); link = @(1000000000, 1000000000); totals = @(5368709120, 1073741824) }
ConvertTo-Json -Compress -Depth 4 @{ adapters = @($cable, @{ name = 'Some VPN'; kind = 'vpn'; ipv4 = @('198.51.100.7') }); history = $history } | Set-Content "$Out\network.json"
$drives = @{ letter = 'C:'; name = 'System'; free = 412GB; total = 1000GB }, @{ letter = 'D:'; name = 'Data'; free = 38GB; total = 1000GB }
ConvertTo-Json -Compress -Depth 4 @{ processor = 23; speed = 3500; cores = 8; threads = 16; memory = @(20GB, 32GB); swap = @(1GB, 8GB)
    history = @(0..60 | ForEach-Object { , @((8 + 15 * [Math]::Exp(-[Math]::Pow(($_ - 40) / 9, 2))), 62) }); disks = $drives
    processes = @(, @('browser', 14, 12.4, 3GB)) + @(, @('editor', 1, 6.1, 1GB)); name = 'EXAMPLE-PC'; system = 'Windows 11 Pro'; uptime = 273600 } | Set-Content "$Out\system.json"
& "$PSScriptRoot\alone.ps1" {
    $art = 'media.albumArt=background', 'media.albumArt=background,media.progressWave=true', 'media.albumArt=small', 'media.albumArt=large'
    foreach ($at in 0..3) {
        & "$PSScriptRoot\flyout.ps1" "$Out\volume$($at + 1).png" -Section volume -Devices $devices -Exe $Exe -Set ("$($looks[$at]),volume.wave=$($at -eq 1)".ToLower() -split ',')
        & "$PSScriptRoot\flyout.ps1" "$Out\player$($at + 1).png" -Section media -Playing $playing -Exe $Exe -Set ("$($looks[$at]),$($art[$at])" -split ',')
        & "$PSScriptRoot\flyout.ps1" "$Out\calendar$($at + 1).png" -Section clock -Today 2026-12-31 -Exe $Exe -Set ($looks[$at] -split ',')
        & "$PSScriptRoot\flyout.ps1" "$Out\network$($at + 1).png" -Section network -Network "$Out\network.json" -Exe $Exe -Set ($looks[$at] -split ',')
        & "$PSScriptRoot\flyout.ps1" "$Out\system$($at + 1).png" -Section cpu -System "$Out\system.json" -Exe $Exe -Set ($looks[$at] -split ',')
        & "$PSScriptRoot\flyout.ps1" "$Out\power$($at + 1).png" -Section power -Exe $Exe -Set ($looks[$at] -split ',')
    }
}
Join-Pictures volume; Join-Pictures player; Join-Pictures calendar; Join-Pictures network; Join-Pictures system; Join-Pictures power
Remove-Item "$Out\dark.png", "$Out\light.png", "$Out\network.json", "$Out\system.json"
