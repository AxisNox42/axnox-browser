# Shared by build.ps1 / engine-pack.ps1 (dot-source): where the CEF distribution and the CEF
# build's target folder are. The CEF files (~600 MB) live once in the main checkout's
# proto\cef\cef-bin, so a worktree looks upwards for it. $env:CEF_PATH wins when set.

# folder holding <version>\cef_windows_x86_64 (what the cef crate wants in CEF_PATH)
function Find-CefBin([string]$root) {
  if ($env:CEF_PATH -and (Test-Path $env:CEF_PATH)) { return (Resolve-Path $env:CEF_PATH).Path }
  $d = $root
  while ($d) {
    $c = Join-Path $d 'proto\cef\cef-bin'
    if (Test-Path $c) { return (Resolve-Path $c).Path }
    $d = Split-Path $d -Parent
  }
  throw "proto\cef\cef-bin not found above $root (or set CEF_PATH)"
}

# the engine version this build is pinned to (engine.json), else the newest one there
function Get-EngineVersion([string]$root, [string]$bin) {
  $json = Join-Path $root 'engine.json'
  if (Test-Path $json) {
    $v = (Get-Content $json -Raw -Encoding UTF8 | ConvertFrom-Json).version
    if ($v) { return $v }
  }
  (Get-ChildItem $bin -Directory | Sort-Object { [version]$_.Name } | Select-Object -Last 1).Name
}

function Find-CefDist([string]$root) {
  $bin = Find-CefBin $root
  $d = Join-Path $bin "$(Get-EngineVersion $root $bin)\cef_windows_x86_64"
  if (-not (Test-Path (Join-Path $d 'libcef.dll'))) { throw "no CEF distribution at $d" }
  $d
}

# cargo target folder for --features cef. Its path must stay short: cef-dll-sys builds the CEF C++
# wrapper with CMake, which fails on long paths. Default: proto\cef\target next to cef-bin.
function Find-CefTarget([string]$root) {
  if ($env:LEPTON_CEF_TARGET) { return $env:LEPTON_CEF_TARGET }
  Join-Path (Split-Path (Find-CefBin $root) -Parent) 'target'
}
