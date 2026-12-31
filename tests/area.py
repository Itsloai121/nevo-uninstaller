"""Builds a closed test area: a pretend PC inside `.test-area`, with pretend programs that the tests own."""

import json
import os
import secrets
import shutil
import stat
import time
import winreg
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
FAKE = ROOT / "engine" / "target" / "release" / "nevo-fake.exe"
UNINSTALL = r"Software\Microsoft\Windows\CurrentVersion\Uninstall"
RUN = r"Software\Microsoft\Windows\CurrentVersion\Run"
DAY = 86400


class Area:
    def __init__(self, **marker):
        self.id = f"t-{secrets.token_hex(5)}"
        self.dir = ROOT / ".test-area" / self.id
        self.key = rf"Software\NEVO-Test\{self.id}"
        for d in ("Windows/Temp", "Program Files", "Program Files (x86)", "ProgramData", "Users/Public/Desktop", "Users/me/Desktop", "Users/me/Documents"):
            (self.dir / d).mkdir(parents=True)
        for d in (self.roaming, self.local, self.local.parent / "LocalLow", self.temp, self.menu / "Startup", self.dir / "ProgramData/Microsoft/Windows/Start Menu/Programs/Startup"):
            d.mkdir(parents=True, exist_ok=True)
        self.mark(**marker)

    def mark(self, **marker):
        (self.dir / "nevo-test-area.json").write_text(json.dumps({"id": self.id, **marker}), "utf-8")

    roaming = property(lambda self: self.dir / "Users/me/AppData/Roaming")
    local = property(lambda self: self.dir / "Users/me/AppData/Local")
    temp = property(lambda self: self.local / "Temp")
    menu = property(lambda self: self.roaming / "Microsoft/Windows/Start Menu/Programs")
    files = property(lambda self: self.dir / "Program Files")
    data = property(lambda self: self.dir / "nevo-data")

    # ---------- registry, always below this area's own key ----------

    def path(self, key):
        assert key.split("\\")[0] in ("HKCU", "HKLM", "HKLM32"), key
        return rf"{self.key}\{key}"

    def reg(self, key, **values):
        with winreg.CreateKey(winreg.HKEY_CURRENT_USER, self.path(key)) as k:
            for name, value in values.items():
                name = "" if name == "default" else name
                if isinstance(value, int):
                    winreg.SetValueEx(k, name, 0, winreg.REG_DWORD, value)
                elif isinstance(value, bytes):
                    winreg.SetValueEx(k, name, 0, winreg.REG_BINARY, value)
                else:
                    winreg.SetValueEx(k, name, 0, winreg.REG_EXPAND_SZ if "%" in value else winreg.REG_SZ, value)

    def has(self, key):
        try:
            winreg.CloseKey(winreg.OpenKey(winreg.HKEY_CURRENT_USER, self.path(key)))
            return True
        except FileNotFoundError:
            return False

    def value(self, key, name):
        try:
            with winreg.OpenKey(winreg.HKEY_CURRENT_USER, self.path(key)) as k:
                return winreg.QueryValueEx(k, name)[0]
        except FileNotFoundError:
            return None

    def tree(self, key=""):
        """Every key and value below, for comparing before and after."""
        out = {}

        def walk(path):
            with winreg.OpenKey(winreg.HKEY_CURRENT_USER, path) as k:
                sub, vals, _ = winreg.QueryInfoKey(k)
                out[path] = sorted(winreg.EnumValue(k, i) for i in range(vals)) if vals else []
                names = [winreg.EnumKey(k, i) for i in range(sub)]
            for n in names:
                walk(rf"{path}\{n}")

        try:
            walk(self.path(key) if key else self.key)
        except FileNotFoundError:
            pass
        return out

    # ---------- files ----------

    def write(self, path, text="x", age=0):
        path = self.dir / path
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(text if isinstance(text, bytes) else text.encode())
        if age:
            self.older(path, age)
        return path

    def older(self, path, seconds):
        """Sets created and changed time back, because NEVO looks at both."""
        import ctypes
        from ctypes import wintypes as w

        k = ctypes.WinDLL("kernel32")
        k.CreateFileW.restype = w.HANDLE
        handle = w.HANDLE(k.CreateFileW(str(path), 0x100, 7, None, 3, 0x02000000, None))
        ticks = int((time.time() - seconds + 11644473600) * 10**7)
        t = w.FILETIME(ticks & 0xFFFFFFFF, ticks >> 32)
        assert k.SetFileTime(handle, ctypes.byref(t), ctypes.byref(t), ctypes.byref(t))
        k.CloseHandle(handle)

    def files_in(self, folder):
        folder = self.dir / folder
        return {str(p.relative_to(self.dir)): p.read_bytes() if p.is_file() else None for p in folder.rglob("*")}

    def shortcut(self, path, target, arguments=""):
        """A real .lnk, made by Windows itself."""
        import subprocess

        path = self.dir / path
        path.parent.mkdir(parents=True, exist_ok=True)
        q = lambda s: "'" + str(s).replace("'", "''") + "'"
        script = f"$s=(New-Object -ComObject WScript.Shell).CreateShortcut({q(path)});$s.TargetPath={q(target)};$s.Arguments={q(arguments)};$s.Save()"
        subprocess.run(["powershell", "-NoProfile", "-Command", script], check=True, creationflags=0x08000000)
        return path

    # ---------- pretend programs ----------

    def program(self, name, publisher="Bean Works", key=None, folder=None, hive="HKCU", size=2048, date="20260302", version="1.0", arguments="", exe=True, uninstaller=True, **values):
        """A program with a real uninstaller that removes its own files and its line in the list."""
        key = key or name
        home = self.files / (folder or name)
        home.mkdir(parents=True, exist_ok=True)
        entry = rf"{hive}\{UNINSTALL}\{key}"
        if uninstaller:
            shutil.copy(FAKE, home / "uninstall.exe")
        if exe:
            shutil.copy(FAKE, home / f"{name.split()[0]}.exe")
        (home / "readme.txt").write_text("hello", "utf-8")
        command = f'"{home}\\uninstall.exe" uninstall --key "{self.path(entry)}" {arguments}'.strip()
        self.reg(entry, **{"DisplayName": name, "Publisher": publisher, "InstallLocation": str(home), "UninstallString": command, "DisplayVersion": version, "InstallDate": date, "EstimatedSize": size, **values})
        return entry, home

    def leftovers(self, name, publisher="Bean Works", exe=None):
        """What real programs often leave behind, one of each kind."""
        exe = exe or self.files / name / f"{name.split()[0]}.exe"
        self.write(self.roaming / name / "settings.ini", "colour=brown")
        self.write(self.roaming / name / "deep" / "er" / "state.bin", bytes(range(256)) * 40)
        self.write(self.local / publisher / name / "cache.dat", "c" * 5000)
        self.reg(rf"HKCU\Software\{name}", Theme="dark", Runs=7, Blob=b"\x00\x01\xff", Folder="%APPDATA%\\x")
        self.reg(rf"HKCU\Software\{name}\Recent", default="a file", Two="تقرير")
        self.reg(rf"HKCU\Software\{publisher}\{name}", Key="1")
        self.reg(rf"HKCU\{RUN}", **{name: f'"{exe}" /tray'})

    def outside(self):
        file = self.dir / "outside.jsonl"
        return [json.loads(l) for l in file.read_text("utf-8").splitlines()] if file.exists() else []

    def clean_up(self):
        """Deletes only what this test made: its own folder and its own key."""
        assert self.dir.parent.name == ".test-area" and self.id.startswith("t-")

        def delete(path):
            with winreg.OpenKey(winreg.HKEY_CURRENT_USER, path, 0, winreg.KEY_ALL_ACCESS) as k:
                while winreg.QueryInfoKey(k)[0]:
                    delete(rf"{path}\{winreg.EnumKey(k, 0)}")
            winreg.DeleteKey(winreg.HKEY_CURRENT_USER, path)

        try:
            delete(self.key)
        except FileNotFoundError:
            pass
        try:
            winreg.DeleteKey(winreg.HKEY_CURRENT_USER, r"Software\NEVO-Test")  # works only when it is empty
        except OSError:
            pass

        def writable(act, path, _):
            os.chmod(path, stat.S_IWRITE)
            act(path)

        for _ in range(30):
            try:
                shutil.rmtree(self.dir, onexc=writable)
                break
            except OSError:
                time.sleep(0.3)  # the window's browser part needs a moment to let go
