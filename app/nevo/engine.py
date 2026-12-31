"""Talks to nevo-engine in lines of JSON. Starts it again if it stops."""

import json
import subprocess
import threading
import time
from pathlib import Path
from typing import Any, Callable

NO_WINDOW = 0x08000000
Progress = Callable[[dict], None]


class EngineError(Exception):
    """Something the engine said no to, in words for the user."""


class EngineStopped(EngineError):
    pass


class Call:
    def __init__(self, engine: "Engine", number: int, progress: Progress | None):
        self.engine, self.number, self.progress = engine, number, progress
        self.done = threading.Event()
        self.data: Any = None
        self.error: EngineError | None = None

    def result(self) -> Any:
        self.done.wait()
        if self.error:
            raise self.error
        return self.data

    def cancel(self) -> None:
        if not self.done.is_set():
            self.engine.start("cancel", {"target": self.number})

    def finish(self, data: Any = None, error: EngineError | None = None) -> None:
        self.data, self.error = data, error
        self.done.set()


class Engine:
    def __init__(self, exe: Path, area: Path | None, on_stop: Callable[[], None] = lambda: None):
        self.command = [str(exe), "serve"] + (["--area", str(area)] if area else [])
        self.on_stop = on_stop
        self.lock = threading.Lock()
        self.calls: dict[int, Call] = {}
        self.number = 0
        self.process: subprocess.Popen | None = None
        self.starts: list[float] = []
        self.closing = False

    def ask(self, do: str, about: dict | None = None, progress: Progress | None = None) -> Any:
        return self.start(do, about, progress).result()

    def start(self, do: str, about: dict | None = None, progress: Progress | None = None) -> Call:
        with self.lock:
            self.number += 1
            call = Call(self, self.number, progress)
            try:
                process = self._running()
                self.calls[call.number] = call
                line = json.dumps({"id": call.number, "do": do, "with": about or {}})
                process.stdin.write(line.encode() + b"\n")
                process.stdin.flush()
            except EngineError as error:
                call.finish(error=error)
            except OSError:
                self.calls.pop(call.number, None)
                call.finish(error=EngineStopped("NEVO's working part stopped. Please try again."))
        return call

    def close(self) -> None:
        """Lets the engine finish the move it is in, then ends it."""
        with self.lock:
            self.closing = True
            process = self.process
        if process and process.poll() is None:
            process.stdin.close()
            try:
                process.wait(20)
            except subprocess.TimeoutExpired:
                process.kill()

    def _running(self) -> subprocess.Popen:
        if self.process and self.process.poll() is None:
            return self.process
        now = time.monotonic()
        self.starts = [t for t in self.starts if now - t < 60] + [now]
        if len(self.starts) > 5:
            raise EngineStopped("NEVO's working part keeps stopping. Close NEVO and open it again.")
        try:
            self.process = subprocess.Popen(
                self.command, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, creationflags=NO_WINDOW
            )
        except OSError as error:
            raise EngineStopped(f"NEVO's working part didn't start: {error.strerror or error}") from error
        threading.Thread(target=self._listen, args=(self.process,), daemon=True).start()
        return self.process

    def _listen(self, process: subprocess.Popen) -> None:
        mine = set()
        for line in process.stdout:
            try:
                answer = json.loads(line)
            except ValueError:
                continue
            call = self.calls.get(answer.get("id"))
            if not call:
                continue
            mine.add(call.number)
            if "progress" in answer:
                if call.progress:
                    call.progress(answer["progress"])
                continue
            with self.lock:
                self.calls.pop(call.number, None)
            call.finish(answer.get("data"), EngineError(answer["error"]) if "error" in answer else None)
        with self.lock:
            # A new engine may already run. Its calls stay.
            lost = list(self.calls.values()) if self.process is process else [c for n, c in self.calls.items() if n in mine]
            for call in lost:
                self.calls.pop(call.number, None)
            closing = self.closing
        for call in lost:
            call.finish(error=EngineStopped("NEVO's working part stopped in the middle of this."))
        if not closing:
            self.on_stop()
