"""The main job: the list, uninstalling, leftovers, deleting and undo."""

import json
import secrets
import time

import winreg
from area import DAY, RUN, UNINSTALL
from drive import CTRL, parts, press, user, wait, windows
from kit import case, delete, hold, leftovers, same, uninstall


@case()
def test_list(area, start):
    picture = r"%SystemRoot%\System32\shell32.dll,13"
    area.program("Zebra Notes", publisher="Stripes", size=1024 * 300, date="20260611", DisplayIcon=picture)
    area.program("Apple Pie", publisher="Oven", size=1024 * 700, date="20260302", hive="HKLM", DisplayIcon=picture)
    area.program("Mill Tool", publisher="Grain", size=1024, hive="HKLM32")
    area.program("Hidden Part", SystemComponent=1)
    area.reg(rf"HKCU\{UNINSTALL}\nameless", UninstallString="x.exe")
    n = start()
    n.shot()
    same(n.rows(), ["Apple Pie", "Mill Tool", "Zebra Notes"], "programs, sorted by name")
    page = n.text()
    for text in ("3 programs, 1.0 GB", "Stripes", "June 2026", "300 MB", "700 MB"):
        assert text in page, f"{text} isn't on the page: {page}"
    n.until("document.querySelectorAll('#stage .row .icon img').length === 2")  # their own icons, and a letter for the one without


@case()
def test_details(area, start):
    _, home = area.program("Zoom Notes", publisher="Stripes", version="6.4", size=1024 * 486, date="20251130", Comments="Made with care")
    area.program("Everyone Tool", hive="HKLM")
    n = start()
    n.sees("Pick a program", ".card")
    n.click("Zoom Notes")
    n.sees("Version 6.4, 486 MB", ".card")
    card = n.text(".card")
    for text in ("Stripes", "30 November 2025", str(home), "Runs its own uninstaller", "Looks for files and settings", "Keeps a backup", "Made with care", "uninstall.exe"):
        assert text in card, f"{text} isn't on the card: {card}"
    assert "everyone" not in card
    n.shot()
    n.click("Everyone Tool")
    n.sees("Installed for everyone on this PC", ".card")


@case()
def test_search(area, start):
    for name, maker in (("Zoom", "Video Inc"), ("Blender", "Dutch Studio"), ("Bloom", "Garden"), ("Café Tool", "Zoo Makers")):
        area.program(name, publisher=maker)
    n = start()
    same(n.js("document.activeElement.placeholder"), "Search by name or maker", "the cursor starts in the search box")
    n.type("zoo")
    same(n.rows(), ["Café Tool", "Zoom"], "name or maker")
    n.sees("2 of 4 programs")
    n.key("Escape")
    same(len(n.rows()), 4, "Esc empties it")
    n.click("Zoom", inside="#stage .scroll").key("f", CTRL)
    n.type("cafe")
    same(n.rows(), ["Café Tool"], "accents don't matter")
    n.click("Empty the search box")
    same(n.js("[document.querySelector('.search input').value, document.querySelectorAll('.row').length]"), ["", 4], "the cross empties it too")


@case()
def test_sort(area, start):
    area.program("A small", size=1000, date="20260505")
    area.program("B big", size=900000, date="20240101")
    area.program("C none", size=0, date="")
    area.program("D middle", size=50000, date="20261001")
    n = start()
    same([r[0] for r in n.rows()], list("ABCD"), "by name")
    n.click("Name")
    same([r[0] for r in n.rows()], list("DCBA"), "name again turns it around")
    n.click("Size")
    n.until("document.querySelector('[data-sort=size]').getAttribute('aria-pressed') === 'true'")
    wait("C gets its size counted from its folder", lambda: [r[0] for r in n.rows()] == list("BDCA") or [r[0] for r in n.rows()] == list("BDAC"))
    n.click("Date")
    same([r[0] for r in n.rows()], list("DABC"), "newest first, unknown last")
    n.click("Date")
    same([r[0] for r in n.rows()], list("BADC"), "oldest first, unknown still last")
    n.close()
    n = start()
    same([r[0] for r in n.rows()], list("BADC"), "remembered after a restart")


