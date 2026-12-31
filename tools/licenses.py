"""Collects the licenses of everything that is packed into the app. Usage: licenses.py <file to write>"""

import json
import subprocess
import sys
from importlib.metadata import distribution
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PYTHON_PARTS = ("pywebview", "pythonnet", "clr_loader", "cffi", "pycparser", "bottle", "proxy_tools", "typing_extensions", "pyinstaller")

# Its files come inside pywebview, without this text.
WEBVIEW2 = """Copyright (C) Microsoft Corporation. All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are
met:

   * Redistributions of source code must retain the above copyright
notice, this list of conditions and the following disclaimer.
   * Redistributions in binary form must reproduce the above
copyright notice, this list of conditions and the following disclaimer
in the documentation and/or other materials provided with the
distribution.
   * The name of Microsoft Corporation, or the names of its contributors
may not be used to endorse or promote products derived from this
software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS
"AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT
LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR
A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT
OWNER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT
LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE."""


def is_license(name: str) -> bool:
    return Path(name).name.lower().startswith(("license", "licence", "copying", "notice", "copyright"))


def python_parts():
    base = Path(sys.base_prefix) / "LICENSE.txt"
    yield f"Python {sys.version.split()[0]}", "PSF-2.0", [base] if base.exists() else []
    for name in PYTHON_PARTS:
        d = distribution(name)
        kind = d.metadata.get("License-Expression") or (d.metadata.get("License") or "see below").splitlines()[0]
        yield f"{d.name} {d.version}", kind, [Path(d.locate_file(f)) for f in d.files or [] if is_license(str(f))]


def rust_parts():
    command = ["cargo", "metadata", "--format-version", "1", "--filter-platform", "x86_64-pc-windows-msvc", "--manifest-path", str(ROOT / "engine" / "Cargo.toml")]
    found = json.loads(subprocess.run(command, capture_output=True, check=True).stdout)
    for p in sorted(found["packages"], key=lambda p: p["name"]):
        if p["source"]:
            yield f"{p['name']} {p['version']}", p["license"] or "see below", [f for f in sorted(Path(p["manifest_path"]).parent.iterdir()) if f.is_file() and is_license(f.name)]


def main() -> None:
    parts = [*python_parts(), *rust_parts()]
    texts: dict[str, list[str]] = {WEBVIEW2: ["Microsoft WebView2 SDK"]}
    for name, _, files in parts:
        for f in files:
            texts.setdefault(f.read_text("utf-8", "replace").strip(), []).append(name)
    lines = ["NEVO Uninstaller contains these free parts, made by other people. Their licenses follow below.", ""]
    lines += [f"{name}: {kind}" for name, kind, _ in parts] + ["Microsoft WebView2 SDK: BSD-3-Clause"]
    for text, names in texts.items():
        lines += ["", "=" * 100, ", ".join(dict.fromkeys(names)), "=" * 100, "", text]
    Path(sys.argv[1]).write_text("\n".join(lines) + "\n", "utf-8")
    print(f"{len(parts) + 1} licenses collected, without a text of its own: {', '.join(n for n, _, f in parts if not f) or 'none'}")


if __name__ == "__main__":
    main()
