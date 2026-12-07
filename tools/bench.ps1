param([string]$Exe = "", [int]$Idle = 60, [string]$Out = "")
# CPU/memory of the browser process and its WebView2 process tree while idle.
# Run outside the Claude package (WMI) — see CLAUDE.md 3.1. Pass -Exe to compare another browser
# (Edge: msedge.exe with its own --user-data-dir), default: the release AxNox Browser.
$root = Split-Path $PSScriptRoot -Parent
if ($Exe -eq "") { $Exe = "$root\target\release\axnox-browser.exe" }
$name = [IO.Path]::GetFileNameWithoutExtension($Exe)

function Tree($rootPid) {
  $all = Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId, Name
  $ids = @($rootPid); $added = $true
  while ($added) {
    $added = $false
    foreach ($p in $all) { if ($ids -contains $p.ParentProcessId -and -not ($ids -contains $p.ProcessId)) { $ids += $p.ProcessId; $added = $true } }
  }
  $ids
}
function Sample($ids) {
  $cpu = 0.0; $mem = 0
  foreach ($i in $ids) { $p = Get-Process -Id $i -EA SilentlyContinue; if ($p) { $cpu += $p.TotalProcessorTime.TotalSeconds; $mem += $p.PrivateMemorySize64 } }
  [pscustomobject]@{ Cpu = $cpu; Mem = $mem }
}

$main = Get-Process $name -EA SilentlyContinue | Where-Object { $_.Path -eq $Exe } | Sort-Object StartTime | Select-Object -First 1
if (-not $main) { "not running: $Exe"; exit 1 }
$ids = Tree $main.Id
$a1 = $main.TotalProcessorTime.TotalSeconds; $t1 = Sample $ids
Start-Sleep -Seconds $Idle
$main.Refresh(); $a2 = $main.TotalProcessorTime.TotalSeconds; $t2 = Sample (Tree $main.Id)
$cores = [Environment]::ProcessorCount
$r = [pscustomobject]@{
  exe = $Exe
  processes = $ids.Count
  idle_s = $Idle
  app_cpu_pct = [math]::Round(($a2 - $a1) / $Idle / $cores * 100, 3)
  app_cpu_s = [math]::Round($a2 - $a1, 3)
  app_private_mb = [math]::Round($main.PrivateMemorySize64 / 1MB, 1)
  tree_cpu_pct = [math]::Round(($t2.Cpu - $t1.Cpu) / $Idle / $cores * 100, 3)
  tree_private_mb = [math]::Round($t2.Mem / 1MB, 1)
}
$r | Format-List | Out-String
if ($Out -ne "") { $r | ConvertTo-Json | Set-Content -Encoding utf8 $Out }
