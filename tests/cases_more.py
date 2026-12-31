"""Force remove, many at once, menus, exports, startup programs, Store apps, and the real lists (only read)."""

import csv
import json
import subprocess
import time

import winreg
from area import DAY, RUN, UNINSTALL
from drive import CTRL, SHIFT, parts, press, user, wait, windows
from kit import case, delete, hold, leftovers, same

APPROVED = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved"


@case()
def test_force(area, start):
    entry, home = area.program("Broken Bean", uninstaller=False)
    area.leftovers("Broken Bean")
    n = start()
    n.click("Broken Bean")
    n.sees("Its uninstaller is missing", ".card")
    assert "Broken" in n.js("document.querySelector('.row .tag').textContent")
    n.click("Force remove", inside=".card").sees("Force remove Broken Bean?", "dialog").click("Search", inside="dialog .buttons")
    n.until("removal.stage === 'leftovers'", 30)
    items = n.items()
    for thing in (str(home), str(area.roaming / "Broken Bean"), r"HKCU\Software\Broken Bean", entry):
        same(items.get(thing), True, thing)
    n.shot()
    delete(n)
    assert not home.exists() and not area.has(entry) and not (area.roaming / "Broken Bean").exists()
    n.click("Back to programs")
    n.sees("No programs here")


@case()
def test_forcename(area, start):
    area.write("Program Files/Ghost Mug/ghost.exe", "old")
    area.write(area.roaming / "Ghost Mug" / "a.txt")
    area.reg(r"HKCU\Software\Ghost Mug", a=1)
    area.write(area.roaming / "Ghost Town" / "a.txt")
    n = start()
    n.click("Not in the list?")
    n.sees("isn't in the list", "dialog")
    same(n.js("[...document.querySelectorAll('dialog input')].map(i => i.value)"), ["", ""], "starts empty")
    n.type("G").click("Search", inside="dialog .buttons").sees("at least 3 letters", "dialog")
    n.type("host Mug")
    n.click_at("#force-folder").type(str(area.files / "Ghost Mug"))
    n.shot()
    n.click("Search", inside="dialog .buttons")
    n.until("removal.stage === 'leftovers'", 30)
    items = n.items()
    for thing in (str(area.files / "Ghost Mug"), str(area.roaming / "Ghost Mug"), r"HKCU\Software\Ghost Mug"):
        same(items.get(thing), True, thing)
    assert not any("Ghost Town" in i for i in items), items
    delete(n)
    assert not (area.files / "Ghost Mug").exists() and (area.roaming / "Ghost Town").exists()


@case()
def test_entry(area, start):
    entry, home = area.program("Bean Counter")
    before = area.tree(entry)
    n = start()
    n.click("Bean Counter", inside="#stage", button="right").click("Remove from list only")
    n.sees("The program itself stays", "dialog").click("Remove from list", inside="dialog .buttons")
    n.sees("No programs here")
    assert not area.has(entry) and (home / "Bean.exe").exists()
    n.click("Open Undo", inside="#toasts")
    n.until("document.querySelectorAll('.row').length === 1")
    n.click("Bean Counter", inside="#stage .scroll").click("Bring back").sees("back where it was", "#toasts")
    same(area.tree(entry), before)
    n.go("Programs")
    n.key("F5")
    n.until("document.querySelectorAll('.row').length === 1")


