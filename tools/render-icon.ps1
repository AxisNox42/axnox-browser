# Renders the built-in app icons from app\icons\src\<name>.svg (32 px and up) and <name>-small.svg
# (16 and 24 px) with headless Edge, and writes for each:
#   app\icons\icon-<name>.ico   (exe icon resources, installer)
#   app\icons\icon-<name>.png   (128 px: window icon, internal pages, Craft catalog)
# 'paper' is the default and is also copied to icon.ico / 128x128.png.
# -Preview <png> writes a sheet of every icon at 256/48/32/24/16 px on dark and light.
param([string]$Preview = '')
$names = 'paper', 'dark', 'light'   # order = icon resource order in the exe (see app\build.rs)
$root = Split-Path $PSScriptRoot -Parent
$src = Join-Path $root 'app\icons\src'
$out = Join-Path $root 'app\icons'
$work = Join-Path $env:TEMP 'lepton-icons'
New-Item -ItemType Directory -Force $work | Out-Null
$edge = 'C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe'
Add-Type -AssemblyName System.Drawing

function Render([string]$svg, [int]$n) {
  $png = Join-Path $work ("{0}-{1}.png" -f [IO.Path]::GetFileNameWithoutExtension($svg), $n)
  $html = "$png.html"
  $body = (Get-Content $svg -Raw).Replace('<svg ', "<svg width='$n' height='$n' ")
  "<!doctype html><html><body style='margin:0;background:transparent'>$body</body></html>" | Set-Content $html -Encoding utf8
  Remove-Item $png -EA SilentlyContinue
  $p = Start-Process $edge -PassThru -Wait -WindowStyle Hidden -ArgumentList @(
    '--headless=new', '--disable-gpu', '--hide-scrollbars', '--no-first-run', '--mute-audio',
    "--user-data-dir=$work\profile", '--default-background-color=00000000',
    "--window-size=$n,$n", "--screenshot=$png", ('file:///' + $html.Replace('\', '/')))
  if (-not (Test-Path $png)) { throw "edge did not render $svg (exit $($p.ExitCode))" }
  $png
}

function Get-Png($img, [int]$n) {
  $b = New-Object Drawing.Bitmap $n, $n
  $g = [Drawing.Graphics]::FromImage($b)
  $g.InterpolationMode = 'HighQualityBicubic'; $g.SmoothingMode = 'HighQuality'; $g.PixelOffsetMode = 'HighQuality'
  $g.DrawImage($img, 0, 0, $n, $n); $g.Dispose()
  $ms = New-Object IO.MemoryStream; $b.Save($ms, [Drawing.Imaging.ImageFormat]::Png); $b.Dispose()
  , $ms.ToArray()
}

$sheet = @()
foreach ($name in $names) {
  $big = [Drawing.Image]::FromFile((Render (Join-Path $src "$name.svg") 1024))
  $small = [Drawing.Image]::FromFile((Render (Join-Path $src "$name-small.svg") 256))
  [IO.File]::WriteAllBytes((Join-Path $out "icon-$name.png"), (Get-Png $big 128))
  # ICO with PNG-compressed entries (Windows Vista and later); 16/24 px use the simpler drawing
  $sizes = 16, 24, 32, 48, 64, 128, 256
  $pngs = $sizes | ForEach-Object { if ($_ -le 24) { , (Get-Png $small $_) } else { , (Get-Png $big $_) } }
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
  $w.Flush(); [IO.File]::WriteAllBytes((Join-Path $out "icon-$name.ico"), $ms.ToArray())
  $sheet += , @($big, $small)
}
Copy-Item (Join-Path $out 'icon-paper.ico') (Join-Path $out 'icon.ico') -Force
Copy-Item (Join-Path $out 'icon-paper.png') (Join-Path $out '128x128.png') -Force
# the 1024 px default, for the macOS icon set (tools\build-mac.sh)
Copy-Item (Join-Path $work 'paper-1024.png') (Join-Path $out 'icon-1024.png') -Force

if ($Preview) {
  $bmp = New-Object Drawing.Bitmap 980, (170 * $names.Count + 20)
  $g = [Drawing.Graphics]::FromImage($bmp)
  $g.InterpolationMode = 'HighQualityBicubic'
  $g.FillRectangle((New-Object Drawing.SolidBrush ([Drawing.Color]::FromArgb(32, 32, 32))), 0, 0, 490, $bmp.Height)
  $g.FillRectangle((New-Object Drawing.SolidBrush ([Drawing.Color]::FromArgb(243, 243, 243))), 490, 0, 490, $bmp.Height)
  for ($r = 0; $r -lt $names.Count; $r++) {
    $y = 20 + 170 * $r; $big, $small = $sheet[$r]
    foreach ($ox in 0, 490) {
      $g.DrawImage($big, $ox + 20, $y, 150, 150)
      $x = $ox + 200
      foreach ($n in 48, 32, 24, 16) { $g.DrawImage($(if ($n -le 24) { $small } else { $big }), $x, $y + 50, $n, $n); $x += $n + 24 }
    }
  }
  $g.Dispose(); $bmp.Save($Preview); $bmp.Dispose()
  "preview: $Preview"
}
foreach ($pair in $sheet) { $pair[0].Dispose(); $pair[1].Dispose() }
"icons: $out"
