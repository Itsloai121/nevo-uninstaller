"""NEVO's settings: one small JSON file. Whatever is damaged or unknown falls back to the starting value."""

import json
import os
import threading
from copy import deepcopy
from pathlib import Path
from typing import Any

START: dict[str, Any] = {
    "theme": "light",
    "depth": "normal",
    "quiet": False,
    "showSystem": False,
    "restorePoint": False,
    "backupDays": 30,
    "sort": {"by": "name", "down": False},
    "exportAs": "txt",
    "hunterSize": "medium",
    "keep": [],
    "junkPatterns": ["*.tmp", "*.temp", "~*.*", "*.bak", "*.old", "*.dmp", "*.gid", "*.chk", "thumbs.db"],
    "junkSkip": [],
    "junkFolders": [],
    "junkLeaveRecent": True,
    "junkToBin": True,
    "window": None,
}
CHOICES = {
    "theme": ("system", "light", "dark"),
    "depth": ("quick", "normal", "deep"),
    "exportAs": ("txt", "csv", "html"),
    "hunterSize": ("small", "medium", "large"),
    "backupDays": (0, 7, 30, 90),
}
SORTS = ("name", "size", "date", "opened")
LONGEST_LIST, LONGEST_TEXT = 1000, 2000


def fits(name: str, value: Any) -> bool:
    """Says whether a value may be saved under this name."""
    if name in CHOICES:
        return any(value == c and type(value) is type(c) for c in CHOICES[name])
    if name == "sort":
        return isinstance(value, dict) and set(value) == {"by", "down"} and value["by"] in SORTS and isinstance(value["down"], bool)
    if name == "window":
        numbers = isinstance(value, dict) and set(value) == {"left", "top", "right", "bottom", "maximized"}
        return value is None or numbers and all(isinstance(value[k], int) for k in value) and value["right"] - value["left"] >= 200
    start = START.get(name)
    if isinstance(start, bool):
        return isinstance(value, bool)
    if isinstance(start, list):
        return isinstance(value, list) and len(value) <= LONGEST_LIST and all(isinstance(v, str) and 0 < len(v) <= LONGEST_TEXT for v in value)
    return False


class Settings:
    def __init__(self, folder: Path):
        self.file = folder / "settings.json"
        self.lock = threading.Lock()
        self.values = deepcopy(START)
        self.damaged = False
        self._load()

    def _load(self) -> None:
        try:
            saved = json.loads(self.file.read_text("utf-8"))
        except FileNotFoundError:
            return
        except (OSError, ValueError):
            saved = None
        if not isinstance(saved, dict):
            self.damaged = True
            self._keep_damaged()
            return
        for name, value in saved.items():
            if fits(name, value):
                self.values[name] = value
            elif name in START:
                self.damaged = True
        if self.damaged:
            self._keep_damaged()

    def _keep_damaged(self) -> None:
        try:
            os.replace(self.file, self.file.with_suffix(".damaged.json"))
        except OSError:
            pass

    def __getitem__(self, name: str) -> Any:
        return self.values[name]

    def set(self, name: str, value: Any) -> None:
        if not fits(name, value):
            raise ValueError(f"{name} can't be set to that")
        with self.lock:
            self.values[name] = value
            self.file.parent.mkdir(parents=True, exist_ok=True)
            # Written next to the old file and swapped, so a crash never leaves half a file.
            new = self.file.with_suffix(".new")
            new.write_text(json.dumps(self.values, indent=2, ensure_ascii=False), "utf-8")
            os.replace(new, self.file)
