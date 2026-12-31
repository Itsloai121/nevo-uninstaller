"""Runs tests on hidden desktops, so no window ever shows on the screen or takes the focus.

    .venv\\Scripts\\python.exe tools\\test.py                 every test, 3 at once
    .venv\\Scripts\\python.exe tools\\test.py undo delete     only these
    --source tests the source folder instead of the finished app
"""

import ctypes
import os
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor
from ctypes import wintypes as w
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
LOGS = ROOT / "build" / "test-logs"
LIMIT = 180  # seconds for one test
kernel = ctypes.WinDLL("kernel32", use_last_error=True)
user = ctypes.WinDLL("user32", use_last_error=True)


class Startup(ctypes.Structure):
    _fields_ = [("cb", w.DWORD), ("reserved", w.LPWSTR), ("desktop", w.LPWSTR), ("title", w.LPWSTR), ("numbers", w.DWORD * 8), ("show", w.WORD), ("more", w.WORD), ("more2", w.LPVOID), ("handles", w.HANDLE * 3)]


class Process(ctypes.Structure):
    _fields_ = [("process", w.HANDLE), ("thread", w.HANDLE), ("pid", w.DWORD), ("tid", w.DWORD)]


user.CreateDesktopW.restype = w.HANDLE
kernel.CreateJobObjectW.restype = w.HANDLE


def run(case: str, source: bool) -> tuple[str, int, float]:
    """One test on a desktop of its own. What it leaves open is closed when it ends."""
    name, log, began = f"nevo-test-{os.getpid()}-{case}", LOGS / f"{case}.txt", time.monotonic()
    desktop = user.CreateDesktopW(name, None, None, 0, 0x10000000, None)
    if not desktop:
        return case, 1, 0
    job = kernel.CreateJobObjectW(None, None)
    limits = (ctypes.c_byte * 144)()
    ctypes.c_uint32.from_buffer(limits, 16).value = 0x2000                    # everything ends with the job
    kernel.SetInformationJobObject(w.HANDLE(job), 9, limits, 144)
    inner = subprocess.list2cmdline([sys.executable, str(ROOT / "tests" / "ui.py"), case] + (["--source"] if source else []))
    line = ctypes.create_unicode_buffer(f'cmd.exe /d /s /c "{inner} > "{log}" 2>&1"')
    startup, process = Startup(cb=ctypes.sizeof(Startup), desktop=name), Process()
    try:
        if not kernel.CreateProcessW(None, line, None, None, False, 0x08000004, None, str(ROOT), ctypes.byref(startup), ctypes.byref(process)):
            return case, 1, 0
        kernel.AssignProcessToJobObject(w.HANDLE(job), w.HANDLE(process.process))
        kernel.ResumeThread(w.HANDLE(process.thread))
        code = w.DWORD(1)
        if kernel.WaitForSingleObject(w.HANDLE(process.process), LIMIT * 1000) == 0:
            kernel.GetExitCodeProcess(w.HANDLE(process.process), ctypes.byref(code))
        return case, code.value, time.monotonic() - began
    finally:
        kernel.CloseHandle(w.HANDLE(job))
        for handle in (process.thread, process.process):
            kernel.CloseHandle(w.HANDLE(handle))
        user.CloseDesktop(w.HANDLE(desktop))


def main() -> int:
    source = "--source" in sys.argv
    sys.path.insert(0, str(ROOT / "tests"))
    from kit import CASES
    import cases_clean, cases_main, cases_more, cases_window  # noqa: E401, F401  (they fill CASES)

    names = [a for a in sys.argv[1:] if not a.startswith("--")] or list(CASES)
    if unknown := [n for n in names if n not in CASES]:
        sys.exit(f"No test called {', '.join(unknown)}")
    LOGS.mkdir(parents=True, exist_ok=True)
    os.environ["PYTHONUTF8"] = "1"
    failed = 0
    with ThreadPoolExecutor(3) as pool:
        for case, code, seconds in pool.map(lambda n: run(n, source), names):
            print(f"{case}: {'FAILED' if code else 'works'} ({seconds:.0f} s)", flush=True)
            if code:
                failed += 1
                print((LOGS / f"{case}.txt").read_text("utf-8", "replace")[-2500:])
    print(f"{len(names) - failed} of {len(names)} work")
    return bool(failed)


if __name__ == "__main__":
    sys.exit(main())
