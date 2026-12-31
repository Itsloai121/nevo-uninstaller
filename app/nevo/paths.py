"""Where NEVO's own files are, installed or straight from the source folder."""

import os
import sys
from pathlib import Path

PACKED = getattr(sys, "frozen", False)
APP = Path(getattr(sys, "_MEIPASS", Path(__file__).resolve().parents[1]))


def page() -> str:
    return (APP / "ui" / "index.html").as_uri()


def engine() -> Path:
    if PACKED:
        return APP / "nevo-engine.exe"
    return APP.parent / "engine" / "target" / "release" / "nevo-engine.exe"


def data(area: Path | None) -> Path:
    """Settings, backups and the window's own cache. A test area has its own, in the folder the engine uses too."""
    return area / "nevo-data" if area else Path(os.environ["LOCALAPPDATA"]) / "NEVO Uninstaller"
