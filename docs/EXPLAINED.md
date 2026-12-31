# NEVO Uninstaller, explained

**What it does:** it removes programs and then cleans up what they leave behind. Everything it deletes waits in a backup for 30 days, so you can bring it back.

## What happens when you uninstall a program

1. You pick a program and press Uninstall. The page asks how deep to search (`app/ui/programs.js`).
2. The window part writes down the steps and passes each one on (`app/nevo/removal.py`).
3. The engine starts the program's own uninstaller and waits until it and everything it started has ended (`engine/src/run.rs`).
4. The engine looks through folders and the registry, which is Windows' big list of settings, for things that belong to the program (`engine/src/leftovers.rs`).
5. Each find goes through the block list, so nothing of Windows or of another program is shown as deletable (`engine/src/safety.rs`).
6. You see the list with a reason next to each line, and press Delete.
7. The engine moves the ticked things into a backup folder. Undo moves them back (`engine/src/backup.rs`).

## The parts

| Part | Its one job | Like |
|---|---|---|
| `app/ui` | Shows everything and takes your clicks | The counter of a café |
| `app/nevo` | Knows which step comes next, keeps your settings | The waiter |
| `engine` | Finds, moves, deletes and brings back | The kitchen |
| `engine/src/elevate.rs` | Does one job with administrator rights | The manager with the key |
| `tests` | Uses the finished app like a person, on a pretend PC | A guest who checks every dish |

## Want to change something?

| Change | Where |
|---|---|
| Colours | `app/ui/style.css`, line 2 (light) and line 14 (dark) |
| Starting settings, such as 30 days | `app/nevo/settings.py`, line 10 |
| Which names count as junk | `app/nevo/settings.py`, line 21 |
| Folders that are never deleted | `engine/src/safety.rs`, line 17 |
| Where leftovers are searched | `engine/src/leftovers.rs`, line 140 |

After a change, run `tools\build.ps1`. To test one feature: `.venv\Scripts\python.exe tools\test.py undo`. Without a name it runs every test.

## What can break it

| What | What you would see |
|---|---|
| WebView2 is missing (it comes with Windows 11) | The window doesn't open |
| `nevo-engine.exe` is missing, or an antivirus blocks it | "NEVO's working part didn't start" |
| A program hides its things under another name | They aren't found. Deep search finds more, but look before you tick |
| A program is deleted that others need | Undo brings back its leftovers, not what its own uninstaller deleted |

Start NEVO normally, not with "Run as administrator". It asks for those rights by itself, only when a job needs them.