@case()
def test_many(area, start):
    for name in ("Alpha Mug", "Beta Mug", "Delta Mug", "Gamma Mug", "Omega Mug"):
        area.program(name, publisher=f"{name} Makers", arguments="--slow 500" + (" --cancel" if name.startswith("Gamma") else ""))
        area.leftovers(name, f"{name} Makers")
    n = start()
    n.click("Alpha Mug", inside="#stage")
    n.click("Gamma Mug", inside="#stage", keys=CTRL)
    n.sees("2 programs", ".card")
    n.click("Alpha Mug", inside="#stage").click("Gamma Mug", inside="#stage", keys=SHIFT)
    n.sees("4 programs", ".card")
    n.click("Delta Mug", inside="#stage", keys=CTRL)
    n.sees("3 programs", ".card")
    n.shot()
    n.click("Uninstall 3 programs").click("Uninstall", inside="dialog .buttons", exact=True)
    n.until("removal.stage === 'uninstalling'")
    n.until("removal.stage === 'leftovers'", 40)
    page, items = n.text(), n.items()
    assert "Still installed: Gamma Mug" in page, page
    assert str(area.roaming / "Alpha Mug") in items and str(area.roaming / "Beta Mug") in items
    assert not any("Gamma" in i or "Delta" in i or "Omega" in i for i in items), items
    log = [(area.files / f"{x} Mug" / "uninstalls.log").stat().st_mtime for x in ("Alpha", "Beta", "Gamma")]
    assert log == sorted(log) and log[1] - log[0] > 0.4, "one after another"
    delete(n)
    n.shot()
    assert not (area.roaming / "Alpha Mug").exists() and not (area.roaming / "Beta Mug").exists() and (area.roaming / "Gamma Mug").exists()
    n.click("Back to programs")
    n.until("document.querySelectorAll('.row').length === 3")
    same(n.rows(), ["Delta Mug", "Gamma Mug", "Omega Mug"])


@case()
def test_quiet(area, start):
    for name, quiet in (("Talks", False), ("Whisper", True)):
        entry, home = area.program(name)
        if quiet:
            area.reg(entry, QuietUninstallString=f'"{home}\\uninstall.exe" uninstall --silent --key "{area.path(entry)}"')
    n = start()
    n.click("Talks", inside="#stage").click("Uninstall", inside=".card", exact=True)
    assert "Without questions" not in n.text("dialog"), "not offered when the program can't"
    n.key("Escape")
    n.until("!document.querySelector('dialog')")
    n.click("Whisper", inside="#stage").click("Uninstall", inside=".card", exact=True)
    same(n.js("document.querySelector('dialog [role=switch]').getAttribute('aria-checked')"), "false", "starts off")
    n.click("Without questions from the program", inside="dialog").click("Uninstall", inside="dialog .buttons", exact=True)
    n.until("removal.stage === 'leftovers'", 30)
    assert "--silent" in (area.files / "Whisper" / "uninstalls.log").read_text()


@case()
def test_system(area, start):
    area.program("Normal Tool")
    area.program("Hidden Part", SystemComponent=1)
    area.program("Fix 123", ParentKeyName="Normal Tool")
    n = start()
    same(n.rows(), ["Normal Tool"], "starts hidden")
    n.go("Settings").click("Show system parts and updates")
    n.go("Programs")
    n.until("document.querySelectorAll('.row').length === 3")
    same(n.js("[...document.querySelectorAll('.row')].map(r => r.querySelector('.tag')?.textContent ?? '')"), ["Update", "System", ""])
    n.click("Hidden Part", inside="#stage").click("Uninstall", inside=".card", exact=True)
    n.sees("Careful: this is a part of Windows or of another program", "dialog")
    n.shot()
    n.key("Escape")


@case()
def test_menu(area, start):
    entry, home = area.program("Bean Counter", publisher="Bean & Co", URLInfoAbout="https://example.com/bean", HelpLink="https://example.com/help", URLUpdateInfo="file:///C:/Windows/notepad.exe")
    n = start()
    n.click("Bean Counter", inside="#stage", button="right")
    names = n.js("[...document.querySelectorAll('.menu button')].map(b => b.lastChild.textContent)")
    for text in ("Uninstall", "Force remove", "Open its folder", "Open its website", "Open its help page", "Search the web for it", "Show in the registry", "Copy its name"):
        assert text in names, f"{text} isn't in the menu: {names}"
    assert "Look for updates" not in names, "an address that isn't a web page is never offered"
    n.shot()
    n.key("Escape")
    n.until("!document.querySelector('.menu')")
    for number, text in enumerate(("Open its folder", "Open its website", "Open its help page", "Search the web for it", "Show in the registry", "Copy its name"), 1):
        n.click("Bean Counter", inside="#stage .scroll").key("F10", SHIFT)          # by keyboard this time
        n.click(text, inside=".menu")
        n.until("!document.querySelector('.menu')")
        wait(f"{text} arrives", lambda: len(area.outside()) == number)              # NEVO works on several things at once, so the order isn't fixed
    same([(o["what"], o["detail"]) for o in area.outside()], [
        ("folder", str(home)), ("web", "https://example.com/bean"), ("web", "https://example.com/help"), ("web", "https://www.google.com/search?q=Bean%20Counter%20Bean%20%26%20Co"),
        ("registry", rf"Computer\HKEY_CURRENT_USER\{UNINSTALL}\Bean Counter"), ("copy", "Bean Counter")])


