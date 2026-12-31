"""NEVO's window: starts it, answers what the page asks for, and tells the page what happened."""

import argparse
import json
import os
import queue
import threading
import time
from pathlib import Path
from typing import Any, Callable

import webview

from . import export, native, paths
from .engine import Call, Engine, EngineError
from .hunter import Hunter
from .removal import Removal
from .settings import Settings

VERSION = "1.0.0"
TITLE = "NEVO Uninstaller"
COLOURS = {False: ("#f8f0e6", "#3a261a"), True: ("#1e1510", "#f4e6d6")}
SIZE, SMALLEST = (1200, 760), (920, 600)

# What the page may ask the engine for directly. Everything else has its own function below.
DIRECT = {
    "backups", "restore", "delete-backup", "startup", "startup-switch", "startup-remove", "startup-run", "startup-stop",
    "store", "store-pictures", "store-remove", "junk-delete", "folder-problem", "traces", "clean", "change", "open", "copy", "remove-entry", "stop",
}
BUSY = {"restore": "bringing things back", "junk-delete": "deleting junk", "clean": "cleaning", "store-remove": "uninstalling an app"}


class Page:
    """Sends events to the page. They are gathered for a moment, so a thousand icons don't mean a thousand calls."""

    def __init__(self) -> None:
        self.window: webview.Window | None = None
        self.events: queue.Queue[tuple[str, Any]] = queue.Queue()
        self.open = threading.Event()

    def tell(self, event: str, about: Any = None) -> None:
        self.events.put((event, about))

    def run(self) -> None:
        self.open.wait()
        while True:
            batch = [self.events.get()]
            time.sleep(0.03)
            while not self.events.empty() and len(batch) < 200:
                batch.append(self.events.get())
            try:
                self.window.run_js(f"nevo.on({json.dumps(batch)})")
            except Exception:  # the window is closing, so there is nobody left to tell
                return


class Api:
    """The page can call `call`, and nothing else."""

    def __init__(self, app: "App"):
        self._app = app

    def call(self, what: str, about: dict | None = None) -> dict:
        try:
            return {"data": self._app.answer(str(what), about or {})}
        except (EngineError, ValueError) as error:
            return {"error": str(error)}
        except OSError as error:
            return {"error": error.strerror or str(error)}


