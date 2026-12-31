"""Hunter mode, settings, the window itself, the keyboard, and what happens when something goes wrong."""

import ctypes
import hashlib
import json
import shutil
import subprocess
import sys
import time
from ctypes import wintypes as w

from area import RUN, UNINSTALL
from drive import CTRL, PACKED, SHIFT, Nevo, user, wait, windows
from kit import case, delete, leftovers, same, uninstall

DOWN, MOVE, UP, RIGHT_UP = 0x0201, 0x0200, 0x0202, 0x0205


def rect(window):
    r = w.RECT()
    user.GetWindowRect(w.HWND(window), ctypes.byref(r))
    return r.left, r.top, r.right, r.bottom


def aware():
    """Counts real screen pixels, like NEVO does."""
    ctypes.windll.user32.SetThreadDpiAwarenessContext(ctypes.c_void_p(-4))


def target():
    return wait("the target", lambda: windows(title="NEVO Hunter"))[0]


def hunt(n, window):
    """Presses Hunter mode, then holds the target, drags it over the window and lets go."""
    n.click("Hunter mode", inside="#side")
    t = target()
    wait("NEVO's window hides", lambda: not windows(title="NEVO Uninstaller"))
    left, top, right, bottom = rect(t)
    x, y, x2, y2 = rect(window)
    at = lambda px, py: ((py - top) & 0xFFFF) << 16 | ((px - left) & 0xFFFF)
    middle = at((left + right) // 2, (top + bottom) // 2), at((x + x2) // 2, (y + y2) // 2)
    for message, pressed, where in ((DOWN, 1, middle[0]), (MOVE, 1, middle[1]), (UP, 0, middle[1])):
        user.PostMessageW(w.HWND(t), message, w.WPARAM(pressed), w.LPARAM(where))
        time.sleep(0.15)
    wait("NEVO comes back", lambda: windows(title="NEVO Uninstaller"))
    n.until("!!document.querySelector('dialog[open]')")


def caught_program(area, installed=True, starts=False):
    aware()
    _, home = area.program("Bean Counter")
    exe = home / "Bean.exe"
    if starts:
        area.reg(rf"HKCU\{RUN}", **{"Bean Counter": f'"{exe}" /tray'})
    if not installed:
        import winreg
        winreg.DeleteKey(winreg.HKEY_CURRENT_USER, area.path(rf"HKCU\{UNINSTALL}\Bean Counter"))
    p = subprocess.Popen([str(exe), "window", "Bean window"])
    window = wait("the pretend program's window", lambda: windows(title="Bean window"))[0]
    return p, window


@case()
def test_hunter(area, start):
    p, window = caught_program(area)
    try:
        n = start()
        hunt(n, window)
        n.sees("Bean Counter", "dialog").sees("belongs to an installed program", "dialog").sees("Bean window", "dialog")
        n.shot()
        assert not windows(title="NEVO Hunter"), "the target is gone"
        n.click("Hunt again", inside="dialog")
        left, top, right, bottom = rect(target())
        area_r = w.RECT()
        user.SystemParametersInfoW(0x30, 0, ctypes.byref(area_r), 0)
        assert 0 < area_r.right - right < 80 and 0 < top - area_r.top < 80, "top right corner"
    finally:
        p.kill()


@case()
def test_hunterstop(area, start):
    p, window = caught_program(area)
    try:
        n = start()
        hunt(n, window)
        n.click("Stop it now", inside="dialog").sees("Stop Bean Counter?", "dialog")
        same(p.poll(), None, "it asks first")
        n.click("Stop it", inside="dialog .buttons")
        n.sees("is stopped", "#toasts")
        p.wait(5)
    finally:
        p.kill()


@case()
def test_hunterstart(area, start):
    p, window = caught_program(area, starts=True)
    try:
        n = start()
        hunt(n, window)
        n.click("Don't start it with Windows", inside="dialog").sees("no longer starts with Windows", "#toasts")
        n.click("Show", inside="#toasts")
        n.until("here === 'startup' && !!document.querySelector('.row')")
        same(n.js("document.querySelector('.row [role=switch]').getAttribute('aria-checked')"), "false")
        hunt(n, window)
        assert "Don't start" not in n.text("dialog"), "only shown when it does start with Windows"
    finally:
        p.kill()


@case()
def test_hunteruninstall(area, start):
    p, window = caught_program(area)
    try:
        n = start()
        hunt(n, window)
        n.click("Uninstall", inside="dialog", exact=True).sees("Uninstall Bean Counter?", "dialog").key("Escape")
        n.until("!document.querySelector('dialog')")
        p.kill()
        p.wait(5)
        import winreg
        winreg.DeleteKey(winreg.HKEY_CURRENT_USER, area.path(rf"HKCU\{UNINSTALL}\Bean Counter"))
        p = subprocess.Popen([str(area.files / "Bean Counter" / "Bean.exe"), "window", "Bean window"])
        window = wait("its window again", lambda: windows(title="Bean window"))[0]
        hunt(n, window)
        n.sees("isn't in Windows' list", "dialog").click("Force remove", inside="dialog")
        n.until("removal.stage === 'leftovers'", 30)
        assert str(area.files / "Bean Counter") in n.items(), n.items()
    finally:
        p.kill()


@case()
def test_huntersize(area, start):
    aware()
    n = start()
    n.click("Hunter mode", inside="#side")
    t = target()
    width = lambda: rect(target())[2] - rect(target())[0]
    medium = width()
    # The menu is Windows' own. Its lines are chosen with the keys a person would press.
    user.PostMessageW(w.HWND(t), RIGHT_UP, 0, w.LPARAM(20 << 16 | 20))
    menu = wait("the menu", lambda: user.FindWindowW("#32768", None))
    for key in (0x28, 0x28, 0x28, 0x0D):                      # down, down, down, Enter: Large
        user.PostMessageW(w.HWND(menu), 0x0100, key, 0)
        time.sleep(0.1)
    wait("it grows", lambda: width() > medium * 1.2)
    user.PostMessageW(w.HWND(t), 0x0100, 0x1B, 0)             # Esc goes back
    wait("NEVO comes back", lambda: windows(title="NEVO Uninstaller"))
    n.until("settings.hunterSize === 'large'")
    n.close()
    n = start()
    n.click("Hunter mode", inside="#side")
    assert width() > medium * 1.2, "the size is remembered"
    user.PostMessageW(w.HWND(target()), 0x0010, 0, 0)
    wait("NEVO comes back", lambda: windows(title="NEVO Uninstaller"))


# ---------- the window ----------

@case()
def test_settings(area, start):
    n = start()
    n.go("Settings")
    n.shot()
    same(n.js("[settings.depth, settings.backupDays, settings.quiet, settings.showSystem, settings.restorePoint, settings.junkToBin]"), ["normal", 30, False, False, False, True], "starting settings")
    n.click("Dark", exact=True).click("Deep", exact=True).click("90 days", exact=True).click("Uninstall without questions")
    n.close()
    n = start()
    n.go("Settings")
    same(n.js("[...document.querySelectorAll('.panel [role=radio][aria-checked=true]')].map(b => b.textContent)"), ["Dark", "Deep", "90 days"], "as you left them")
    same(n.js("[...document.querySelectorAll('.panel [role=switch]')].map(b => b.getAttribute('aria-checked'))"), ["true", "false", "false"])
    n.close()
    (area.data / "settings.json").write_text('{"theme": "dark", "depth": "normal"', "utf-8")
    n = start()
    n.sees("settings file was damaged", "#toasts")
    same(n.js("[settings.depth, settings.theme]"), ["normal", "light"], "starting settings")
    n.close()
    (area.data / "settings.json").write_text('{"theme": "pink", "depth": "deep", "backupDays": "30"}', "utf-8")
    n = start()
    same(n.js("[settings.depth, settings.theme, settings.backupDays]"), ["deep", "light", 30], "the good ones stay")


@case()
def test_window(area, start):
    aware()
    n = start()
    h = n.handle()
    user.SetWindowPos(w.HWND(h), None, 140, 90, 1300, 850, 0x0010 | 0x0004)
    wait("the window moves", lambda: rect(h)[:2] == (140, 90))
    before = rect(h)
    n.close()
    n = start()
    wait("same size and place", lambda: rect(n.handle()) == before)
    user.ShowWindow(w.HWND(n.handle()), 3)
    time.sleep(0.5)
    n.close()
    n = start()
    wait("still filling the screen", lambda: user.IsZoomed(w.HWND(n.handle())))
    n.close()
    file = area.data / "settings.json"
    saved = json.loads(file.read_text("utf-8"))
    saved["window"] = {"left": -9000, "top": -9000, "right": -8000, "bottom": -8300, "maximized": False}
    file.write_text(json.dumps(saved), "utf-8")
    n = start()
    left, top, right, bottom = rect(n.handle())
    assert left > -200 and top > -200, f"back on the screen: {rect(n.handle())}"


@case()
def test_twice(area, start):
    n = start()
    first = n.handle()
    user.ShowWindow(w.HWND(first), 6)                          # minimized
    wait("minimized", lambda: user.IsIconic(w.HWND(first)))
    second = subprocess.Popen(n.command + ["--area", str(area.dir)])
    same(second.wait(15), 0, "the second one ends")
    same(windows(title="NEVO Uninstaller"), [first], "one window")
    wait("the open one comes back", lambda: not user.IsIconic(w.HWND(first)))


@case()
def test_downloaded(area, start):
    """Windows marks every file that comes from the internet. A marked NEVO has to open as well."""
    if "--source" in sys.argv or not PACKED.exists():
        return
    copy = area.dir / "Downloads" / "NEVO Uninstaller"
    shutil.copytree(PACKED.parent, copy)
    for file in [f for f in copy.rglob("*") if f.is_file()]:
        with open(f"{file}:Zone.Identifier", "w") as mark:
            mark.write("[ZoneTransfer]\nZoneId=3\n")
    area.program("Alpha")
    n = start(program=copy / PACKED.name)
    n.sees("Alpha", "#stage")


@case()
def test_keyboard(area, start):
    for name in ("Alpha", "Beta", "Gamma"):
        area.program(name, arguments="--cancel")
    n = start()
    active = lambda: n.js("(e => (e.getAttribute('aria-label') ?? e.querySelector?.('.name bdi')?.textContent ?? e.textContent).replace(/[\\uE000-\\uF8FF]/g, '').trim())(document.activeElement)")
    ring = lambda: n.js("getComputedStyle(document.activeElement).outlineStyle !== 'none' || getComputedStyle(document.activeElement.parentElement).outlineStyle !== 'none'")
    same(active(), "Search by name or maker", "the cursor starts in the search box")
    for wanted in ("Name ↑up", "Size", "Date", "Last opened", "Alpha"):
        n.key("Tab")
        same(active(), wanted)
        assert ring(), f"no ring around {wanted}"
    n.key("ArrowDown").key("ArrowDown")
    same(active(), "Gamma")
    n.key("ArrowUp").key(" ")
    same(n.js("list = [...document.querySelectorAll('.row')].map(r => r.getAttribute('aria-selected'))"), ["false", "false", "false"], "Space takes the tick off")
    n.key(" ").key("ArrowUp", SHIFT)
    n.sees("2 programs", ".card")
    n.key("Home").key("Enter").sees("Uninstall Alpha?", "dialog")
    same(active(), "Uninstall", "Enter would confirm")
    n.key("Tab")                                              # stays inside the question
    assert n.js("!!document.activeElement.closest('dialog') || document.activeElement === document.body"), active()
    n.key("Escape")
    n.until("!document.querySelector('dialog')")
    same(active(), "Alpha", "back where it was")
    n.key("Delete").sees("Uninstall Alpha?", "dialog").key("Enter")
    n.until("removal.stage === 'still'", 30)
    same(active(), "Back to programs")
    n.key("Enter")
    n.until("here === 'programs'")
    seen = set()
    for _ in range(40):
        n.key("Tab")
        seen.add(active())
        assert n.js("document.activeElement === document.body") or ring(), f"no ring around {active()}"
    for page in ("Programs", "Store apps", "Starts with Windows", "Clean up", "Undo a removal", "Hunter mode", "Settings", "Refresh", "Save list"):
        assert page in seen, f"{page} can't be reached: {seen}"


@case()
def test_dark(area, start):
    area.program("Bean Counter")
    n = start()
    paper = lambda: n.js("getComputedStyle(document.body).getPropertyValue('--paper').trim()")
    same(paper(), "#f8f0e6", "starts with the light look")
    n.go("Settings").click("Dark", exact=True)
    n.until("document.documentElement.hasAttribute('data-dark')")
    same(paper(), "#1e1510")
    n.shot()
    n.click("Like Windows", exact=True)
    for scheme, colour in (("light", "#f8f0e6"), ("dark", "#1e1510"), ("light", "#f8f0e6")):
        n.send("Emulation.setEmulatedMedia", features=[{"name": "prefers-color-scheme", "value": scheme}])
        wait(f"follows Windows to {scheme}", lambda: paper() == colour)


@case()
def test_names(area, start):
    long = "The Extremely Long Program Name That Never Seems To End And Goes On And On " * 3
    for name, key in (("قهوة عربية", "arabic"), ("Cup ☕ Party 🎉", "emoji"), (long.strip(), "long"), ('<img src=x onerror="document.title=1">', "html")):
        area.program(name, key=key, folder=key, exe=False, publisher="صانع القهوة" if key == "arabic" else "Bean Works")
    area.write(area.roaming / "قهوة عربية" / "ملف.txt", "نص")
    area.reg("HKCU\\Software\\قهوة عربية", لون="بني")
    n = start()
    n.shot()
    same(set(n.rows()), {"قهوة عربية", "Cup ☕ Party 🎉", long.strip(), '<img src=x onerror="document.title=1">'}, "shown as they are")
    same(n.js("document.title"), "NEVO Uninstaller", "a name can't run as a page")
    assert n.js("document.documentElement.scrollWidth <= innerWidth && [...document.querySelectorAll('.row')].every(r => r.scrollWidth <= r.clientWidth + 1)"), "nothing is wider than the window"
    n.type("قهوة")
    same(n.rows(), ["قهوة عربية"])
    items = leftovers(n, "قهوة عربية")
    n.shot()
    same(items[str(area.roaming / "قهوة عربية")], True)
    delete(n)
    assert not (area.roaming / "قهوة عربية").exists() and not area.has("HKCU\\Software\\قهوة عربية")
    n.click("Open Undo").click("قهوة عربية", inside="#stage .scroll").click("Bring back").sees("back where it was", "#toasts")
    same((area.roaming / "قهوة عربية" / "ملف.txt").read_text("utf-8"), "نص")


@case()
def test_big(area, start):
    for i in range(1000):
        area.reg(rf"HKCU\{UNINSTALL}\p{i}", DisplayName=f"Program {i:04}", Publisher=f"Maker {i % 37}", UninstallString=r"C:\Windows\System32\cmd.exe", EstimatedSize=1000 + i, InstallDate="20260101")
    n = start()
    n.go("Settings").go("Programs")
    n.js("window.t0 = performance.now(); programs.load().then(() => requestAnimationFrame(() => requestAnimationFrame(() => { window.took = performance.now() - t0; })))")
    n.until("!!window.took")
    took = n.js("took")
    assert took < 2000, f"reading and drawing took {took:.0f} ms"
    same(n.js("document.querySelectorAll('.row').length"), 1000)
    typing = n.js("""(async () => { const i = programs.search.input, out = []; for (const text of ['p', 'pr', 'program 09', 'program 099', '']) { const t = performance.now(); i.value = text; i.dispatchEvent(new Event('input')); await new Promise(r => requestAnimationFrame(() => setTimeout(r, 0))); out.push(performance.now() - t); } return Math.max(...out); })()""")
    assert typing < 200, f"a search took {typing:.0f} ms"
    frames = n.js("""(async () => { const el = document.querySelector('.scroll'); let last = performance.now(), worst = 0, count = 0; const end = last + 1500;
      while (last < end) { el.scrollTop += 90; await new Promise(requestAnimationFrame); const now = performance.now(); worst = Math.max(worst, now - last); last = now; count++; } return [count / 1.5, worst]; })()""")
    print(f"list {took:.0f} ms, search {typing:.0f} ms, scrolling {frames[0]:.0f} pictures a second, longest wait {frames[1]:.0f} ms")
    assert frames[0] > 50 and frames[1] < 150, frames


@case()
def test_empty(area, start):
    n = start()
    n.sees("No programs here").sees("look for it by name")
    n.shot()
    n.type("zzz").sees("Nothing found").sees("Show all programs")
    n.go("Store apps").sees("No Store apps")
    n.go("Starts with Windows").sees("Nothing starts with Windows")
    n.go("Undo a removal").sees("Nothing to bring back")
    n.go("Clean up").click("Search", inside="#stage", exact=True).sees("No junk found")
    n.click("Browsers", exact=True).sees("Nothing to clean")
    entry, home = area.program("Neat Tool")
    n.go("Programs").click("Show all programs").key("F5")
    uninstall_clean(n, area, "Neat Tool", home)


def uninstall_clean(n, area, name, home):
    """The pretend uninstaller can't delete itself, so the search is told to keep its folder."""
    n.js(f"set('keep', [{json.dumps(str(home))}])")
    n.until("document.querySelectorAll('.row').length === 1")
    leftovers(n, name)
    n.sees("No leftovers")


@case()
def test_crash(area, start):
    area.program("Bean Counter", arguments="--slow 20000")
    n = start()

    def end(name):
        """Ends a program of this test only: its command line holds this test's own folder."""
        out = subprocess.run(["powershell", "-NoProfile", "-Command", f"Get-CimInstance Win32_Process -Filter \"Name='{name}'\" | Where-Object {{ $_.CommandLine -like '*{area.id}*' }} | ForEach-Object {{ $_.ProcessId }}"], capture_output=True, text=True, creationflags=0x08000000)
        pids = out.stdout.split()
        assert len(pids) == 1, f"this test's own {name}: {pids}"
        subprocess.run(["taskkill", "/f", "/pid", pids[0]], capture_output=True, creationflags=0x08000000)

    end("nevo-engine.exe")
    n.sees("working part stopped", "#toasts").sees("starts again by itself", "#toasts")
    n.key("F5").sees("The list is up to date", "#toasts")
    same(n.rows(), ["Bean Counter"], "it runs again")
    uninstall(n, "Bean Counter")
    n.until("removal.stage === 'uninstalling'")
    time.sleep(0.5)
    end("nevo-engine.exe")
    n.sees("That didn't work").sees("safe in Undo")
    n.shot()
    n.click("Back to programs")
    n.until("here === 'programs' && document.querySelectorAll('.row').length === 1")
    end("uninstall.exe")


@case(locked=True)
def test_adminhelper(area, start):
    entry, home = area.program("Office Mug", hive="HKLM", arguments="--leave data.bin")
    (home / "data.bin").write_text("d")
    area.leftovers("Office Mug")
    area.write("ProgramData/Office Mug/all.txt", "everyone")
    area.reg(r"HKLM\Software\Office Mug", Shared=1)
    n = start()
    items = leftovers(n, "Office Mug")
    everyone = [str(home), str(area.dir / "ProgramData" / "Office Mug"), r"HKLM\Software\Office Mug"]
    assert all(items.get(i) for i in everyone), items
    before = area.files_in("ProgramData"), area.tree("HKLM\\Software")
    delete(n)
    n.sees("3 things belong to everyone on this PC")
    n.shot()
    assert home.exists() and area.has(r"HKLM\Software\Office Mug") and not (area.roaming / "Office Mug").exists(), "the rest went without it"
    n.click("Delete them as administrator")
    n.until("removal.stage === 'done' && !document.querySelector('#stage .stayed')", 30)
    assert not home.exists() and not area.has(r"HKLM\Software\Office Mug")
    admin = list((area.dir / "nevo-admin-data" / "Backups").iterdir())
    same(len(admin), 1, "its backup is in the place only administrators can change")
    n.click("Open Undo")
    n.until("document.querySelectorAll('.row').length === 2")
    for left in (1, 0):
        n.click_at(".row").click("Bring back")
        n.until(f"document.querySelectorAll('.row').length === {left}")
    same((area.files_in("ProgramData"), area.tree("HKLM\\Software")), before, "the helper brings it back too")


@case(locked=True)
def test_planted(area, start):
    """Other programs may try to use the administrator helper for themselves. Here the test plays such a program."""
    refused = helper_job(area, {"do": "delete-backup", "id": "1798484388-12ab34cd"}, fingerprint="0" * 64)
    assert "changed on the way" in refused, refused
    # A backup that wasn't made with administrator rights, planted where every program can write, says that it was.
    planted, target = area.data / "Backups" / "1798484388-12ab34cd", area.files / "Evil" / "evil.txt"
    area.write(planted / "files" / "0", "evil")
    info = {"id": planted.name, "name": "Bean Counter", "kind": "leftovers", "created": int(time.time()), "admin": True}
    area.write(planted / "info.json", json.dumps(info))
    area.write(planted / "journal.jsonl", json.dumps({"step": "move", "n": 0, "from": str(target)}) + "\n")
    answer = helper_job(area, {"do": "restore", "id": planted.name})
    assert "gone" in answer and not target.exists(), answer
    # A folder on the way is swapped for a link into a place that only administrators may change.
    real = area.dir / "nevo-admin-data" / "Backups" / "1798484388-12ab34ce"
    area.write(real / "files" / "0", "from before")
    area.write(real / "info.json", json.dumps({**info, "id": real.name}))
    shared, secret = area.dir / "ProgramData" / "Office Mug", area.files / "Secret"
    area.write(real / "journal.jsonl", json.dumps({"step": "move", "n": 0, "from": str(shared / "all.txt")}) + "\n")
    secret.mkdir()
    subprocess.run(["cmd", "/c", "mklink", "/J", str(shared), str(secret)], check=True, capture_output=True, creationflags=0x08000000)
    answer = helper_job(area, {"do": "restore", "id": real.name})
    assert "link" in answer and not list(secret.iterdir()), answer
    (secret / "all.txt").write_text("keep me")
    answer = helper_job(area, {"do": "remove", "name": "x", "kind": "leftovers", "targets": [[0, {"type": "path", "path": str(shared / "all.txt")}]], "subjects": [], "keep_days": 30})
    assert "link" in answer and (secret / "all.txt").exists(), answer


def helper_job(area, job, fingerprint=None):
    """Starts the helper the way NEVO does, and gives it this job."""
    from area import ROOT
    exe = ROOT / "engine" / "target" / "release" / "nevo-engine.exe"
    text = json.dumps(job)
    k = ctypes.WinDLL("kernel32", use_last_error=True)
    k.CreateNamedPipeW.restype = w.HANDLE
    name = rf"\\.\pipe\nevo-test-{area.id}-{time.monotonic_ns()}"
    pipe = w.HANDLE(k.CreateNamedPipeW(name, 3, 0, 1, 65536, 65536, 0, None))
    helper = subprocess.Popen([str(exe), "helper", name, fingerprint or hashlib.sha256(text.encode()).hexdigest(), "--area", str(area.dir)], creationflags=0x08000000)
    k.ConnectNamedPipe(pipe, None)
    done, answer = w.DWORD(), ctypes.create_string_buffer(65536)
    k.WriteFile(pipe, text.encode() + b"\n", len(text.encode()) + 1, ctypes.byref(done), None)
    k.ReadFile(pipe, answer, 65536, ctypes.byref(done), None)
    k.CloseHandle(pipe)
    helper.wait(10)
    return answer.value.decode("utf-8")
