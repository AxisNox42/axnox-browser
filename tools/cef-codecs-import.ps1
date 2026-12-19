# Takes the codec CEF build (tools/cef-codecs.ps1 -Phase build) and lays it out like the downloaded
# CEF: <cef-bin>\<Name>\cef_windows_x86_64 with Release\ and Resources\ flattened, so
# engine-pack.ps1 / build.ps1 use it as they use the stock one.
#   tools/cef-codecs-import.ps1 [-Name 158.0.7-codecs] [-BuildRoot D:\cefb]
# Then: tools/engine-pack.ps1 -Out <folder> -Version 158.0.7-codecs
param(
  [string]$Name = '158.0.7-codecs',
  [string]$BuildRoot = 'D:\cefb'
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
. (Join-Path $PSScriptRoot 'cef-paths.ps1')

$distRoot = Join-Path $BuildRoot 'src-root\chromium\src\cef\binary_distrib'
$dist = Get-ChildItem $distRoot -Directory -Filter 'cef_binary_*_windows64_minimal' -ErrorAction SilentlyContinue |
  Sort-Object LastWriteTime | Select-Object -Last 1
if (-not $dist) {
  $tar = Get-ChildItem $distRoot -File -Filter 'cef_binary_*_windows64_minimal.tar.bz2' |
    Sort-Object LastWriteTime | Select-Object -Last 1
  if (-not $tar) { throw "no minimal distribution in $distRoot (build not finished?)" }
  & tar.exe -xjf $tar.FullName -C $distRoot
  if ($LASTEXITCODE) { throw "tar failed ($LASTEXITCODE)" }
  $dist = Get-Item (Join-Path $distRoot ($tar.Name -replace '\.tar\.bz2$', ''))
}
if ($dist.Name -notmatch '^cef_binary_158\.0\.7\+g8900448') { throw "unexpected CEF build $($dist.Name) (need 158.0.7+g8900448)" }
foreach ($need in 'Release\libcef.dll', 'Resources\resources.pak') {
  if (-not (Test-Path (Join-Path $dist.FullName $need))) { throw "$need missing in $($dist.FullName)" }
}

$bin = Find-CefBin $root
$out = Join-Path $bin "$Name\cef_windows_x86_64"
if (Test-Path $out) { Remove-Item $out -Recurse -Force }
New-Item -ItemType Directory -Force $out | Out-Null
# Release\* and Resources\* go flat to the top, as in the stock download
foreach ($sub in 'Release', 'Resources') {
  Get-ChildItem (Join-Path $dist.FullName $sub) | Copy-Item -Destination $out -Recurse -Force
}
foreach ($item in 'include', 'libcef_dll', 'cmake', 'CMakeLists.txt', 'CREDITS.html', 'LICENSE.txt', 'README.txt') {
  $p = Join-Path $dist.FullName $item
  if (Test-Path $p) { Copy-Item $p -Destination $out -Recurse -Force }
}
$arch = [ordered]@{ type = 'minimal'; name = "$($dist.Name).tar.bz2"; build = $Name }
[IO.File]::WriteAllText((Join-Path $out 'archive.json'), ($arch | ConvertTo-Json), [Text.UTF8Encoding]::new($false))

# same ABI as the stock engine the app is compiled against: cef_api_hash.h must match
$stock = Join-Path $bin '158.0.7\cef_windows_x86_64\include\cef_api_hash.h'
if (Test-Path $stock) {
  $a = (Get-FileHash $stock).Hash; $b = (Get-FileHash (Join-Path $out 'include\cef_api_hash.h')).Hash
  if ($a -ne $b) { throw "cef_api_hash.h differs from the stock 158.0.7: ABI mismatch" }
}
$dll = Get-Item (Join-Path $out 'libcef.dll')
"imported $($dist.Name) -> $out"
"libcef.dll $([math]::Round($dll.Length / 1MB, 1)) MB, version $($dll.VersionInfo.FileVersion)"
