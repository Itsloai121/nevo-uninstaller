"""The few Windows calls the window needs: one copy at a time, the title bar's colours, size and place."""

import ctypes
from ctypes import wintypes as w
from typing import Callable

user, kernel, dwm = (ctypes.WinDLL(n, use_last_error=True) for n in ("user32", "kernel32", "dwmapi"))
kernel.CreateMutexW.restype = kernel.CreateEventW.restype = w.HANDLE
kernel.CreateMutexW.argtypes = [ctypes.c_void_p, w.BOOL, w.LPCWSTR]
kernel.CreateEventW.argtypes = [ctypes.c_void_p, w.BOOL, w.BOOL, w.LPCWSTR]
kernel.WaitForSingleObject.argtypes = [w.HANDLE, w.DWORD]
kernel.SetEvent.argtypes = [w.HANDLE]
for f in (user.SetForegroundWindow, user.IsIconic):
    f.argtypes = [w.HWND]
user.ShowWindow.argtypes = [w.HWND, ctypes.c_int]
dwm.DwmSetWindowAttribute.argtypes = [w.HWND, w.DWORD, ctypes.c_void_p, w.DWORD]
ALREADY_EXISTS = 183


class Placement(ctypes.Structure):
    _fields_ = [("length", w.UINT), ("flags", w.UINT), ("show", w.UINT), ("small", w.POINT), ("big", w.POINT), ("normal", w.RECT)]


user.GetWindowPlacement.argtypes = user.SetWindowPlacement.argtypes = [w.HWND, ctypes.POINTER(Placement)]
user.MonitorFromRect.argtypes, user.MonitorFromRect.restype = [ctypes.POINTER(w.RECT), w.DWORD], w.HANDLE


class OnlyOne:
    """The first NEVO keeps a named mark. A second one sees it, asks the first to come to the front, and ends."""

    def __init__(self, name: str):
        self.event = kernel.CreateEventW(None, False, False, f"Local\\NEVO-Uninstaller-Show-{name}")
        self.mark = kernel.CreateMutexW(None, False, f"Local\\NEVO-Uninstaller-{name}")
        self.first = ctypes.get_last_error() != ALREADY_EXISTS

    def call_first(self) -> None:
        user.AllowSetForegroundWindow(w.DWORD(-1))
        kernel.SetEvent(self.event)

    def wait_for_calls(self, come: Callable[[], None]) -> None:
        while kernel.WaitForSingleObject(self.event, 0xFFFFFFFF) == 0:
            come()


def to_front(handle: int) -> None:
    if user.IsIconic(handle):
        user.ShowWindow(handle, 9)
    user.SetForegroundWindow(handle)


def paint_title_bar(handle: int, background: str, text: str, dark: bool) -> None:
    """Windows 11 lets a program choose these colours, so the normal title bar matches the page."""
    colour = lambda c: int(c[5:7] + c[3:5] + c[1:3], 16)
    for number, value in ((20, int(dark)), (35, colour(background)), (36, colour(text)), (34, colour(background))):
        dwm.DwmSetWindowAttribute(handle, number, ctypes.byref(ctypes.c_int(value)), 4)


def placement(handle: int) -> dict | None:
    p = Placement(length=ctypes.sizeof(Placement))
    if not user.GetWindowPlacement(handle, ctypes.byref(p)):
        return None
    r = p.normal
    return {"left": r.left, "top": r.top, "right": r.right, "bottom": r.bottom, "maximized": p.show == 3 or bool(p.show == 2 and p.flags & 2)}


def place(handle: int, saved: dict) -> bool:
    """Puts the window where it was, unless that screen is gone."""
    rect = w.RECT(saved["left"], saved["top"], saved["right"], saved["bottom"])
    if not user.MonitorFromRect(ctypes.byref(rect), 0):
        return False
    p = Placement(length=ctypes.sizeof(Placement), show=3 if saved["maximized"] else 1, normal=rect)
    return bool(user.SetWindowPlacement(handle, ctypes.byref(p)))
