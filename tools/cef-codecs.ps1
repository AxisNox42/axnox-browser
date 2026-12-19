<#
  Build CEF 158.0.7 (same commit Lepton uses) with H.264/AAC.
  Spec: docs/Plans/2026-12-13_codec-engine_spec.md
  -Phase fetch : download sources only (no build)
  -Phase hooks : gclient runhooks (automate skips them when nothing changed)
  -Phase build : build + minimal distribution (sources already there)
  Runs at BelowNormal priority with 6 parallel jobs (LEPTON_JOBS): slower, but the PC stays usable and memory stays free.
  Logs go to <series>\cerf\cefb-*.log. Don't run tools/build.ps1 meanwhile: its cargo runs at Idle (start /low) and starves (45 min for one crate).
#>
param(
  [ValidateSet('fetch', 'hooks', 'build')] [string]$Phase = 'fetch',
  [string]$Root = 'D:\cefb'
)
$ErrorActionPreference = 'Stop'
(Get-Process -Id $PID).PriorityClass = 'BelowNormal'   # children inherit it
# 6 jobs at once (not one per core): keeps memory use down; automate-git.py is patched to pass it to autoninja
if (-not $env:LEPTON_JOBS) { $env:LEPTON_JOBS = '6' }
New-Item -ItemType Directory -Force $Root | Out-Null
$auto = Join-Path $Root 'automate-git.py'
if (-not (Test-Path $auto)) {
  curl.exe -sSfL -o $auto 'https://raw.githubusercontent.com/chromiumembedded/cef/8127/tools/automate/automate-git.py'
}
$env:PYTHONUTF8 = '1'   # Korean Windows: cp949 default breaks Chromium hooks
$env:PYTHONIOENCODING = 'utf-8'
$env:DEPOT_TOOLS_WIN_TOOLCHAIN = '0'
$env:GYP_MSVS_VERSION = '2026'   # Chromium 158 needs VS 2026 (18.x) + SDK 10.0.28000
$env:vs2026_install = 'C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools'   # Build Tools installs under (x86)
$env:CEF_USE_GN = '1'
$env:GN_DEFINES = 'is_official_build=true proprietary_codecs=true ffmpeg_branding=Chrome symbol_level=0 blink_symbol_level=0 v8_symbol_level=0'
$env:CEF_ARCHIVE_FORMAT = 'tar.bz2'
$env:GN_OUT_CONFIGS = 'Release_GN_x64'   # only x64 release (x86 needs SDK x86 debuggers, we don't ship it)

$common = @("$auto", "--download-dir=$Root\src-root", "--depot-tools-dir=$Root\depot_tools",
  '--branch=8127', '--checkout=8900448', '--no-chromium-history', '--x64-build', '--with-pgo-profiles')
if ($Phase -eq 'hooks') {
  $env:PATH = "$Root\depot_tools;$env:PATH"
  Push-Location "$Root\src-root\chromium"
  try { & cmd /c gclient runhooks; if ($LASTEXITCODE) { throw "runhooks failed ($LASTEXITCODE)" } } finally { Pop-Location }
  return
}
if ($Phase -eq 'fetch') {
  $args2 = $common + @('--no-build', '--no-distrib')
} else {
  $args2 = $common + @('--no-update', '--force-build', '--force-distrib', '--no-debug-build', '--minimal-distrib-only',
    '--no-distrib-docs', '--no-distrib-symbols', '--build-target=cefsimple')
}
$ErrorActionPreference = 'Continue'   # python writes notes to stderr; only its exit code counts
& python @args2
if ($LASTEXITCODE) { throw "automate-git failed ($LASTEXITCODE)" }
