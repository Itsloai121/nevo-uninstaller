"""Junk files and traces. Everything lies in the pretend PC, the clipboard and the Recycle Bin too."""

import sqlite3

from area import DAY
from drive import wait
from kit import case, hold, same

OLD = 3 * DAY


def search(n):
    n.go("Clean up")
    n.click("Search", inside="#stage", exact=True)
    n.until("!!document.querySelector('#stage .item, #stage .empty')", 30)
    return n.items()


@case()
def test_junk(area, start):
    junk = [area.write(area.temp / "a.txt", "a" * 3000, OLD), area.write(area.temp / "deep" / "b.log", "b" * 9000, OLD), area.write("Windows/Temp/c.txt", "c", OLD), area.write(area.local / "CrashDumps" / "x.dmp", "d" * 50, OLD),
            area.write(area.local / "Microsoft/Windows/WER/ReportArchive/r1/Report.wer", "r", OLD)]
    good = [area.write(area.roaming / "App" / "keep.tmp", "k", OLD), area.write("Users/me/Documents/essay.bak", "mine", OLD)]
    n = start()
    items = search(n)
    n.shot()
    same(items, {str(p): True for p in junk}, "exactly the junk, all ticked")
    n.sees("5 of 5 files ticked")
    n.click(str(junk[0]), exact=True)
    n.sees("4 of 5 files ticked")
    n.click("Delete 4 files").sees("Recycle Bin", "dialog").click("Delete", inside="dialog .buttons", exact=True)
    n.sees("4 files deleted")
    n.shot()
    same([p.exists() for p in junk], [True, False, False, False, False], "only the ticked ones are gone")
    assert all(p.exists() for p in good)


@case()
def test_junkrecent(area, start):
    fresh, old = area.write(area.temp / "fresh.txt"), area.write(area.temp / "old.txt", "x", OLD)
    n = start()
    same(list(search(n)), [str(old)], "starts on")
    n.click("Back", exact=True).click("Leave files from the last 24 hours alone").click("Search", inside="#stage", exact=True)
    n.until("!!document.querySelector('#stage .item')")
    same(sorted(n.items()), sorted([str(fresh), str(old)]), "switched off")


@case()
def test_junkpatterns(area, start):
    folder = area.dir / "Disk" / "Stuff"
    make = lambda name: area.write(folder / name, "x", OLD)
    bak, xyz, keep, _ = make("a.bak"), make("sub/b.xyz"), make("important.bak"), make("photo.jpg")
    n = start()
    n.go("Clean up")
    same(n.js("settings.junkFolders"), [], "no extra folder at the start")
    n.click("Folders or drives").type(str(area.dir / "Windows")).key("Enter").sees("belongs to Windows", "#toasts")
    n.js("document.activeElement.select()")
    n.type(str(folder)).key("Enter")
    n.until("settings.junkFolders.length === 1")
    n.click("Names that are junk").type("*.xyz").key("Enter")
    n.until("settings.junkPatterns.includes('*.xyz')")
    n.click("Names to always leave alone").type("important*").key("Enter")
    n.until("settings.junkSkip.length === 1")
    n.shot()
    n.click("Search", inside="#stage", exact=True)
    n.until("!!document.querySelector('#stage .item')")
    same(sorted(n.items()), sorted([str(bak), str(xyz)]))
    n.click("Back", exact=True).click("Remove *.bak", exact=True).click("Search", inside="#stage", exact=True)
    n.until("!!document.querySelector('#stage .item')")
    same(list(n.items()), [str(xyz)], "without the pattern that was taken off")
    n.click("Back", exact=True)
    n.close()
    n = start()
    same(n.js("[settings.junkFolders.length, settings.junkPatterns.includes('*.bak'), settings.junkSkip]"), [1, False, ["important*"]], "remembered")
    assert keep.exists()