class App:
    def __init__(self, area: Path | None, debug_port: int | None):
        self.area, self.debug_port = area, debug_port
        self.data = paths.data(area)
        self.settings = Settings(self.data)
        self.page = Page()
        self.engine = Engine(paths.engine(), area, on_stop=lambda: self.page.tell("engine-stopped"))
        self.removal = Removal(self.engine, self.settings, lambda state: self.page.tell("removal", state))
        self.hunter = Hunter(paths.engine(), self._hunted)
        self.programs: dict[str, dict] = {}
        self.calls: dict[str, Call] = {}
        self.window: webview.Window | None = None
        self.leaving = False
        self.own: dict[str, Callable[[dict], Any]] = {
            "hello": self._hello, "ready": self._ready, "theme": self._theme, "set": self._set, "programs": self._programs, "cancel": self._cancel,
            "uninstall": self._uninstall, "force": self._force, "removal": self._removal, "junk": self._junk, "export": self._export,
            "pick-folder": self._pick_folder, "hunt": self._hunt, "leave": self._leave,
        }

    # ---------- starting and ending ----------

    def run(self) -> None:
        name = json.loads((self.area / "nevo-test-area.json").read_text("utf-8"))["id"] if self.area else "real"
        only = native.OnlyOne(name)
        if not only.first:
            only.call_first()
            return
        webview.settings["SHOW_DEFAULT_MENUS"] = False
        if self.debug_port:
            webview.settings["REMOTE_DEBUGGING_PORT"] = self.debug_port
        self.window = webview.create_window(
            TITLE, paths.page(), js_api=Api(self), width=SIZE[0], height=SIZE[1], min_size=SMALLEST, hidden=True, background_color=COLOURS[False][0], text_select=False
        )
        self.page.window = self.window
        self.window.events.closing += self._closing
        for job in (self.page.run, lambda: only.wait_for_calls(self._come_to_front)):
            threading.Thread(target=job, daemon=True).start()
        webview.start(gui="edgechromium", storage_path=str(self.data / "window"), private_mode=False)
        self.hunter.stop()
        self.engine.close()

    @property
    def handle(self) -> int:
        return self.window.native.Handle.ToInt64()

    def _come_to_front(self) -> None:
        if self.hunter.open:
            self.hunter.stop()
        self.window.show()
        native.to_front(self.handle)

    def _busy_with(self) -> str | None:
        if self.removal.busy:
            return "a removal"
        return next((text for do, text in BUSY.items() if do in self.calls), None)

    def _closing(self) -> bool:
        """Returns False to stay open. The page then asks the user."""
        busy = self._busy_with()
        if busy and not self.leaving:
            self.page.tell("closing", busy)
            return False
        where = native.placement(self.handle)
        if where and where["right"] - where["left"] >= SMALLEST[0] // 2:
            try:
                self.settings.set("window", where)
            except (OSError, ValueError):
                pass
        return True

    def _leave(self, _: dict) -> None:
        self.leaving = True
        self.removal.stop()
        for call in list(self.calls.values()):
            call.cancel()
        threading.Thread(target=lambda: (self.engine.close(), self.window.destroy()), daemon=True).start()

    # ---------- answering the page ----------

    def answer(self, what: str, about: dict) -> Any:
        if what in self.own:
            return self.own[what](about)
        if what in DIRECT:
            return self._engine(what, about)
        raise ValueError(f"NEVO doesn't know '{what}'")

    def _engine(self, do: str, about: dict) -> Any:
        call = self.engine.start(do, about, lambda p: self.page.tell("progress", {"do": do, **p}))
        self.calls[do] = call
        try:
            return call.result()
        finally:
            if self.calls.get(do) is call:
                del self.calls[do]

    def _cancel(self, about: dict) -> None:
        if call := self.calls.get(about["do"]):
            call.cancel()

    def _hello(self, _: dict) -> dict:
        self.page.open.set()
        shown = {k: v for k, v in self.settings.values.items() if k != "window"}
        threading.Thread(target=self._tidy, daemon=True).start()
        return {"version": VERSION, "settings": shown, "damaged": self.settings.damaged}

    def _tidy(self) -> None:
        """Deletes backups that are older than the user wants to keep them."""
        try:
            self.engine.ask("purge", {"days": self.settings["backupDays"]})
        except EngineError:
            pass  # it is tried again at the next start

    def _ready(self, about: dict) -> None:
        """The first picture is drawn, so the window can show itself without a white flash."""
        self._theme(about)
        where = self.settings["window"]
        if where:
            native.place(self.handle, where)
        self.window.show()

    def _theme(self, about: dict) -> None:
        dark = bool(about.get("dark"))
        native.paint_title_bar(self.handle, *COLOURS[dark], dark)

    def _set(self, about: dict) -> None:
        if about["name"] == "window":
            raise ValueError("the window saves its own place")
        self.settings.set(about["name"], about["value"])

    # ---------- programs ----------

    def _programs(self, _: dict) -> list[dict]:
        found = self._engine("programs", {})
        self.programs.update({p["id"]: p for p in found})
        threading.Thread(target=self._details, args=(found,), daemon=True).start()
        return found

    def _details(self, found: list[dict]) -> None:
        """Icons first, then the size of programs that didn't tell Windows how big they are."""
        if old := self.calls.get("details"):
            old.cancel()
        found = sorted(found, key=lambda p: p["kind"] != "program")
        try:
            call = self.calls["details"] = self.engine.start("pictures", {"ids": [p["id"] for p in found]}, lambda p: self.page.tell("picture", p))
            call.result()
            for p in found:
                if self.calls.get("details") is not call:
                    return
                if p["bytes"] is None and p["location"]:
                    p["bytes"] = self.engine.ask("size", {"id": p["id"]})
                    self.page.tell("size", {"id": p["id"], "bytes": p["bytes"]})
        except EngineError:
            pass  # only decoration is missing, and the next refresh tries again

    def _chosen(self, about: dict) -> list[dict]:
        chosen = [self.programs[i] for i in about.get("ids", []) if i in self.programs]
        if not chosen:
            raise ValueError("Pick a program first.")
        return chosen

    def _uninstall(self, about: dict) -> None:
        self.removal.uninstall(self._chosen(about), about["depth"], bool(about.get("quiet")))

    def _force(self, about: dict) -> None:
        if about.get("ids"):
            self.removal.force(self._chosen(about))
            return
        name, folder = about.get("name", "").strip(), about.get("folder", "").strip().strip('"')
        if len(name) < 3 and not folder:
            raise ValueError("Type at least 3 letters of the name, or choose its folder.")
        if folder:
            if not os.path.isdir(folder):
                raise ValueError("This folder doesn't exist.")
        self.removal.force([], name, folder)

    def _removal(self, about: dict) -> None:
        do = {"stop": self.removal.stop, "again": self.removal.again, "as-admin": self.removal.as_admin, "close": self.removal.close}
        if about["do"] == "delete":
            self.removal.delete([int(i) for i in about["items"]])
        elif about["do"] in do:
            do[about["do"]]()

    def _junk(self, _: dict) -> dict:
        s = self.settings
        return self._engine("junk", {"patterns": s["junkPatterns"], "skip": s["junkSkip"], "folders": s["junkFolders"], "leaveRecent": s["junkLeaveRecent"]})

    def _export(self, about: dict) -> str | None:
        form = about["as"]
        if form not in export.FORMATS:
            raise ValueError("NEVO can't save the list like that")
        self.settings.set("exportAs", form)
        kinds = {"txt": "Text (*.txt)", "csv": "Table for Excel (*.csv)", "html": "Web page (*.html)"}
        chosen = self.window.create_file_dialog(webview.FileDialog.SAVE, save_filename=f"Programs on this PC.{form}", file_types=(kinds[form],))
        if not chosen:
            return None
        path = chosen if isinstance(chosen, str) else chosen[0]
        export.write(path, form, [self.programs[i] for i in about["ids"] if i in self.programs])
        return path

    def _pick_folder(self, _: dict) -> str | None:
        chosen = self.window.create_file_dialog(webview.FileDialog.FOLDER)
        return chosen[0] if chosen else None

    # ---------- Hunter mode ----------

    def _hunt(self, _: dict) -> None:
        self.hunter.start(self.settings["hunterSize"])

    def _hunted(self, event: dict) -> None:
        what = event.get("event")
        if what == "ready":
            self.window.hide()
        elif what == "size":
            self.settings.set("hunterSize", event["size"])
            self.page.tell("setting", {"name": "hunterSize", "value": event["size"]})
        elif what in ("back", "caught"):
            self.window.show()
            native.to_front(self.handle)
            if what == "caught":
                self._caught(event)

    def _caught(self, event: dict) -> None:
        try:
            found = self.engine.ask("caught", {"exe": event["exe"]})
        except EngineError as error:
            self.page.tell("problem", str(error))
            return
        if found["program"]:
            self.programs[found["program"]["id"]] = found["program"]
        self.page.tell("caught", {**event, **found})


def main() -> None:
    parser = argparse.ArgumentParser(prog=TITLE)
    parser.add_argument("--area", type=Path, help="work in a closed test area instead of the real PC")
    parser.add_argument("--debug-port", type=int, help="lets a test drive the page, only together with --area")
    given = parser.parse_args()
    if given.debug_port and not given.area:
        parser.error("--debug-port only works together with --area")
    App(given.area.resolve() if given.area else None, given.debug_port).run()