@case()
def test_change(area, start):
    entry, home = area.program("Bean Counter")
    area.reg(entry, ModifyPath=f'"{home}\\Bean.exe" --modify all')
    entry, home2 = area.program("Fixed Tool")
    area.reg(entry, ModifyPath=f'"{home2}\\Fixed.exe" --modify', NoModify=1)
    n = start()
    n.click("Fixed Tool", inside="#stage", button="right")
    assert "Change or repair" not in n.text(".menu")
    n.key("Escape")
    n.click("Bean Counter", inside="#stage", button="right").click("Change or repair")
    wait("its installer starts", lambda: area.outside())
    same(area.outside(), [{"what": "change", "detail": f"{home}\\Bean.exe --modify all"}])


@case()
def test_export(area, start):
    area.program("=Sum(1)", key="sum", size=1024 * 5)
    area.program("قهوة Tool", publisher="<b>Bean</b>, Co", key="cafe", version="2.0")
    n = start()

    def save(how, ending):
        n.key("e", CTRL)
        n.sees("Save the list of programs", "dialog")
        if ending == "txt":
            same(n.js("document.querySelector('dialog [aria-checked=true]').textContent"), "Text", "starts with text")
        n.click(how, inside="dialog", exact=True).click("Choose where")
        file = area.dir / f"list.{ending}"
        box = wait("Windows' save window", lambda: windows(title="Save"), 20)[0]
        name = wait("the name field", lambda: next((h for text, h in parts(box) if text.startswith("Programs on this PC")), None))
        user.SendMessageW(name, 0x000C, 0, str(file))
        time.sleep(0.3)
        press(box, "Save")
        n.sees(f"list.{ending}", "#toasts", 20)
        return file

    text = save("Text", "txt").read_text("utf-8-sig")
    assert "قهوة Tool" in text and "=Sum(1)" in text and "version 2.0" in text and "2 programs" not in text.splitlines()[1:], text
    with open(save("Excel table", "csv"), encoding="utf-8-sig", newline="") as f:
        rows = list(csv.reader(f))
    same([r[0] for r in rows], ["Name", "'=Sum(1)", "قهوة Tool"], "a name that looks like a formula can't run in Excel")
    same(rows[2][2], "<b>Bean</b>, Co")
    page = save("Web page", "html").read_text("utf-8")
    assert "&lt;b&gt;Bean" in page and "<b>Bean" not in page and "قهوة Tool" in page


