"""Hunter mode: starts the little target and listens to what it caught."""

import json
import subprocess
import threading
from pathlib import Path
from typing import Callable

from .engine import NO_WINDOW


class Hunter:
    def __init__(self, exe: Path, on_event: Callable[[dict], None]):
        self.exe, self.on_event = exe, on_event
        self.process: subprocess.Popen | None = None

    @property
    def open(self) -> bool:
        return bool(self.process and self.process.poll() is None)

    def start(self, size: str) -> None:
        if self.open:
            return
        self.process = subprocess.Popen(
            [str(self.exe), "hunter", size], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, creationflags=NO_WINDOW
        )
        threading.Thread(target=self._listen, args=(self.process,), daemon=True).start()

    def stop(self) -> None:
        if self.open:
            self.process.stdin.close()

    def _listen(self, process: subprocess.Popen) -> None:
        last = ""
        for line in process.stdout:
            try:
                event = json.loads(line)
            except ValueError:
                continue
            last = event.get("event", "")
            self.on_event(event)
        # NEVO's window is hidden while hunting, so it must come back whatever happens.
        if last not in ("caught", "back"):
            self.on_event({"event": "back"})