@case()
def test_uninstall(area, start):
    entry, home = area.program("Bean Counter", arguments="--handover --slow 900")
    area.leftovers("Bean Counter")
    area.program("Other Tool")
    n = start()
    uninstall(n, "Bean Counter")
    n.until("removal.stage === 'uninstalling'")
    n.sees("Its own uninstaller is open")
    n.shot()
    time.sleep(0.4)
    same(n.js("removal.stage"), "uninstalling", "it waits for the copy that goes on alone")
    n.until("removal.stage === 'leftovers'", 30)
    assert not area.has(entry), "the uninstaller took the entry away"
    log = (home / "uninstalls.log").read_text()
    assert log.count("uninstall ") == 2, log
    n.shot()
    n.click("Keep everything")
    n.until("here === 'programs'")
    n.until("document.querySelectorAll('.row').length === 1")
    same(n.rows(), ["Other Tool"], "the list is read again")
    assert (area.roaming / "Bean Counter" / "settings.ini").exists(), "keeping everything deletes nothing"
    # Delete on the keyboard and a double-click start it too, and both ask first.
    n.click("Other Tool", inside="#stage .scroll").key("Delete")
    n.sees("Uninstall Other Tool?", "dialog").key("Escape")
    n.until("!document.querySelector('dialog')")
    n.click("Other Tool", inside="#stage .scroll", count=2)
    n.sees("Uninstall Other Tool?", "dialog").key("Escape")


@case()
def test_cancelled(area, start):
    entry, home = area.program("Stubborn", arguments="--cancel")
    area.leftovers("Stubborn")
    before = area.files_in("Users"), area.tree()
    n = start()
    uninstall(n, "Stubborn")
    n.until("removal.stage === 'still'", 30)
    n.sees("is still installed").sees("Nothing was looked for and nothing was deleted")
    n.shot()
    same((area.files_in("Users"), area.tree()), before, "nothing changed")
    n.click("Back to programs")
    n.until("here === 'programs'")
    same(n.rows(), ["Stubborn"])


def depth_area(area):
    area.program("Cup Mixer", publisher="Tall Mug", arguments="--leave data.bin", key="CupMixer")
    area.write("Program Files/Cup Mixer/data.bin", "d")
    area.leftovers("Cup Mixer", "Tall Mug")
    area.write("ProgramData/Tall Mug/log.txt", "l")                                      # normal: the maker's folder
    area.reg(r"HKCU\Software\Classes\CupFile\shell\open\command", default=f'"{area.files}\\Cup Mixer\\Cup.exe" "%1"')  # normal: a file type
    area.reg(r"HKLM\SYSTEM\CurrentControlSet\Services\CupService", ImagePath=f'"{area.files}\\Cup Mixer\\service.exe"')
    clsid = r"HKCU\Software\Classes\CLSID\{0B1C2D3E-0000-4000-8000-1234567890AB}"
    area.reg(rf"{clsid}\InprocServer32", default=str(area.files / "Cup Mixer" / "shell.dll"))  # deep: a part in Windows


@case()
def test_depths(area, start):
    found = {}
    depth_area(area)
    n = start()
    n.click("Cup Mixer", inside="#stage").click("Uninstall", inside=".card")
    same(n.js("document.querySelector('dialog [aria-checked=true]').textContent"), "Normal", "starts at Normal")
    n.key("Escape")
    n.until("!document.querySelector('dialog')")
    for depth in ("Quick", "Normal", "Deep"):
        found[depth] = set(leftovers(n, "Cup Mixer", depth))
        n.shot(depth)
        n.click("Keep everything")
        n.until("here === 'programs'")
        area.program("Cup Mixer", publisher="Tall Mug", arguments="--leave data.bin", key="CupMixer")
        n.key("F5")
        n.until("document.querySelectorAll('.row').length === 1")
    covered = lambda path, items: any(path == i or path.startswith(i + "\\") for i in items)
    for less, more in (("Quick", "Normal"), ("Normal", "Deep")):
        missing = [p for p in found[less] if not covered(p, found[more])]
        assert not missing, f"{more} misses what {less} found: {missing}"
        assert len([p for p in found[more] if not covered(p, found[less])]) > 0, f"{more} finds nothing new: {found}"
    has = lambda depth, part: any(part in i for i in found[depth])
    assert has("Quick", r"Roaming\Cup Mixer") and not has("Quick", "CupFile") and has("Normal", "CupFile") and has("Normal", "CupService")
    assert not has("Normal", "CLSID") and has("Deep", "CLSID"), found


