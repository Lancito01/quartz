# Saves a part of the screen, for a look at the bar: tools/shot.ps1 out.png [-Zoom 2] [-X .. -Y .. -Width .. -Height ..]
param([Parameter(Mandatory)][string]$Out, [int]$X, [int]$Y, [int]$Width, [int]$Height, [int]$Zoom = 1)
Add-Type -AssemblyName System.Drawing
if (-not ('Dpi' -as [type])) { Add-Type 'using System;using System.Runtime.InteropServices;public class Dpi{[DllImport("user32.dll")]public static extern bool SetThreadDpiAwarenessContext(IntPtr v);}' }
[void][Dpi]::SetThreadDpiAwarenessContext([IntPtr](-4))
$shot = [Drawing.Bitmap]::new($Width, $Height)
[Drawing.Graphics]::FromImage($shot).CopyFromScreen($X, $Y, 0, 0, $shot.Size)
if ($Zoom -gt 1) {
    $big = [Drawing.Bitmap]::new($Width * $Zoom, $Height * $Zoom)
    $canvas = [Drawing.Graphics]::FromImage($big)
    $canvas.InterpolationMode = 'NearestNeighbor'; $canvas.PixelOffsetMode = 'Half'
    $canvas.DrawImage($shot, 0, 0, $big.Width, $big.Height)
    $shot = $big
}
$shot.Save($Out)
