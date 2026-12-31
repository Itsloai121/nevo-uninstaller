"""Not a test: starts NEVO in a small pretend PC and prints what a line of Python in `sys.argv[1]` finds. For trying things out."""

import sys
import time

from area import Area
from drive import CTRL, SHIFT, Nevo, stay_hidden, user, wait, windows  # noqa: F401

stay_hidden()
area = Area()
for i, name in enumerate(("Ages", "Daily", "Monthly", "Never")):
    area.program(name, size=1000 * (i + 1) ** 3)
n = Nevo(area, "look", show=False)
try:
    exec(sys.argv[1])
finally:
    n.kill()
    area.clean_up()
