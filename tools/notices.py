"""Writes target/release/THIRD-PARTY-NOTICES.txt: every crate shipped in lepton.exe
(normal dependencies for Windows x64) with its license and the license texts it carries.
Identical license texts are printed once and listed with all crates that use them.

Run from the Axnox_Browser folder: python -I tools/notices.py [--cef] [--out FILE]
  --cef   the installer with the CEF engine (tools/build.ps1): crates of both builds
          (lepton.dll with --features cef, lepton-webview.exe without) and the engine notice
  --out   where to write (default target/release/THIRD-PARTY-NOTICES.txt)
"""
import argparse
import hashlib
import json
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
TARGET = "x86_64-pc-windows-msvc"
APP = "lepton-app"
LICENSE_PREFIXES = ("license", "licence", "copying", "notice", "copyright", "unlicense")

ap = argparse.ArgumentParser()
ap.add_argument("--cef", action="store_true")
ap.add_argument("--out")
opt = ap.parse_args()
# the CEF build is a superset of the WebView2 one (the cef crate is optional, nothing is dropped)
FEATURES = ["--features", "lepton-app/cef"] if opt.cef else []

meta = json.loads(
    subprocess.check_output(
        ["cargo", "metadata", "--format-version", "1", "--filter-platform", TARGET, *FEATURES],
        cwd=ROOT,
    )
)
pkgs = {p["id"]: p for p in meta["packages"]}

# What is really compiled in: `cargo tree` over normal edges (metadata's resolve over-approximates).
tree = subprocess.check_output(
    ["cargo", "tree", "-p", APP, "-e", "normal", "--target", TARGET, "--prefix", "none", "-f", "{p}", *FEATURES],
    cwd=ROOT, text=True,
)
wanted = set()
for line in tree.splitlines():
    parts = line.split()
    if len(parts) >= 2 and parts[1].startswith("v"):
        wanted.add((parts[0], parts[1][1:]))
seen = {i for i, p in pkgs.items() if (p["name"], p["version"]) in wanted}

ours = {"lepton-app", "lepton"}
crates = sorted((pkgs[i] for i in seen if pkgs[i]["name"] not in ours), key=lambda p: (p["name"], p["version"]))

texts = {}  # hash -> (text, [crate labels])
lines = []
for p in crates:
    label = f'{p["name"]} {p["version"]}'
    lic = p.get("license") or ("see file " + p["license_file"] if p.get("license_file") else "unknown")
    src = p.get("repository") or ""
    lines.append(f"- {label} — {lic}" + (f" — {src}" if src else ""))
    d = pathlib.Path(p["manifest_path"]).parent
    files = [f for f in d.rglob("*") if f.is_file() and f.name.lower().startswith(LICENSE_PREFIXES)
             and len(f.relative_to(d).parts) <= 2]
    for f in sorted(files):
        try:
            t = f.read_text(encoding="utf-8", errors="replace").strip()
        except OSError:
            continue
        if not t:
            continue
        h = hashlib.sha1(t.encode()).hexdigest()
        texts.setdefault(h, (t, []))[1].append(f"{label} ({f.name})")

out = pathlib.Path(opt.out) if opt.out else ROOT / "target" / "release" / "THIRD-PARTY-NOTICES.txt"
out.parent.mkdir(parents=True, exist_ok=True)
with out.open("w", encoding="utf-8", newline="\r\n") as w:
    w.write("Lepton — third-party software notices\n")
    w.write("=" * 60 + "\n\n")
    if opt.cef:
        w.write("The web engine is the Chromium Embedded Framework (CEF, BSD license,\n")
        w.write("https://github.com/chromiumembedded/cef) with Chromium. It is not in the installer:\n")
        w.write("Lepton downloads it into %LOCALAPPDATA%\\Lepton\\Engine\\<version>\\, where CREDITS.html\n")
        w.write("lists the licenses of Chromium and its components. lepton.exe is CEF's bootstrap.exe\n")
        w.write("and chrome_elf.dll comes from the same CEF distribution (BSD license).\n")
        w.write("Until the engine is there, Lepton (lepton-webview.exe) uses Microsoft Edge WebView2\n")
        w.write("Runtime, installed and updated by Windows; it is not included in this program either.\n\n")
    else:
        w.write("The web engine is Microsoft Edge WebView2 Runtime, installed and updated by Windows;\n")
        w.write("it is not included in this program.\n\n")
    w.write("The user interface is made with Slint (https://slint.dev), used under the\n")
    w.write("Slint Royalty-free Desktop, Mobile, and Web Applications License 2.0.\n\n")
    w.write(f"Rust crates in this program ({len(crates)}):\n\n")
    w.write("\n".join(lines) + "\n\n")
    w.write("=" * 60 + "\nLicense texts\n" + "=" * 60 + "\n")
    for t, users in texts.values():
        w.write("\n" + "-" * 60 + "\nUsed by: " + ", ".join(users) + "\n" + "-" * 60 + "\n\n")
        w.write(t + "\n")
MIT = """Permission is hereby granted, free of charge, to any person obtaining a copy of this software
and associated documentation files (the "Software"), to deal in the Software without restriction,
including without limitation the rights to use, copy, modify, merge, publish, distribute,
sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or
substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT
NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES
OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN
CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE."""

missing = [p for p in crates if not any(f'{p["name"]} {p["version"]} (' in u for _, us in texts.values() for u in us)]
if missing:
    with out.open("a", encoding="utf-8", newline="\r\n") as w:
        w.write("\n" + "=" * 60 + "\nCrates published without a license file\n" + "=" * 60 + "\n")
        w.write("Their license is given by SPDX id. Apache-2.0 and the Slint licenses appear in full above;\n")
        w.write("for MIT the standard text follows each copyright line.\n")
        for p in missing:
            who = ", ".join(p.get("authors") or []) or "the " + p["name"] + " authors"
            w.write(f'\n- {p["name"]} {p["version"]} — {p.get("license") or "unknown"} — Copyright (c) {who}\n')
            if "MIT" in (p.get("license") or ""):
                w.write("\n" + MIT + "\n")
    print("crates without a license file (copyright + SPDX added):", ", ".join(p["name"] for p in missing))
print(f"final size {out.stat().st_size // 1024} KB")
sys.exit(0)
