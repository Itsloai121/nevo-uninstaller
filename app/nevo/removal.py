"""One removal from start to end: the programs' own uninstallers, the search for leftovers, and deleting them.

It runs on its own thread and tells the window after each step what to show. The window only draws `state`.
"""

import threading
from typing import Any, Callable

from .engine import Call, Engine, EngineError, EngineStopped
from .settings import Settings


class Removal:
    def __init__(self, engine: Engine, settings: Settings, tell: Callable[[dict], None]):
        self.engine, self.settings, self.tell = engine, settings, tell
        self.state: dict[str, Any] = {"stage": "none"}
        self.lock = threading.Lock()
        self.call: Call | None = None
        self.stopped = False
        self.wish: dict[str, Any] = {}

    @property
    def busy(self) -> bool:
        return self.state["stage"] in ("uninstalling", "searching", "deleting")

    # ---------- what the window can ask for ----------

    def uninstall(self, programs: list[dict], depth: str, quiet: bool) -> None:
        self.wish = {"depth": depth, "quiet": quiet}
        self._begin(self._uninstall, programs)

    def force(self, programs: list[dict], typed: str = "", folder: str | None = None) -> None:
        """Skips the uninstaller and searches as deep as it gets."""
        self.wish = {"depth": "deep", "ids": [p["id"] for p in programs], "typed": typed, "folder": folder or None}
        name = programs[0]["name"] if programs else typed or folder
        self._begin(self._search, name)

    def stop(self) -> None:
        """Stops waiting or searching. What was found so far is shown."""
        self.stopped = True
        if self.call:
            self.call.cancel()

    def delete(self, items: list[int], admin: bool = False) -> None:
        self._begin(self._delete, items, admin)

    def again(self) -> None:
        """Tries the things once more that were in use."""
        left = {s["shown"] for s in self.state.get("stayed", [])}
        self.delete([i["index"] for i in self.state["items"] if i["shown"] in left or any(s.startswith(i["shown"] + "\\") for s in left)])

    def as_admin(self) -> None:
        self.delete(self.state.get("needsAdmin", []), admin=True)

    def close(self) -> None:
        if not self.busy:
            self._show(stage="none")

    # ---------- the steps ----------

    def _begin(self, step: Callable, *arguments: Any) -> None:
        with self.lock:
            if self.busy:
                raise EngineError("NEVO is still busy with another removal.")
            self.stopped = False
            stage = {self._uninstall: "uninstalling", self._search: "searching", self._delete: "deleting"}[step]
            before = self.state if step == self._delete else {}
            self.state = {**before, "stage": stage, "now": ""}
        self.tell(self.state)

        def work() -> None:
            try:
                step(*arguments)
            except EngineError as error:
                self._show(stage="failed", why=str(error))

        threading.Thread(target=work, daemon=True).start()

    def _show(self, **changes: Any) -> None:
        self.state = {**self.state, **changes}
        self.tell(self.state)

    def _ask(self, do: str, about: dict, progress: Callable[[dict], None] | None = None) -> Any:
        self.call = self.engine.start(do, about, progress)
        try:
            return self.call.result()
        finally:
            self.call = None

    def _uninstall(self, programs: list[dict]) -> None:
        steps = [{"id": p["id"], "name": p["name"], "is": "waiting", "why": ""} for p in programs]
        if self.settings["restorePoint"]:
            self._show(programs=steps, now="Making a restore point")
            try:
                self._ask("restore-point", {"id": programs[0]["name"]})
            except EngineError as error:
                self._show(note=str(error))
        for step, program in zip(steps, programs):
            if self.stopped:
                step.update({"is": "stayed", "why": "Not started"})
                continue
            step["is"] = "running"
            self._show(programs=steps, now=program["name"])
            try:
                done = self._ask("uninstall", {"id": program["id"], "quiet": self.wish["quiet"] and program["hasQuiet"]})
                step.update({"is": "gone"} if done["gone"] else {"is": "stayed", "why": "Its uninstaller ended, but the program is still installed"})
            except EngineStopped:
                raise                                      # its uninstaller may still be open, so nobody knows how it ends
            except EngineError as error:
                step.update({"is": "stayed", "why": str(error)})
            self._show(programs=steps)
        gone = [s["id"] for s in steps if s["is"] == "gone"]
        if not gone:
            self._show(stage="still", now="")
            return
        self.wish["ids"] = gone
        self._show(stage="searching", now="")
        self.stopped = False
        self._search(None)

    def _search(self, name: str | None) -> None:
        if name:
            self._show(name=name, forced=True)
        wish = {k: self.wish.get(k) for k in ("ids", "depth", "typed", "folder")}
        wish = {k: v for k, v in wish.items() if v is not None} | {"keep": self.settings["keep"]}
        found = self._ask("scan", wish, lambda p: self._show(now=p["now"]))
        self._show(stage="leftovers", now="", backup=None, **found)

    def _delete(self, items: list[int], admin: bool) -> None:
        names = {i["index"]: i for i in self.state["items"]}
        earlier = self.state.get("removed", [])
        self._show(done=0, of=len(items))
        about = {"scan": self.state["scan"], "items": items, "admin": admin, "keepDays": self.settings["backupDays"], "backup": None if admin else self.state.get("backup")}
        out = self._ask("remove", about, lambda p: self._show(**p))
        removed = earlier + [names[i]["index"] for i in out["removed"] if i in names]
        self._show(
            stage="done", now="", removed=removed, stayed=out["stayed"], needsAdmin=[] if admin else out["needsAdmin"],
            freed=self.state.get("freed", 0) + out["bytes"], backup=self.state.get("backup") or out["backup"], stopped=self.stopped,
        )
