"""The list of tests, and steps that many of them share."""

import subprocess

from area import FAKE, UNINSTALL

CASES = {}


def case(**marker):
    """Registers a test. The marker says how the pretend PC behaves, such as which browser is running."""
    def add(act):
        CASES[act.__name__.removeprefix("test_")] = (act, marker)
        return act
    return add


def same(got, wanted, what=""):
    assert got == wanted, f"{what}: got {got!r}, wanted {wanted!r}"


def uninstall(n, name, depth=None):
    """Picks a program, presses Uninstall, confirms, and waits for the leftovers."""
    n.click(name, inside="#stage")
    n.click("Uninstall", inside=".card", exact=True)
    n.sees(f"Uninstall {name}?", "dialog")
    if depth:
        n.click(depth, inside="dialog", exact=True)
    n.click("Uninstall", inside="dialog .buttons", exact=True)


def leftovers(n, name, depth=None):
    uninstall(n, name, depth)
    n.until("removal.stage === 'leftovers' && !!document.querySelector('#stage .item, #stage .result')", 30)
    return n.items()


def delete(n, how="Delete"):
    n.click(how, inside="#stage .footbar")
    n.click("Delete", inside="dialog .buttons", exact=True)
    n.until("removal.stage === 'done'", 30)


def hold(area, file):
    """Another program that keeps a file open. It lies in the test area like every pretend program."""
    import shutil

    exe = area.dir / "holder.exe"
    shutil.copy(FAKE, exe)
    p = subprocess.Popen([str(exe), "hold", str(file)], stdin=subprocess.PIPE, stdout=subprocess.PIPE, creationflags=0x08000000)
    assert p.stdout.readline().strip() == b"holding"
    return p


__all__ = ["case", "same", "uninstall", "leftovers", "delete", "hold", "UNINSTALL"]
