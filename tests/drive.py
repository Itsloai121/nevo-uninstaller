"""Uses NEVO's window like a person: real mouse presses, real keys, and looking at what is on the page."""

import base64
import ctypes
import json
import os
import socket
import subprocess
import sys
import time
import urllib.request
from ctypes import wintypes as w
from pathlib import Path

import websocket

from area import ROOT

PACKED = Path(os.environ.get("NEVO_APP") or ROOT / "NEVO Uninstaller" / "NEVO Uninstaller.exe")  # NEVO_APP tests another copy
SHOTS = ROOT / "build" / "shots"
KEYS = {"Enter": 13, "Escape": 27, "Tab": 9, " ": 32, "ArrowUp": 38, "ArrowDown": 40, "ArrowLeft": 37, "ArrowRight": 39, "Delete": 46, "Home": 36, "End": 35, "PageDown": 34, "PageUp": 33, "F5": 116, "F10": 121}
CTRL, SHIFT = 2, 8

user = ctypes.WinDLL("user32", use_last_error=True)
user.GetThreadDesktop.restype = w.HANDLE


def desktop() -> str:
    name = ctypes.create_unicode_buffer(256)
    handle = w.HANDLE(user.GetThreadDesktop(ctypes.windll.kernel32.GetCurrentThreadId()))
    user.GetUserObjectInformationW(handle, 2, name, 512, None)
    return name.value


def stay_hidden() -> None:
    """Tests never run on the desktop that someone is looking at."""
    if desktop().lower() == "default":
        sys.exit("Run this through tools/test.py. It must not open windows on your screen.")


def wait(what, check, seconds=15.0):
    end = time.monotonic() + seconds
    while True:
        got = check()
        if got:
            return got
        if time.monotonic() > end:
            raise AssertionError(f"waited {seconds:.0f} s for: {what}")
        time.sleep(0.05)


def windows(pid=None, title=None) -> list[int]:
    found = []

    @ctypes.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)
    def each(h, _):
        owner = w.DWORD()
        user.GetWindowThreadProcessId(w.HWND(h), ctypes.byref(owner))
        text = ctypes.create_unicode_buffer(512)
        user.GetWindowTextW(w.HWND(h), text, 512)
        if user.IsWindowVisible(w.HWND(h)) and (pid is None or owner.value == pid) and (title is None or title in text.value):
            found.append(h)
        return True

    user.EnumWindows(each, 0)
    return found


def parts(window) -> list[tuple[str, int]]:
    """The texts and buttons inside a normal Windows message or file window."""
    found = []

    @ctypes.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)
    def each(h, _):
        text = ctypes.create_unicode_buffer(1024)
        user.SendMessageTimeoutW(w.HWND(h), 0x000D, w.WPARAM(1024), text, 2, 1000, None)
        found.append((text.value.replace("&", ""), h))
        return True

    user.EnumChildWindows(w.HWND(window), each, 0)
    return found


def press(window, name):
    user.PostMessageW(w.HWND(next(h for text, h in parts(window) if text == name)), 0x00F5, 0, 0)


