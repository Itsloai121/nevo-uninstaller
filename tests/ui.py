"""One test per feature. Each builds its own pretend PC, uses the real program, and cleans up after itself.

    ui.py <name> [--source]      --source tests the source folder instead of the finished program
"""

import sys
import traceback

from area import Area
from drive import Nevo, stay_hidden
from kit import CASES

def main(name):
    stay_hidden()
    act, marker = CASES[name]
    area, open_windows = Area(**marker), []

    def start(**how):
        open_windows.append(Nevo(area, name, **how))
        return open_windows[-1]

    try:
        act(area, start)
        for n in open_windows:
            if n.process.poll() is None:
                n.js("1")
            assert not n.errors, f"the page reported: {n.errors}"
        print(f"{name}: works")
        return 0
    except Exception as error:
        traceback.print_exc()
        for n in open_windows:
            try:
                if n.process.poll() is None:
                    print("picture:", n.shot("failed"), file=sys.stderr)
            except Exception:
                pass
        print(f"{name}: FAILED: {error}", file=sys.stderr)
        return 1
    finally:
        for n in open_windows:
            n.kill()
        area.clean_up()


if __name__ == "__main__":
    import cases_clean  # noqa: F401  the test files add themselves to CASES
    import cases_main  # noqa: F401
    import cases_more  # noqa: F401
    import cases_window  # noqa: F401

    wanted = [a for a in sys.argv[1:] if not a.startswith("-")]
    if not wanted or wanted[0] not in CASES:
        sys.exit(f"Give the name of a test: {' '.join(sorted(CASES))}")
    sys.exit(main(wanted[0]))