def used(area, exe, days):
    """Windows' own note of when a program was opened: letters moved by 13, and the time at byte 60."""
    turned = "".join(chr((ord(c) - b + 13) % 26 + b) if (b := 97 if c.islower() else 65) and c.isascii() and c.isalpha() else c for c in str(exe))
    ticks = int((time.time() - days * DAY + 11644473600) * 10**7)
    area.reg(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\UserAssist\{X}\Count", **{turned: bytes(60) + ticks.to_bytes(8, "little") + bytes(4)})


@case()
def test_lastused(area, start):
    for name, days in (("Daily", 0.1), ("Monthly", 40), ("Ages", 400), ("Never", None)):
        _, home = area.program(name)
        if days is not None:
            used(area, home / f"{name}.exe", days)
    n = start()
    n.click("Monthly", inside="#stage").sees("40 days ago", ".card")
    n.click("Never", inside="#stage")
    assert "Last opened" not in n.text(".card"), "shown only when Windows knows it"
    n.click("Last opened")
    same(n.rows(), ["Ages", "Monthly", "Daily", "Never"], "longest ago first, unknown last")
    n.sees("opened 13 months ago")
    n.shot()


# ---------- what starts with Windows ----------

def startup_area(area):
    _, home = area.program("Bean Counter")
    exe = home / "Bean.exe"
    area.reg(rf"HKCU\{RUN}", **{"Bean Counter": f'"{exe}" window Starts', "Lost": r'"C:\nowhere\lost.exe"'})
    area.reg(rf"HKLM\{RUN}", **{"For All": f'"{exe}" window All'})
    area.reg(rf"HKCU\{RUN}Once", Once=f'"{exe}" once')
    area.shortcut(area.menu / "Startup" / "Linked.lnk", exe, "window Linked")
    area.reg(rf"HKCU\{APPROVED}\StartupFolder", **{"Linked.lnk": bytes([3] + [0] * 11)})
    return exe


ROWS = "Object.fromEntries([...document.querySelectorAll('.row')].map(r => [r.querySelector('.name bdi').textContent, [r.querySelector('.under').textContent, r.querySelector('[role=switch]')?.getAttribute('aria-checked') ?? null, !!r.querySelector('.tag.bad')]]))"


@case()
def test_startup(area, start):
    startup_area(area)
    n = start()
    n.go("Starts with Windows")
    n.until("document.querySelectorAll('.row').length === 5")
    rows = n.js(ROWS)
    n.shot()
    same({k: v[1:] for k, v in rows.items()}, {"Bean Counter": ["true", False], "For All": ["true", False], "Linked": ["false", False], "Lost": ["true", True], "Once": [None, False]}, "on or off, and gone")
    assert "for everyone" in rows["For All"][0] and "not running" in rows["Bean Counter"][0] and "only once" in rows["Once"][0], rows
    n.click("Linked", inside="#stage .scroll").sees("The Startup folder", ".card")
    n.click("Lost", inside="#stage .scroll").sees("Its program file is gone", ".card")


@case()
def test_startoff(area, start):
    startup_area(area)
    n = start()
    n.go("Starts with Windows")
    n.click("Bean Counter starts with Windows", exact=True)
    n.sees("no longer starts with Windows", "#toasts")
    first = lambda: area.value(rf"HKCU\{APPROVED}\Run", "Bean Counter")[0]
    same(first(), 3, "Windows' own mark for off")
    assert area.value(rf"HKCU\{RUN}", "Bean Counter"), "the entry stays"
    wait("the switch shows it", lambda: n.js(ROWS)["Bean Counter"][1] == "false")
    n.click("Bean Counter", inside="#stage .scroll").click("Switch on", inside=".card")
    n.sees("starts with Windows again", "#toasts")
    same(first(), 2, "and on again")
    n.click("Linked starts with Windows", exact=True)
    wait("the one in the Startup folder too", lambda: area.value(rf"HKCU\{APPROVED}\StartupFolder", "Linked.lnk")[0] == 2)


@case()
def test_startremove(area, start):
    startup_area(area)
    before, link = area.tree(rf"HKCU\{RUN}"), area.menu / "Startup" / "Linked.lnk"
    data = link.read_bytes()
    n = start()
    n.go("Starts with Windows")
    for name in ("Lost", "Linked"):
        n.click(name, inside="#stage .scroll", button="right").click("Remove", inside=".menu", exact=True)
        n.sees("no longer starts", "dialog").click("Remove", inside="dialog .buttons", exact=True)
        n.until(f"![...document.querySelectorAll('.row .name bdi')].some(e => e.textContent === '{name}')")
    assert area.value(rf"HKCU\{RUN}", "Lost") is None and not link.exists()
    n.go("Undo a removal")
    for left in (1, 0):
        n.until(f"document.querySelectorAll('.row').length === {left + 1}")
        n.click_at(".row").click("Bring back")
        n.until(f"document.querySelectorAll('.row').length === {left}")
    same(area.tree(rf"HKCU\{RUN}"), before)
    same(link.read_bytes(), data)


@case()
def test_startrun(area, start):
    startup_area(area)
    n = start()
    n.go("Starts with Windows")
    n.click("Bean Counter", inside="#stage .scroll", button="right")
    assert "Stop it" not in n.text(".menu")
    n.click("Run now", inside=".menu")
    wait("its window opens", lambda: windows(title="Starts"))
    n.until("[...document.querySelectorAll('.row')].some(r => r.textContent.includes('Bean Counter') && /, running/.test(r.textContent))")
    n.click("Bean Counter", inside="#stage .scroll", button="right").click("Stop it", inside=".menu")
    n.sees("Stop Bean Counter?", "dialog")
    assert windows(title="Starts"), "it asks first"
    n.click("Stop it", inside="dialog .buttons")
    wait("its window closes", lambda: not windows(title="Starts"))
    n.until("[...document.querySelectorAll('.row')].every(r => !/, running/.test(r.textContent))")


# ---------- Store apps ----------

@case()
def test_store(area, start):
    app = lambda name, maker, system=False: {"id": f"{name}_1.0_x64__abc", "family": f"{name}_abc", "name": name, "publisher": maker, "version": "1.2.3.4", "installed": 1780000000, "location": str(area.files), "system": system}
    area.write("store.json", json.dumps([app("Doodle", "Ink Inc"), app("Radio", "Waves"), app("Settings Part", "Microsoft", True)]))
    n = start()
    n.go("Store apps")
    n.until("document.querySelectorAll('.row').length === 2")
    same(n.rows(), ["Doodle", "Radio"], "apps of Windows are hidden")
    n.click("Show Windows' own apps")
    n.until("document.querySelectorAll('.row').length === 3")
    n.click("Settings Part", inside="#stage .scroll").sees("can't be removed", ".card")
    assert "Uninstall" not in n.text(".card")
    n.click("Search by name or maker").type("waves")
    same(n.rows(), ["Radio"])
    n.click("Radio", inside="#stage .scroll").sees("Version 1.2.3.4", ".card").sees("May 2026", ".card")
    n.shot()
    n.click("Uninstall", inside=".card").sees("get the app again from the Store", "dialog").click("Uninstall", inside="dialog .buttons")
    n.sees("Radio is gone", "#toasts")
    same(area.outside(), [{"what": "store-remove", "detail": "Radio_1.0_x64__abc"}], "the exact app goes to Windows")
    n.click("Show all apps")
    assert "Radio" not in n.rows()


def powershell(script):
    out = subprocess.run(["powershell", "-NoProfile", "-Command", f"[Console]::OutputEncoding=[Text.Encoding]::UTF8;{script}"], capture_output=True, creationflags=0x08000000, check=True)
    return json.loads(out.stdout.decode("utf-8"))


def engine(*questions):
    """Asks the real engine without a test area. Only questions that read are used here."""
    from area import ROOT

    assert {q["do"] for q in questions} <= {"programs", "store"}
    exe = ROOT / "engine" / "target" / "release" / "nevo-engine.exe"
    lines = "".join(json.dumps({"id": i, **q}) + "\n" for i, q in enumerate(questions))
    out = subprocess.run([str(exe), "serve"], input=lines.encode(), capture_output=True, creationflags=0x08000000, timeout=60)
    return [json.loads(l)["data"] for l in out.stdout.splitlines()]


@case()
def test_storereal(area, start):
    ours = engine({"do": "store"})[0]
    windows_own = powershell("ConvertTo-Json -Compress @(Get-AppxPackage | Where-Object { -not $_.IsFramework -and -not $_.IsResourcePackage } | ForEach-Object { $_.PackageFullName })")
    same(sorted(a["id"] for a in ours), sorted(set(windows_own)), "the same apps as Windows reports")
    assert len(ours) > 5 and all(a["name"] for a in ours)


@case()
def test_programsreal(area, start):
    ours = [p for p in engine({"do": "programs"})[0] if p["kind"] == "program"]
    script = r"""$k='HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*','HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*','HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*'
ConvertTo-Json -Compress @(Get-ItemProperty $k -ErrorAction SilentlyContinue | Where-Object { $_.DisplayName -and $_.SystemComponent -ne 1 -and -not $_.ParentKeyName -and ($_.UninstallString -or $_.QuietUninstallString -or $_.WindowsInstaller -eq 1) -and $_.ReleaseType -notin 'Update','Hotfix','Security Update','Service Pack' } | ForEach-Object { $_.DisplayName.Trim() })"""
    theirs = powershell(script)
    ours_names, theirs = {p["name"] for p in ours}, {t.split("\0")[0].strip() for t in theirs}
    same((ours_names - theirs, theirs - ours_names), (set(), set()), "programs that only one of the lists has")
    assert len(ours) > 5