class Nevo:
    def __init__(self, area, case, show=True, source="--source" in sys.argv, program=None):
        self.area, self.case, self.shots = area, case, 0
        with socket.socket() as s:
            s.bind(("127.0.0.1", 0))
            self.port = s.getsockname()[1]
        self.command = [sys.executable, str(ROOT / "app" / "main.py")] if source or not PACKED.exists() else [str(program or PACKED)]
        self.began = time.monotonic()
        self.process = subprocess.Popen(self.command + ["--area", str(area.dir), "--debug-port", str(self.port)])
        self.number = 0
        self.socket = wait("the window's page", self._connect, 30)
        self.send("Runtime.enable")
        self.errors = []
        if show:
            self.until("window.pywebview && here === 'programs' && !document.querySelector('.ghost')", 30)

    # ---------- talking to the page ----------

    def _connect(self):
        if self.process.poll() is not None:
            raise AssertionError(f"NEVO ended with code {self.process.returncode}")
        try:
            tabs = json.load(urllib.request.urlopen(f"http://127.0.0.1:{self.port}/json", timeout=1))
            page = next(t for t in tabs if t["type"] == "page" and "index.html" in t["url"])
            return websocket.create_connection(page["webSocketDebuggerUrl"], suppress_origin=True, timeout=30)
        except (OSError, StopIteration, ValueError):
            return None

    def send(self, method, **params):
        self.number += 1
        mine = self.number
        self.socket.send(json.dumps({"id": mine, "method": method, "params": params}))
        while True:
            answer = json.loads(self.socket.recv())
            if answer.get("method") == "Runtime.exceptionThrown":
                self.errors.append(answer["params"]["exceptionDetails"].get("exception", {}).get("description", "?"))
            if answer.get("id") == mine:
                if "error" in answer:
                    raise AssertionError(f"{method}: {answer['error']}")
                return answer["result"]

    def js(self, code):
        out = self.send("Runtime.evaluate", expression=code, awaitPromise=True, returnByValue=True)
        if "exceptionDetails" in out:
            raise AssertionError(f"{code}\n{out['exceptionDetails'].get('exception', {}).get('description')}")
        return out["result"].get("value")

    def until(self, code, seconds=15.0):
        try:
            return wait(code, lambda: self.js(code), seconds)
        except AssertionError:
            self.shot("stuck")
            raise

    # ---------- what a person does ----------

    FIND = """(text, inside, exact) => {
      const roots = [...document.querySelectorAll('dialog[open],.menu')], root = inside ? document.querySelector(inside) : roots.at(-1) ?? document.body;
      const clean = s => s.replace(/[\\uE000-\\uF8FF]/g, '').replace(/\\s+/g, ' ').trim();
      const all = [...(root?.querySelectorAll('button,input,[role=option],.item,summary,[role=checkbox],[role=switch]') ?? [])].filter(e => e.checkVisibility());
      const label = e => clean(e.getAttribute('aria-label') ?? e.dataset.item ?? e.textContent);
      const row = exact ? null : all.find(e => e.role === 'option' && e.querySelector('.name bdi')?.textContent === text);
      return row ?? all.find(e => label(e) === text) ?? (exact ? null : all.find(e => label(e).startsWith(text)) ?? all.find(e => label(e).includes(text)));
    }"""

    def spot(self, element, name):
        """The middle of an element, after checking that a mouse would really reach it there."""
        for _ in range(60):
            got = self.js(f"""(async () => {{ const e = {element}; if (!e) return null; e.scrollIntoView({{block: 'nearest'}});
              const box = () => {{ const b = e.getBoundingClientRect(); return [b.x + b.width / 2, b.y + b.height / 2]; }};
              const [x, y] = box(); await new Promise(r => setTimeout(r, 40)); const [x2, y2] = box();
              const top = document.elementFromPoint(x2, y2);
              return {{ x: x2, y: y2, calm: Math.abs(x - x2) + Math.abs(y - y2) < .5 && !e.closest('dialog')?.getAnimations().some(a => a.playState !== 'finished'), free: !!top && (e.contains(top) || top.contains(e)), off: !!e.disabled }}; }})()""")
            if got and got["calm"] and got["free"] and not got["off"]:
                return got["x"], got["y"]
            time.sleep(0.1)
        self.shot("stuck")
        raise AssertionError(f"can't reach “{name}”: {got}")

    def mouse(self, x, y, button="left", count=1, keys=0):
        self.send("Input.dispatchMouseEvent", type="mouseMoved", x=x, y=y, modifiers=keys)
        for n in range(1, count + 1):
            for kind in ("mousePressed", "mouseReleased"):
                self.send("Input.dispatchMouseEvent", type=kind, x=x, y=y, button=button, clickCount=n, modifiers=keys)

    def click(self, text, inside=None, exact=False, **how):
        x, y = self.spot(f"({self.FIND})({json.dumps(text)}, {json.dumps(inside)}, {json.dumps(exact)})", text)
        self.mouse(x, y, **how)
        return self

    def click_at(self, selector, **how):
        self.mouse(*self.spot(f"document.querySelector({json.dumps(selector)})", selector), **how)
        return self

    def key(self, key, keys=0):
        code = KEYS.get(key, ord(key.upper()) if len(key) == 1 else 0)
        text = {"Enter": "\r", " ": " "}.get(key, key if len(key) == 1 and not keys & CTRL else "")
        about = {"key": key, "code": f"Key{key.upper()}" if len(key) == 1 and key.isalpha() else {" ": "Space"}.get(key, key), "windowsVirtualKeyCode": code, "modifiers": keys}
        self.send("Input.dispatchKeyEvent", type="keyDown", **about, **({"text": text} if text else {}))
        self.send("Input.dispatchKeyEvent", type="keyUp", **about)
        return self

    def type(self, text):
        self.send("Input.insertText", text=text)
        return self

    # ---------- what a person sees ----------

    def text(self, selector="#stage"):
        return self.js(f"(document.querySelector({json.dumps(selector)})?.innerText ?? '').replace(/[\\uE000-\\uF8FF]/g, '')")

    def rows(self, inside="#stage"):
        return self.js(f"[...document.querySelectorAll({json.dumps(inside + ' [role=option] .name')})].map(e => e.querySelector('bdi').textContent)")

    def items(self):
        """The leftovers or files on the page: what is shown, and whether it is ticked."""
        return self.js("Object.fromEntries([...document.querySelectorAll('#stage .item')].map(e => [e.dataset.item, e.querySelector('.tick').getAttribute('aria-checked') === 'true']))")

    def sees(self, text, selector="body", seconds=15.0):
        self.until(f"(document.querySelector({json.dumps(selector)})?.innerText ?? '').includes({json.dumps(text)})", seconds)
        return self

    def go(self, page):
        self.click(page, inside="#side", exact=False)
        return self

    def shot(self, name=""):
        SHOTS.mkdir(parents=True, exist_ok=True)
        self.shots += 1
        file = SHOTS / f"{self.case}-{self.shots}{'-' + name if name else ''}.png"
        file.write_bytes(base64.b64decode(self.send("Page.captureScreenshot", format="png")["data"]))
        return file

    # ---------- the window itself ----------

    def handle(self):
        # Each test has a desktop of its own, so there is no other NEVO on it.
        return wait("NEVO's window", lambda: next(iter(windows(title="NEVO Uninstaller")), None))

    def close(self, seconds=25):
        """Presses the X of the window and waits until the program has ended."""
        user.PostMessageW(w.HWND(self.handle()), 0x0010, 0, 0)
        try:
            self.process.wait(seconds)
        except subprocess.TimeoutExpired:
            raise AssertionError("NEVO didn't close") from None
        self.socket.close()

    def kill(self):
        """Only ever ends the copy that this test started, with the programs that copy started."""
        if self.process.poll() is None:
            subprocess.run(["taskkill", "/f", "/t", "/pid", str(self.process.pid)], capture_output=True, creationflags=0x08000000)
            self.process.wait(10)
