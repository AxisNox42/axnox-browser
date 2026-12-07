param([string]$Src = (Join-Path $PSScriptRoot '..\..\Axnox_Craft\docs\design\social\icons\browser.png'))
# Makes app\icons\128x128.png (Craft catalog) and app\icons\icon.ico (exe + installer) from the
# 256x256 series icon that Axnox_Craft\tools\release-icons.ps1 -NoUpload renders from ui\icons.js.
Add-Type -AssemblyName System.Drawing
$out = Join-Path $PSScriptRoot '..\app\icons'
New-Item -ItemType Directory -Force $out | Out-Null
$img = [Drawing.Image]::FromFile((Resolve-Path $Src))
function Get-Png([int]$n) {
  $b = New-Object Drawing.Bitmap $n, $n
  $g = [Drawing.Graphics]::FromImage($b)
  $g.InterpolationMode = 'HighQualityBicubic'; $g.SmoothingMode = 'HighQuality'; $g.PixelOffsetMode = 'HighQuality'
  $g.DrawImage($img, 0, 0, $n, $n); $g.Dispose()
  $ms = New-Object IO.MemoryStream; $b.Save($ms, [Drawing.Imaging.ImageFormat]::Png); $b.Dispose()
  , $ms.ToArray()
}
[IO.File]::WriteAllBytes((Join-Path $out '128x128.png'), (Get-Png 128))
# ICO with PNG-compressed entries (Windows Vista and later)
$sizes = 16, 24, 32, 48, 64, 128, 256
$pngs = $sizes | ForEach-Object { , (Get-Png $_) }
$ms = New-Object IO.MemoryStream; $w = New-Object IO.BinaryWriter $ms
$w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$sizes.Count)
$offset = 6 + 16 * $sizes.Count
for ($i = 0; $i -lt $sizes.Count; $i++) {
  $n = $sizes[$i]; $d = $pngs[$i]
  $w.Write([byte]($n % 256)); $w.Write([byte]($n % 256)); $w.Write([byte]0); $w.Write([byte]0)
  $w.Write([uint16]1); $w.Write([uint16]32); $w.Write([uint32]$d.Length); $w.Write([uint32]$offset)
  $offset += $d.Length
}
foreach ($d in $pngs) { $w.Write($d) }
$w.Flush(); [IO.File]::WriteAllBytes((Join-Path $out 'icon.ico'), $ms.ToArray())
$img.Dispose()
"icons: $(Resolve-Path $out)"