@case()
def test_reasons(area, start):
    area.program("Bean Counter", key="BeanCounter")
    area.leftovers("Bean Counter")
    area.write(area.roaming / "BeanCounter Backup 2" / "x.txt")      # only looks like it
    area.write(area.roaming / "Bean Counterfeit" / "x.txt")          # another word
    n = start()
    items = leftovers(n, "Bean Counter")
    n.shot()
    page = n.text()
    for text in ("Files and folders", "Registry entries", "has the name of the program", "Starts the program with Windows"):
        assert text in page, f"{text}: {page}"
    lines = n.js("[...document.querySelectorAll('#stage .item')].map(e => [e.dataset.item, e.querySelector('.why').textContent.trim()])")
    assert lines and all(why for _, why in lines), "every line has a reason"
    folder = str(area.roaming / "Bean Counter")
    same(items[folder], True, "a sure one is ticked")
    unsure = {i: on for i, on in items.items() if "Backup 2" in i}
    assert not any(unsure.values()), f"an unsure one isn't ticked: {unsure}"
    assert not any("Counterfeit" in i for i, on in items.items() if on), items
    assert not any("Other" in i for i in items)


@case()
def test_protected(area, start):
    area.program("Notepad", publisher="Bean Works", key="Notepad")
    area.program("Notepad++", publisher="Don Ho", key="Notepad++")            # looks alike, and stays installed
    area.leftovers("Notepad")
    area.write(area.roaming / "Notepad++" / "config.xml")
    area.reg(r"HKCU\Software\Notepad++", Mine=1)
    area.write("Windows/Notepad/notepad.exe")                                 # a part of Windows with the same name
    area.write("Users/me/Documents/Notepad/thesis.docx", "my work")           # the user's own work
    area.write("Program Files/Common Files/Notepad/shared.dll")
    area.reg(r"HKLM\Software\Microsoft\Notepad", Windows=1)
    area.reg(r"HKCU\Software\Microsoft\Notepad", iWindowPosX=5)
    n = start()
    items = leftovers(n, "Notepad", "Deep")
    n.shot()
    wrong = [i for i in items if any(part in i for part in ("Notepad++", r"\Windows\Notepad", "Documents", "Common Files", r"Microsoft\Notepad"))]
    assert not wrong, f"listed although it must stay: {wrong}"
    assert any(i.endswith(r"Roaming\Notepad") for i in items), items
    n.click("Tick all")
    delete(n)
    for path in ("Windows/Notepad/notepad.exe", "Users/me/Documents/Notepad/thesis.docx", "Program Files/Common Files/Notepad/shared.dll", "Program Files/Notepad++/Notepad++.exe"):
        assert (area.dir / path).exists(), f"{path} is gone"
    assert (area.roaming / "Notepad++" / "config.xml").exists()
    for key in (r"HKLM\Software\Microsoft\Notepad", r"HKCU\Software\Microsoft\Notepad", r"HKCU\Software\Notepad++", rf"HKCU\{UNINSTALL}\Notepad++"):
        assert area.has(key), f"{key} is gone"


@case()
def test_delete(area, start):
    area.program("Bean Counter")
    area.leftovers("Bean Counter")
    area.write(area.roaming / "Bean Counter 2024" / "old.txt")
    n = start()
    items = leftovers(n, "Bean Counter")
    keep = str(area.local / "Bean Works" / "Bean Counter")
    keep = next(i for i in items if keep.startswith(i))
    n.click(keep, inside="#stage", exact=True)                                # untick one
    same(n.items()[keep], False)
    ticked = [i for i, on in n.items().items() if on]
    n.click("Delete", inside="#stage .footbar")
    n.sees(f"Delete {len(ticked)} leftovers?", "dialog").sees("30 days", "dialog").key("Escape")
    n.until("!document.querySelector('dialog')")
    assert (area.roaming / "Bean Counter").exists(), "Esc deletes nothing"
    delete(n)
    n.sees("deleted, ")
    n.shot()
    assert f"{len(ticked)} leftovers deleted" in n.text(), n.text()
    assert not (area.roaming / "Bean Counter").exists()
    assert (area.local / "Bean Works" / "Bean Counter" / "cache.dat").exists(), "what wasn't ticked is still there"
    assert not area.has(r"HKCU\Software\Bean Counter")
    assert area.has(rf"HKCU\{RUN}") and area.value(rf"HKCU\{RUN}", "Bean Counter") is None, "only the value goes, not the key around it"