@case()
def test_junkbin(area, start):
    file = area.write(area.temp / "a.txt", "a", OLD)
    n = start()
    search(n)
    n.click("Delete 1 file").click("Delete", inside="dialog .buttons", exact=True).sees("moved to the Recycle Bin")
    same((area.dir / "RecycleBin" / "a.txt").read_text(), "a", "starts on: it is in the (pretend) Recycle Bin")
    n.click("Done", inside="#stage")
    file = area.write(area.temp / "b.txt", "b", OLD)
    busy = area.write(area.temp / "busy.txt", "z", OLD)
    holder = hold(area, busy)
    try:
        n.click("Move junk to the Recycle Bin").click("Search", inside="#stage", exact=True)
        n.until("!!document.querySelector('#stage .item')")
        n.click("Delete 2 files").sees("deleted for good", "dialog").click("Delete", inside="dialog .buttons", exact=True).sees("1 file deleted").sees("1 file stayed")
        assert not file.exists() and busy.exists() and not (area.dir / "RecycleBin" / "b.txt").exists()
    finally:
        holder.kill()


def firefox(area):
    file = area.roaming / "Mozilla/Firefox/Profiles/abc.default/places.sqlite"
    file.parent.mkdir(parents=True)
    db = sqlite3.connect(file)
    db.executescript("""CREATE TABLE moz_places(id INTEGER PRIMARY KEY, url TEXT, visit_count INTEGER DEFAULT 0, last_visit_date INTEGER);
      CREATE TABLE moz_historyvisits(id INTEGER PRIMARY KEY, place_id INTEGER, visit_date INTEGER);
      CREATE TABLE moz_bookmarks(id INTEGER PRIMARY KEY, fk INTEGER, title TEXT);
      INSERT INTO moz_places VALUES(1,'https://bookmarked.example',4,99),(2,'https://visited.example',2,98);
      INSERT INTO moz_historyvisits VALUES(1,1,5),(2,2,6),(3,2,7);
      INSERT INTO moz_bookmarks VALUES(1,1,'My bookmark');""")
    db.commit()
    db.close()
    area.write(file.parent / "logins.json", "passwords")
    area.write(file.parent / "cookies.sqlite", "c")
    return file


def chrome(area, path=r"Google/Chrome/User Data"):
    home = area.local / path / "Default"
    for name in ("Preferences", "Bookmarks", "Login Data", "History", "History-journal", "Network/Cookies", "Cache/data_1", "Sessions/Tabs_1", "Web Data"):
        area.write(home / name, name * 200)
    return home


@case()
def test_browser(area, start):
    home, places = chrome(area), firefox(area)
    n = start()
    n.go("Clean up").click("Browsers", exact=True)
    n.until("!!document.querySelector('#stage .item')")
    n.shot()
    items = n.items()
    same({i.split("/")[0] for i in items}, {"Chrome", "Firefox"}, "only browsers that are there")
    assert not any(items.values()), "nothing ticked at the start"
    for thing in ("Chrome: History", "Chrome: Cache", "Firefox: History"):
        n.click(thing)
    n.click("Clean 3 things").sees("can't be undone", "dialog").click("Clean", inside="dialog .buttons", exact=True)
    n.sees("3 things cleaned", "#toasts")
    same([(home / x).exists() for x in ("History", "History-journal", "Cache/data_1")], [False] * 3)
    same([(home / x).exists() for x in ("Bookmarks", "Login Data", "Web Data", "Network/Cookies", "Sessions/Tabs_1", "Preferences")], [True] * 6, "bookmarks, passwords and what wasn't ticked")
    db = sqlite3.connect(places)
    same(db.execute("SELECT count(*) FROM moz_historyvisits").fetchone()[0], 0, "no visits")
    same(db.execute("SELECT url FROM moz_places").fetchall(), [("https://bookmarked.example",)], "the bookmark's page stays")
    same(db.execute("SELECT title FROM moz_bookmarks").fetchall(), [("My bookmark",)])
    db.close()
    assert (places.parent / "logins.json").exists() and (places.parent / "cookies.sqlite").exists()


