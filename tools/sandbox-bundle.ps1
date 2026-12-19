# Lepton with the CEF engine, sandboxed: CEF's bootstrap.exe becomes lepton.exe (with Lepton's
# icons and version info, so Task Manager and Explorer show Lepton) and loads lepton.dll, the app
# built as a DLL (app/src/dll.rs). Every engine process is that same lepton.exe.
#   tools/sandbox-bundle.ps1 -Cef <cef_windows_x86_64 folder> -Target <cargo target\release> -Out <folder> [-WithEngine]
# Build first: cargo build -p lepton-app --features cef --release
# Without -WithEngine (the installer's set, tools/build.ps1): lepton.exe, lepton.dll and chrome_elf.dll
# only; the engine (libcef.dll, *.pak, locales\, ...) is downloaded by the app (tools/engine-pack.ps1).
# -WithEngine also copies the engine files next to them: the all-in-one dev bundle.
param([Parameter(Mandatory)][string]$Cef, [Parameter(Mandatory)][string]$Target, [Parameter(Mandatory)][string]$Out,
  [string]$ResFrom = '',   # exe to take icons/version from (default: <Target>\lepton.exe, which a --lib build leaves stale)
  [switch]$WithEngine)
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $Out | Out-Null
if ($WithEngine) {
  # engine files (not the SDK: include, cmake, libcef.lib, bootstrapc.exe)
  foreach ($f in Get-ChildItem $Cef -File) {
    if ($f.Extension -in '.pak', '.dll', '.bin', '.dat' -or $f.Name -eq 'vk_swiftshader_icd.json') { Copy-Item $f.FullName $Out -Force }
  }
  Copy-Item (Join-Path $Cef 'locales') $Out -Recurse -Force
} else {
  # bootstrap.exe imports chrome_elf.dll, so it has to sit next to lepton.exe
  Copy-Item (Join-Path $Cef 'chrome_elf.dll') $Out -Force
}
Copy-Item (Join-Path $Target 'lepton.dll') (Join-Path $Out 'lepton.dll') -Force

# bootstrap.exe keeps all its resources (manifest, ...) but icons (3, 14) and version (16),
# which come from the normal lepton.exe build
Add-Type @"
using System; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class ResSwap {
  delegate bool EnumTypeProc(IntPtr m, IntPtr type, IntPtr l);
  delegate bool EnumNameProc(IntPtr m, IntPtr type, IntPtr name, IntPtr l);
  delegate bool EnumLangProc(IntPtr m, IntPtr type, IntPtr name, ushort lang, IntPtr l);
  [DllImport("kernel32.dll", CharSet=CharSet.Unicode)] static extern IntPtr LoadLibraryEx(string f, IntPtr h, uint fl);
  [DllImport("kernel32.dll")] static extern bool FreeLibrary(IntPtr m);
  [DllImport("kernel32.dll")] static extern bool EnumResourceTypes(IntPtr m, EnumTypeProc f, IntPtr l);
  [DllImport("kernel32.dll")] static extern bool EnumResourceNames(IntPtr m, IntPtr t, EnumNameProc f, IntPtr l);
  [DllImport("kernel32.dll")] static extern bool EnumResourceLanguages(IntPtr m, IntPtr t, IntPtr n, EnumLangProc f, IntPtr l);
  [DllImport("kernel32.dll")] static extern IntPtr FindResourceEx(IntPtr m, IntPtr t, IntPtr n, ushort lang);
  [DllImport("kernel32.dll")] static extern IntPtr LoadResource(IntPtr m, IntPtr r);
  [DllImport("kernel32.dll")] static extern IntPtr LockResource(IntPtr h);
  [DllImport("kernel32.dll")] static extern uint SizeofResource(IntPtr m, IntPtr r);
  [DllImport("kernel32.dll", CharSet=CharSet.Unicode)] static extern IntPtr BeginUpdateResource(string f, bool del);
  [DllImport("kernel32.dll")] static extern bool UpdateResource(IntPtr u, IntPtr t, IntPtr n, ushort lang, byte[] d, uint s);
  [DllImport("kernel32.dll")] static extern bool EndUpdateResource(IntPtr u, bool discard);
  class Res { public IntPtr T, N; public ushort L; public byte[] D; }
  // names/types: ints stay ints; strings are copied to unmanaged memory
  static IntPtr Keep(IntPtr p) { return ((long)p >> 16) == 0 ? p : Marshal.StringToHGlobalUni(Marshal.PtrToStringUni(p)); }
  static List<Res> Read(string file, Func<long, bool> want) {
    var list = new List<Res>(); IntPtr m = LoadLibraryEx(file, IntPtr.Zero, 0x22);
    if (m == IntPtr.Zero) throw new Exception("load " + file);
    EnumResourceTypes(m, (mm, t, l) => {
      bool isInt = ((long)t >> 16) == 0; if (isInt && !want((long)t)) return true; if (!isInt && !want(-1)) return true;
      EnumResourceNames(mm, t, (m2, t2, n, l2) => {
        EnumResourceLanguages(m2, t2, n, (m3, t3, n3, lang, l3) => {
          IntPtr r = FindResourceEx(m3, t3, n3, lang); uint sz = SizeofResource(m3, r);
          byte[] d = new byte[sz]; Marshal.Copy(LockResource(LoadResource(m3, r)), d, 0, (int)sz);
          list.Add(new Res { T = Keep(t3), N = Keep(n3), L = lang, D = d }); return true; }, IntPtr.Zero);
        return true; }, IntPtr.Zero);
      return true; }, IntPtr.Zero);
    FreeLibrary(m); return list;
  }
  public static string Run(string boot, string ours, string outFile) {
    Func<long, bool> mine = t => t == 3 || t == 14 || t == 16;
    var keep = Read(boot, t => !mine(t)); var add = Read(ours, mine);
    System.IO.File.Copy(boot, outFile, true);
    IntPtr u = BeginUpdateResource(outFile, true); if (u == IntPtr.Zero) throw new Exception("begin");
    foreach (var r in keep) UpdateResource(u, r.T, r.N, r.L, r.D, (uint)r.D.Length);
    foreach (var r in add) UpdateResource(u, r.T, r.N, r.L, r.D, (uint)r.D.Length);
    if (!EndUpdateResource(u, false)) throw new Exception("end");
    return "kept " + keep.Count + ", added " + add.Count;
  }
}
"@
$r = [ResSwap]::Run((Join-Path $Cef 'bootstrap.exe'), $(if ($ResFrom) { $ResFrom } else { Join-Path $Target 'lepton.exe' }), (Join-Path $Out 'lepton.exe'))
"lepton.exe: bootstrap resources $r"