@case()
def test_undo(area, start):
    area.program("Bean Counter")
    area.leftovers("Bean Counter")
    n = start()
    n.click("Bean Counter", inside="#stage").click("Uninstall", inside=".card").click("Uninstall", inside="dialog .buttons")
    n.until("removal.stage === 'leftovers'", 30)
    before = area.files_in("Users"), area.tree("HKCU\\Software")
    n.click("Tick all")
    delete(n)
    assert (area.files_in("Users"), area.tree("HKCU\\Software")) != before
    n.click("Open Undo")
    n.until("here === 'undo' && document.querySelectorAll('.row').length === 1")
    n.click("Bean Counter", inside="#stage .scroll")
    n.sees("Bring back", ".card")
    n.shot()
    n.click("Bring back")
    n.sees("back where it was", "#toasts")
    same(area.files_in("Users"), before[0], "files with their content")
    same(area.tree("HKCU\\Software"), before[1], "keys and values with their content")
    n.sees("Nothing to bring back")


def backup(area, name, days_old, mark):
    created = int(time.time() - days_old * DAY)
    folder = area.data / "Backups" / f"{created}-{secrets.token_hex(4)}"
    (folder / "files").mkdir(parents=True)
    (folder / "files" / "0").write_text(mark)
    (folder / "info.json").write_text(json.dumps({"id": folder.name, "name": name, "kind": "leftovers", "created": created, "admin": False}), "utf-8")
    (folder / "journal.jsonl").write_text(json.dumps({"step": "move", "n": 0, "from": str(area.roaming / name)}) + "\n", "utf-8")
    return folder


@case()
def test_backups(area, start):
    old, fresh, other = backup(area, "Old Tool", 31, "o" * 3000), backup(area, "Fresh Tool", 29, "f" * 2_000_000), backup(area, "Other Tool", 1, "x")
    n = start()
    wait("the old backup is deleted at the start", lambda: not old.exists())
    n.go("Undo a removal")
    n.until("document.querySelectorAll('.row').length === 2")
    same(n.rows(), ["Other Tool", "Fresh Tool"], "newest first")
    n.sees("1.9 MB").sees("deleted after 30 days")
    n.click("Fresh Tool")
    n.sees("Kept until", ".card")
    n.click("Delete this backup").sees("gone for good", "dialog").click("Delete backup", inside="dialog .buttons")
    n.until("document.querySelectorAll('.row').length === 1")
    assert not fresh.exists() and other.exists()


@case()
def test_inuse(area, start):
    area.program("Bean Counter")
    area.leftovers("Bean Counter")
    locked = area.roaming / "Bean Counter" / "deep" / "er" / "state.bin"
    holder = hold(area, locked)
    try:
        n = start()
        leftovers(n, "Bean Counter")
        delete(n)
        n.sees("stayed").sees("state.bin").sees("holder")
        n.shot()
        assert locked.exists() and not (area.roaming / "Bean Counter" / "settings.ini").exists(), "the rest is gone"
        holder.stdin.close()
        holder.wait(10)
        n.click("Try again")
        n.until("removal.stage === 'done' && !document.querySelector('#stage .stayed')")
        assert not (area.roaming / "Bean Counter").exists()
        n.click("Open Undo")
        n.until("document.querySelectorAll('.row').length === 1")   # both tries are in one backup
        n.click("Bean Counter", inside="#stage .scroll").click("Bring back")
        n.sees("back where it was", "#toasts")
        assert locked.read_bytes() == bytes(range(256)) * 40 and (area.roaming / "Bean Counter" / "settings.ini").exists()
    finally:
        holder.kill()