@case(running=["brave.exe"])
def test_browseropen(area, start):
    home, other = chrome(area, "BraveSoftware/Brave-Browser/User Data"), chrome(area)
    n = start()
    n.go("Clean up").click("Browsers", exact=True)
    n.sees("Brave is open")
    n.click("Brave: History").click("Chrome: History").click("Clean 2 things")
    n.sees("Close Brave first", "dialog").sees("Nothing was cleaned", "dialog")
    n.shot()
    assert (home / "History").exists() and (other / "History").exists()
    area.mark()                                            # the browser is closed now, but NEVO read the marker at its start
    n.key("Escape")
    n.close()
    n = start()
    n.go("Clean up").click("Browsers", exact=True).click("Brave: History").click("Clean 1 thing").click("Clean", inside="dialog .buttons", exact=True)
    n.sees("1 thing cleaned", "#toasts")
    assert not (home / "History").exists() and (home / "Bookmarks").exists()


EXPLORER = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer"


@case()
def test_windows(area, start):
    recent = area.roaming / "Microsoft/Windows/Recent"
    area.write(recent / "essay.lnk")
    area.write(recent / "AutomaticDestinations" / "1.automaticDestinations-ms")
    area.reg(rf"{EXPLORER}\RunMRU", a="cmd\\1", b="notepad\\1", MRUList="ab")
    area.reg(rf"{EXPLORER}\TypedPaths", url1="C:\\Secret")
    area.reg(rf"{EXPLORER}\RecentDocs\.txt", **{"0": b"x\0"})
    n = start()
    n.go("Clean up").click("Windows", inside="#stage", exact=True)
    n.until("!!document.querySelector('#stage .item')")
    n.shot()
    items = n.items()
    assert not any(items.values()), "nothing ticked at the start"
    assert {"Windows/recent", "Windows/run", "Windows/typed", "Windows/jumplists", "Windows/clipboard", "Windows/recyclebin"} <= set(items), items
    for thing in ("Windows: Recent files", "Windows: Commands typed in Run", "Windows: What you copied last"):
        n.click(thing)
    n.click("Clean 3 things").click("Clean", inside="dialog .buttons", exact=True).sees("3 things cleaned", "#toasts")
    assert not (recent / "essay.lnk").exists() and area.value(rf"{EXPLORER}\RunMRU", "a") is None and not area.has(rf"{EXPLORER}\RecentDocs\.txt")
    assert area.value(rf"{EXPLORER}\TypedPaths", "url1") == "C:\\Secret" and list((recent / "AutomaticDestinations").iterdir()), "not ticked, so still there"
    same([o["what"] for o in area.outside()], ["clipboard"])


@case()
def test_office(area, start):
    word = r"HKCU\Software\Microsoft\Office\16.0\Word"
    area.reg(rf"{word}\File MRU", **{"Item 1": "[F1]*C:\\essay.docx", "Item 2": "[F1]*C:\\b.docx"})
    area.reg(rf"{word}\User MRU\ADAL_1\File MRU", **{"Item 1": "[F1]*C:\\c.docx"})
    area.reg(rf"{word}\Options", Keep="me")
    area.reg(r"HKCU\Software\Microsoft\Office\16.0\Excel\File MRU", **{"Item 1": "[F1]*C:\\d.xlsx"})
    essay = area.write("Users/me/Documents/essay.docx", "text")
    n = start()
    n.go("Clean up").click("Office", inside="#stage", exact=True)
    n.until("!!document.querySelector('#stage .item')")
    same(n.items(), {"Office/Word": False, "Office/Excel": False}, "only what has entries, nothing ticked")
    n.sees("3 entries")
    n.click("Office: Word").click("Clean 1 thing").click("Clean", inside="dialog .buttons", exact=True).sees("1 thing cleaned", "#toasts")
    assert area.value(rf"{word}\File MRU", "Item 1") is None and area.value(rf"{word}\User MRU\ADAL_1\File MRU", "Item 1") is None
    assert area.value(rf"{word}\Options", "Keep") == "me" and area.value(r"HKCU\Software\Microsoft\Office\16.0\Excel\File MRU", "Item 1") and essay.exists()
    wait("Word is off the page", lambda: list(n.items()) == ["Office/Excel"])
