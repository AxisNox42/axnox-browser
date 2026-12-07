# Renders app\icons\icon.svg to a 1024px PNG with headless Edge, then runs make-icons.ps1 on it
# (app\icons\128x128.png + icon.ico). -Preview also writes a sheet of the icon at 256/64/32/16 px.
param([string]$Preview = '')
$root = Split-Path $PSScriptRoot -Parent
$svg = Join-Path $root 'app\icons\icon.svg'
$work = Join-Path $env:TEMP 'axnox-browser-icon'
New-Item -ItemType Directory -Force $work | Out-Null
$png = Join-Path $work 'icon-1024.png'
$html = Join-Path $work 'icon.html'
$body = (Get-Content $svg -Raw).Replace('<svg ', "<svg width='1024' height='1024' ")
"<!doctype html><html><body style='margin:0;background:transparent'>$body</body></html>" | Set-Content $html -Encoding utf8
Remove-Item $png -EA SilentlyContinue
$edge = 'C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe'
$p = Start-Process $edge -PassThru -Wait -WindowStyle Hidden -ArgumentList @(
  '--headless=new', '--disable-gpu', '--hide-scrollbars', '--no-first-run',
  "--user-data-dir=$work\profile", '--default-background-color=00000000',
  '--window-size=1024,1024', "--screenshot=$png", ('file:///' + $html.Replace('\', '/')))
if (-not (Test-Path $png)) { throw "edge did not render (exit $($p.ExitCode))" }
& (Join-Path $PSScriptRoot 'make-icons.ps1') -Src $png
if ($Preview) {
  Add-Type -AssemblyName System.Drawing
  $img = [Drawing.Image]::FromFile($png)
  $sheet = New-Object Drawing.Bitmap 760, 300
  $g = [Drawing.Graphics]::FromImage($sheet)
  $g.InterpolationMode = 'HighQualityBicubic'
  $g.FillRectangle((New-Object Drawing.SolidBrush ([Drawing.Color]::FromArgb(32, 33, 38))), 0, 0, 380, 300)
  $g.FillRectangle([Drawing.Brushes]::WhiteSmoke, 380, 0, 380, 300)
  foreach ($ox in 0, 380) {
    $g.DrawImage($img, $ox + 10, 20, 256, 256)
    $g.DrawImage($img, $ox + 286, 20, 64, 64)
    $g.DrawImage($img, $ox + 286, 100, 32, 32)
    $g.DrawImage($img, $ox + 286, 150, 16, 16)
  }
  $g.Dispose(); $sheet.Save($Preview); $sheet.Dispose(); $img.Dispose()
  "preview: $Preview"
}
