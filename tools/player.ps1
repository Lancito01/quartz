<#
It can be heard, and gets annoying: ask whoever is at the PC first.
A stand-in for a music player, for tests and measurements: a title, a cover and quiet generated music, for some seconds.
Needs Windows PowerShell:  powershell -NoProfile -File tools/player.ps1 -Seconds 40 [-Volume 0.03] [-Title ..]
#>
param([int]$Seconds = 40, [double]$Volume = 0.03, [string]$Title = 'A stand-in song with a long title')
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing, System.Runtime.WindowsRuntime
$folder = Join-Path ([IO.Path]::GetTempPath()) "quartz-player-$PID"
[void](New-Item -ItemType Directory $folder)
try {
    $cover = New-Object Drawing.Bitmap 300, 300
    $canvas = [Drawing.Graphics]::FromImage($cover)
    $canvas.Clear([Drawing.Color]::DarkOrange)
    $canvas.FillRectangle([Drawing.Brushes]::MidnightBlue, 0, 0, 150, 150)
    $canvas.FillRectangle([Drawing.Brushes]::Beige, 150, 150, 150, 150)
    $cover.Save("$folder\cover.png")

    # Four seconds, 16 bit mono: a beat, a bass and some notes.
    $rate = 24000; $count = $rate * 4
    $file = New-Object IO.BinaryWriter ([IO.File]::Create("$folder\music.wav"))
    $file.Write([Text.Encoding]::ASCII.GetBytes('RIFF')); $file.Write([int](36 + $count * 2)); $file.Write([Text.Encoding]::ASCII.GetBytes('WAVEfmt '))
    $file.Write([int]16); $file.Write([int16]1); $file.Write([int16]1); $file.Write([int]$rate); $file.Write([int]($rate * 2)); $file.Write([int16]2); $file.Write([int16]16)
    $file.Write([Text.Encoding]::ASCII.GetBytes('data')); $file.Write([int]($count * 2))
    for ($i = 0; $i -lt $count; $i++) {
        $t = $i / $rate; $beat = $t % 0.5; $note = 440 * [Math]::Pow(2, [Math]::Floor($t * 4) % 7 / 6)
        $v = 0.5 * [Math]::Exp(-12 * $beat) * [Math]::Sin(377 * $beat) + 0.2 * [Math]::Sin(6.2832 * $note * $t) * [Math]::Exp(-6 * ($t % 0.25)) + 0.1 * [Math]::Sin(6.2832 * 3000 * $t) * [Math]::Exp(-20 * ($t % 0.25))
        $file.Write([int16](30000 * $v))
    }
    $file.Close()

    [void][Windows.Media.Playback.MediaPlayer, Windows.Media, ContentType = WindowsRuntime]
    [void][Windows.Media.Core.MediaSource, Windows.Media, ContentType = WindowsRuntime]
    [void][Windows.Storage.Streams.RandomAccessStreamReference, Windows.Storage.Streams, ContentType = WindowsRuntime]
    [void][Windows.Storage.StorageFile, Windows.Storage, ContentType = WindowsRuntime]
    $wait = [WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { $_.Name -eq 'AsTask' -and $_.IsGenericMethod -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' } | Select-Object -First 1
    $picture = $wait.MakeGenericMethod([Windows.Storage.StorageFile]).Invoke($null, @([Windows.Storage.StorageFile]::GetFileFromPathAsync("$folder\cover.png"))).Result
    $item = New-Object Windows.Media.Playback.MediaPlaybackItem ([Windows.Media.Core.MediaSource]::CreateFromUri([Uri]"$folder\music.wav"))
    $shown = $item.GetDisplayProperties()
    $shown.Type = 'Music'; $shown.MusicProperties.Title = $Title; $shown.MusicProperties.Artist = 'Quartz'
    $shown.Thumbnail = [Windows.Storage.Streams.RandomAccessStreamReference]::CreateFromFile($picture)
    $item.ApplyDisplayProperties($shown)
    $player = New-Object Windows.Media.Playback.MediaPlayer
    $player.IsLoopingEnabled = $true; $player.Volume = $Volume; $player.Source = $item
    $player.Play()
    Start-Sleep $Seconds
    $player.Dispose()
}
finally { Remove-Item -Recurse $folder -ErrorAction SilentlyContinue }
