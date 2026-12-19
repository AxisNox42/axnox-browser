# Release build + NSIS installer -> target\release\bundle\Lepton_<ver>_x64-setup.exe (or -Out)
#   tools/build.ps1 [-Out <folder>] [-Engine] [-NoCargo] [-NoInstaller]
# -NoCargo uses the existing builds (run cargo yourself, e.g. from Git Bash without a new console:
#   cmd //c "start /b /low /wait cargo build --release -p lepton-app -j 4"   (CARGO_TARGET_DIR=target)
#   and the same with --features cef, CEF_PATH=<cef-bin>, Ninja on PATH, CARGO_TARGET_DIR=<CEF target>)
# -NoInstaller stops after the install folder and prints the makensis command line instead.
# Install folder (staged in <Out>\stage, see docs/Plans/2026-12-13_engine-download_spec.md):
#   lepton.exe          CEF's bootstrap.exe with Lepton's icons/version (tools/sandbox-bundle.ps1)
#   lepton.dll          the app, --features cef (loads the downloaded engine)
#   chrome_elf.dll      needed by bootstrap
#   lepton-webview.exe  the app on WebView2, used while the engine is not downloaded yet
#   THIRD-PARTY-NOTICES.txt
# The engine itself is a separate zip (tools/engine-pack.ps1, -Engine here). engine.json is built
# into the app, so with -Engine the zip is packed (and engine.json updated) before compiling.
# The two builds both make a lepton.exe, so they use different target folders: target\ here and
# a short one for CEF (cef-dll-sys's CMake build breaks on long paths; see tools/cef-paths.ps1).
# Builds run at low priority with 4 jobs: the PC stays usable. cargo writes progress to stderr,
# so only exit codes count.
param(
  [string]$Out,      # default target\release\bundle
  [switch]$Engine,   # also make lepton-engine-<ver>-win-x64.zip in -Out and update engine.json
  [switch]$NoCargo,
  [switch]$NoInstaller
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
Set-Location $root
. (Join-Path $PSScriptRoot 'cef-paths.ps1')
$ver = (Select-String -Path "$root\app\Cargo.toml" -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
if (-not $Out) { $Out = "$root\target\release\bundle" }
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
$cefBin = Find-CefBin $root
$cef = Find-CefDist $root
$cefTarget = Find-CefTarget $root
$webTarget = "$root\target"
$nsis = "$env:LOCALAPPDATA\tauri\NSIS\makensis.exe"   # the NSIS that Tauri's bundler downloads
if (-not (Test-Path $nsis)) { throw "makensis not found: $nsis" }

# cargo at low priority, 4 jobs, in its own target folder; extra env vars only for this call
function Invoke-Cargo([string]$cargoArgs, [string]$target, [hashtable]$envVars = @{}) {
  $ErrorActionPreference = 'Continue'   # stderr lines of native tools are not errors here
  $saved = @{}
  $envVars['CARGO_TARGET_DIR'] = $target
  foreach ($k in $envVars.Keys) { $saved[$k] = [Environment]::GetEnvironmentVariable($k); [Environment]::SetEnvironmentVariable($k, $envVars[$k]) }
  try {
    # /v:on + exit !errorlevel!: start /wait's exit code is what cmd returns
    cmd /v:on /c "start /b /low /wait cargo $cargoArgs -j 4 & exit !errorlevel!"
    if ($LASTEXITCODE) { throw "cargo $cargoArgs failed ($LASTEXITCODE)" }
  } finally {
    foreach ($k in $saved.Keys) { [Environment]::SetEnvironmentVariable($k, $saved[$k]) }
  }
}

if ($Engine) {
  & "$PSScriptRoot\engine-pack.ps1" -Cef $cef -Out $Out
}

# 1. WebView2 build -> lepton-webview.exe
if (-not $NoCargo) {
Invoke-Cargo 'build --release -p lepton-app' $webTarget

# 2. CEF build -> lepton.dll (and a lepton.exe whose icons/version go into bootstrap)
$vs = & "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -latest -property installationPath
$cmake = "$vs\Common7\IDE\CommonExtensions\Microsoft\CMake"
$path = (@("$cmake\Ninja", "$cmake\CMake\bin") | Where-Object { Test-Path $_ }) -join ';'
# --lib: only lepton.dll is shipped; building the bin too links two "lepton" targets that
# write the same deps\lepton.pdb at once (LNK1201 now and then)
Invoke-Cargo 'build --release -p lepton-app --features cef --lib' $cefTarget @{ CEF_PATH = $cefBin; PATH = "$path;$env:PATH" }
}
foreach ($f in "$webTarget\release\lepton.exe", "$cefTarget\release\lepton.dll") {
  if (-not (Test-Path $f)) { throw "missing build output: $f" }
}

# 3. install folder
$stage = "$Out\stage"
if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
& "$PSScriptRoot\sandbox-bundle.ps1" -Cef $cef -Target "$cefTarget\release" -Out $stage -ResFrom "$webTarget\release\lepton.exe"
$got = (Get-Item "$stage\lepton.exe").VersionInfo.ProductVersion
if ($got -ne $ver) { throw "lepton.exe says version $got, expected $ver" }
Copy-Item "$webTarget\release\lepton.exe" "$stage\lepton-webview.exe" -Force
& { $ErrorActionPreference = 'Continue'; python -I "$root\tools\notices.py" --cef --out "$stage\THIRD-PARTY-NOTICES.txt" }
if ($LASTEXITCODE) { throw "notices failed" }

# 4. installer
if ($NoInstaller) {
  "install folder ready: $stage"
  "installer: `"$nsis`" /V2 /DVERSION=$ver /DSTAGE=$stage /DOUTDIR=$Out $root\tools\installer.nsi"
  return
}
& { $ErrorActionPreference = 'Continue'; & $nsis /V2 "/DVERSION=$ver" "/DSTAGE=$stage" "/DOUTDIR=$Out" "$root\tools\installer.nsi" }
if ($LASTEXITCODE) { throw "makensis failed" }

$setup = Get-Item "$Out\Lepton_${ver}_x64-setup.exe"
$folder = (Get-ChildItem $stage -File -Recurse | Measure-Object Length -Sum).Sum
""
"installer       $($setup.FullName)  $([math]::Round($setup.Length / 1MB, 1)) MB"
"install folder  $stage  $([math]::Round($folder / 1MB, 1)) MB"
Get-ChildItem $stage -File | ForEach-Object { "  {0,-26} {1,8:N0} KB" -f $_.Name, ($_.Length / 1KB) }
$setup