@case()
def test_keep(area, start):
    entry, _ = area.program("Bean Counter")
    area.leftovers("Bean Counter")
    n = start()
    leftovers(n, "Bean Counter")
    folder = str(area.roaming / "Bean Counter")
    n.click(f"More about {folder}", exact=True).click("Always keep this")
    n.until(f"![...document.querySelectorAll('.item')].some(e => e.dataset.item === {json.dumps(folder)})")
    n.click("Keep everything")
    n.until("here === 'programs'")
    area.program("Bean Counter")
    n.close()
    n = start()
    assert folder not in leftovers(n, "Bean Counter"), "never listed again"
    n.go("Settings").sees(folder)
    n.click(f"Remove {folder}", exact=True).sees("Nothing yet")
    n.go("Programs").click("Keep everything")
    area.program("Bean Counter")
    n.until("here === 'programs'").__class__
    n.key("F5")
    n.until("document.querySelectorAll('.row').length === 1")
    assert folder in leftovers(n, "Bean Counter"), "listed again after taking it off"


@case()
def test_closing(area, start):
    area.program("Bean Counter", arguments="--slow 4000")
    area.leftovers("Bean Counter")
    n = start()
    uninstall(n, "Bean Counter")
    n.until("removal.stage === 'uninstalling'")
    user.PostMessageW(n.handle(), 0x0010, 0, 0)
    n.sees("NEVO is still working", "dialog")
    n.shot()
    n.click("Cancel", inside="dialog")
    same(n.process.poll(), None, "Cancel keeps it open")
    n.until("removal.stage === 'leftovers'", 30)
    # Now in the middle of deleting: many files, one by one because one of them is in use.
    folder = area.roaming / "Bean Counter"
    for i in range(1500):
        area.write(folder / f"part{i % 30}" / f"{i}.txt", f"{i}")
    holder = hold(area, folder / "part7" / "7.txt")
    try:
        everything = area.files_in(folder)
        window = n.handle()
        n.click("Delete", inside="#stage .footbar").click("Delete", inside="dialog .buttons", exact=True)
        n.until("removal.stage !== 'leftovers'")
        user.PostMessageW(window, 0x0010, 0, 0)
        asked = wait("a question or the end", lambda: n.js("document.querySelector('dialog[open] h2')?.textContent ?? (removal.stage === 'done' ? 'done' : '')"))
        same(asked, "NEVO is still working", "it asks while it deletes")
        n.click("Close anyway")
        n.process.wait(30)
    finally:
        holder.kill()
    assert not windows(title="NEVO"), "the window is gone"
    n = start()
    n.go("Undo a removal")
    n.until("document.querySelectorAll('.row').length === 1")
    n.click("Bean Counter", inside="#stage .scroll").click("Bring back")
    n.sees("back where it was", "#toasts", 60)
    same(area.files_in(folder), everything, "every file is there again")


@case()
def test_msi(area, start):
    code = "{" + "-".join(secrets.token_hex(b).upper() for b in (4, 2, 2, 2, 6)) + "}"     # belongs to no program
    area.reg(rf"HKCU\{UNINSTALL}\{code}", DisplayName="Repair Me", UninstallString=f"MsiExec.exe /I{code}", WindowsInstaller=1, Publisher="Bean Works")
    n = start()
    n.click("Repair Me")
    n.sees(f"MsiExec.exe /X{code}", ".card")
    assert "/I" not in n.text(".card")
    uninstall(n, "Repair Me")
    # Windows' own installer really starts. Its question shows that this is an uninstall, not a repair.
    box = wait("Windows Installer's question", lambda: windows(title="Windows Installer"), 30)[0]
    question = wait("the text of the question", lambda: "".join(t for t, _ in parts(box)))
    assert "uninstall" in question.lower(), question
    press(box, "No")
    n.until("removal.stage === 'still'", 30)
    assert area.has(rf"HKCU\{UNINSTALL}\{code}")


@case()
def test_refresh(area, start):
    first, _ = area.program("First")
    n = start()
    same(n.rows(), ["First"])
    area.program("Second")
    winreg.DeleteKey(winreg.HKEY_CURRENT_USER, area.path(first))
    time.sleep(0.5)
    same(n.rows(), ["First"], "only read once at the start")
    n.key("F5")
    n.until("document.querySelector('.row .name')?.textContent.startsWith('Second')")
    same(n.rows(), ["Second"])
    area.program("Third")
    n.click("Refresh")
    n.until("document.querySelectorAll('.row').length === 2")
    n.sees("up to date", "#toasts")
