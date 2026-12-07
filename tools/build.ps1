# Release build + NSIS installer -> target\release\bundle\AxNox-Browser_<ver>_x64-setup.exe
# cargo writes progress to stderr, so only exit codes count
$root = Split-Path $PSScriptRoot -Parent
Set-Location $root
$ver = (Select-String -Path "$root\app\Cargo.toml" -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
cargo build --release -p axnox-browser
if ($LASTEXITCODE) { throw "cargo build failed" }
python -I "$root\tools\notices.py"
if ($LASTEXITCODE) { throw "notices failed" }
New-Item -ItemType Directory -Force "$root\target\release\bundle" | Out-Null
$nsis = "$env:LOCALAPPDATA\tauri\NSIS\makensis.exe"
& $nsis /V2 "/DVERSION=$ver" "$root\tools\installer.nsi"
if ($LASTEXITCODE) { throw "makensis failed" }
Get-Item "$root\target\release\bundle\AxNox-Browser_${ver}_x64-setup.exe"
