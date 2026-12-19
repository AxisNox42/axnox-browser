# Lepton engine package: the CEF runtime files (not the SDK, not bootstrap / chrome_elf, which ship
# in the installer) zipped flat -> <Out>\lepton-engine-<ver>-win-x64.zip, then engine.json gets its
# version, url, sha256 and size. The app downloads that zip into %LOCALAPPDATA%\Lepton\Engine\<ver>\.
#   tools/engine-pack.ps1 -Out <folder> [-Cef <cef_windows_x86_64 folder>] [-NoJson] [-Version <name>]
# The zip is reproducible (sorted entries, fixed dates): packing the same CEF again gives the same
# sha256, so engine.json stays valid. Upload it yourself (gh release) once it is checked.
param(
  [Parameter(Mandatory)][string]$Out,
  [string]$Cef,        # default: <proto\cef\cef-bin>\<engine.json version>\cef_windows_x86_64
  [switch]$NoJson,     # only make the zip, leave engine.json alone
  [string]$Version     # engine name when it differs from CEF's, e.g. 158.0.7-codecs (own build)
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$json = Join-Path $root 'engine.json'
. (Join-Path $PSScriptRoot 'cef-paths.ps1')

if (-not $Cef) { $Cef = Find-CefDist $root }
$Cef = (Resolve-Path $Cef).Path
# version from CEF's own archive.json ("cef_binary_158.0.7+g…"), else the folder name
$ver = $null
if ($Version) {
  if ($Version -notmatch '^\d+\.\d+\.\d+[-+_.a-z0-9]*$') { throw "bad -Version $Version" }
  $ver = $Version
}
$arch = Join-Path $Cef 'archive.json'
if (-not $ver -and (Test-Path $arch)) {
  $m = [regex]::Match((Get-Content $arch -Raw), 'cef_binary_(\d+\.\d+\.\d+)')
  if ($m.Success) { $ver = $m.Groups[1].Value }
}
if (-not $ver) { $ver = Split-Path (Split-Path $Cef -Parent) -Leaf }
if ($ver -notmatch '^\d+\.\d+\.\d+([-+_.a-z0-9]*)$') { throw "CEF version not found in $Cef" }

# runtime files: *.pak *.dll *.bin *.dat, the SwiftShader ICD, locales\ and the Chromium credits
# (licenses of everything inside libcef). chrome_elf.dll goes next to lepton.exe instead.
$files = @(Get-ChildItem $Cef -File | Where-Object {
    ($_.Extension -in '.pak', '.dll', '.bin', '.dat' -or $_.Name -in 'vk_swiftshader_icd.json', 'CREDITS.html') -and
    $_.Name -ne 'chrome_elf.dll'
  })
$files += @(Get-ChildItem (Join-Path $Cef 'locales') -File -Recurse)
foreach ($need in 'libcef.dll', 'resources.pak', 'icudtl.dat', 'v8_context_snapshot.bin') {
  if (-not ($files | Where-Object Name -eq $need)) { throw "$need missing in $Cef" }
}
$entries = $files | ForEach-Object {
  [pscustomobject]@{ Name = $_.FullName.Substring($Cef.Length).TrimStart('\').Replace('\', '/'); Path = $_.FullName }
} | Sort-Object Name -CaseSensitive

New-Item -ItemType Directory -Force $Out | Out-Null
$name = "lepton-engine-$ver-win-x64.zip"
$zip = Join-Path (Resolve-Path $Out).Path $name
Remove-Item $zip -Force -ErrorAction SilentlyContinue

Add-Type -AssemblyName System.IO.Compression
$me = [Diagnostics.Process]::GetCurrentProcess()
$prio = $me.PriorityClass
$me.PriorityClass = 'BelowNormal'   # the user works on this PC; compressing ~350 MB takes a while
try {
  $stamp = [DateTimeOffset]::new(2000, 1, 1, 0, 0, 0, [TimeSpan]::Zero)
  $fs = [IO.File]::Open($zip, 'CreateNew')
  $za = [IO.Compression.ZipArchive]::new($fs, [IO.Compression.ZipArchiveMode]::Create)
  try {
    foreach ($e in $entries) {
      $z = $za.CreateEntry($e.Name, [IO.Compression.CompressionLevel]::Optimal)
      $z.LastWriteTime = $stamp
      $src = [IO.File]::OpenRead($e.Path)
      $dst = $z.Open()
      try { $src.CopyTo($dst) } finally { $dst.Dispose(); $src.Dispose() }
    }
  } finally { $za.Dispose(); $fs.Dispose() }
} finally { $me.PriorityClass = $prio }

$size = (Get-Item $zip).Length
$sha = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLowerInvariant()
$unpacked = ($files | Measure-Object Length -Sum).Sum
$url = "https://github.com/AxisNox42/axnox-apps/releases/download/lepton-engine-$ver/$name"

if (-not $NoJson) {
  # keep a custom host from an existing engine.json, only the version in its url changes
  if (Test-Path $json) {
    $old = Get-Content $json -Raw -Encoding UTF8 | ConvertFrom-Json
    if ($old.url -and $old.version) { $url = $old.url.Replace($old.version, $ver) }
  }
  $text = "{`n" +
    "  `"version`": `"$ver`",`n" +
    "  `"url`": `"$url`",`n" +
    "  `"sha256`": `"$sha`",`n" +
    "  `"size`": $size`n" +
    "}`n"
  [IO.File]::WriteAllText($json, $text, [Text.UTF8Encoding]::new($false))
}

"engine   $ver ($($entries.Count) files, unpacked $([math]::Round($unpacked / 1MB, 1)) MB)"
"zip      $zip"
"size     $size bytes ($([math]::Round($size / 1MB, 1)) MB)"
"sha256   $sha"
"url      $url"
if ($NoJson) { "engine.json not changed (-NoJson)" } else { "engine.json updated" }
