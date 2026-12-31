<div align="center">

<img src="assets/banner.svg" alt="NEVO Uninstaller: Removes programs completely, with a way back." width="100%">

<br>

**A Windows app that uninstalls programs, shows what they left behind and why, and can bring the deleted leftovers back.**

![Rust and Python](https://img.shields.io/badge/Rust%20%2B%20Python-8A4F1D?style=for-the-badge) ![Platform](https://img.shields.io/badge/platform-Windows%2011-5B7F43?style=for-the-badge) ![Version](https://img.shields.io/badge/version-1.0.0-8A4F1D?style=for-the-badge) ![License](https://img.shields.io/badge/license-MIT-5B7F43?style=for-the-badge)

| 12.8 MB | 30 days | 59 | 0 |
|:---:|:---:|:---:|:---:|
| download, nothing to install | to bring leftovers back | automatic tests pass | internet connections made by its code |

[Introduction](#-part-1--introduction) · [Use it safely](#-part-2--how-to-use-it-and-run-it-safely) · [How it works](#-part-3--deep-dive-how-it-works) · [Security & scope](#-part-4--security-scope--metadata)

<img src="assets/demo.gif" alt="Picking a program called Photo Mixer, pressing Uninstall, looking at its 7 leftovers with a reason for each, and deleting 6 of them" width="85%">

<sub>All pictures here show made-up programs.</sub>

</div>

---

## 💡 Part 1 · Introduction

### The problem

Uninstalled programs often leave settings, caches, shortcuts and startup entries behind. Cleaning them by hand is slow, and deleting the wrong folder can break something else.

### The idea

NEVO runs the program's own uninstaller first. Then it lists what stayed behind, with a **reason** next to every line. Only things that surely belong to the program are ticked. What you delete goes into a backup, so one button brings it back.

<img src="assets/how-it-helps.svg" alt="Three moments: the program's own uninstaller runs, NEVO lists the leftovers with a reason, and undo works for 30 days" width="100%">

| What you get | Why it helps |
|---|---|
| **Leftovers with a reason** | You know why something is on the list before you delete it |
| **Undo a removal** | A wrong click isn't the end: files and registry entries go back where they were |
| **Force remove** | Gets rid of programs whose uninstaller is broken or missing |
| **Many at once** | Tick several programs, and they go one by one |
| **Starts with Windows** | Switch off or remove programs that start by themselves |
| **Clean up** | Clears junk files, and the history of browsers, Windows and Office |
| **Hunter mode** | Drag a target onto any window to see which program it is, then stop or uninstall it |
| **Store apps** | Lists the apps from the Microsoft Store too |

### The goal

> Remove a program completely, without fear of deleting the wrong thing.

<details>
<summary><b>How it compares to Windows' Settings and Bulk Crap Uninstaller</b></summary>

<br>

| | NEVO | Windows' own Settings | Bulk Crap Uninstaller |
|---|:---:|:---:|:---:|
| Looks for leftovers | ✅ | not mentioned | ✅ |
| Tells you how sure it is | a reason per line | – | a rating per line |
| Bring leftovers back | one button, files and registry together | – | Recycle Bin, plus a registry backup if you say yes |
| Several programs at once | ✅ | one at a time | ✅ |
| Program without an uninstaller | ✅ | not mentioned | ✅ by hand |
| Special support for Steam and Windows features | ❌ | not mentioned | ✅ |

<sub>Checked December 2026 from [Microsoft's help page](https://support.microsoft.com/en-us/windows/uninstall-or-remove-apps-and-programs-in-windows-4b55f974-2cc6-2d2b-d092-5905080eaf98), and the [manual](https://github.com/BCUninstaller/Bulk-Crap-Uninstaller/blob/master/doc/BCU_manual.html) and [page](https://github.com/BCUninstaller/Bulk-Crap-Uninstaller) of Bulk Crap Uninstaller. NEVO was inspired by Revo Uninstaller. It has its own name, look and code, and isn't connected to it.</sub>

</details>

<details>
<summary><b>More pictures</b></summary>

<br>

**The list of programs**

<img src="assets/screen-programs.png" alt="A list of programs with their size, and a card that says what will happen when you uninstall one" width="100%">

**Undo a removal**

<img src="assets/screen-undo.png" alt="A backup of Photo Mixer with everything that was deleted, and a Bring back button" width="100%">

**Starts with Windows**

<img src="assets/screen-startup.png" alt="Programs that start with Windows, two of them marked as File is gone" width="100%">

**Clean up**

<img src="assets/screen-clean.png" alt="The page for junk files, with options and lists of names" width="100%">

**Dark look**

<img src="assets/screen-dark.png" alt="The list of programs in the dark look" width="100%">

</details>

---

## 🚀 Part 2 · How to use it and run it safely

### What you need

| Requirement | Why |
|---|---|
| Windows 11, 64-bit | NEVO's window is drawn by WebView2, which is part of Windows 11. Windows 10 wasn't tested |
| Nothing else to *run* it | Python and everything else is inside the folder |
| Rust and Python (built with 1.100 and 3.14) | Only if you want to *build* it yourself |

### Install

1. Download `NEVO-Uninstaller-1.0.0-x64.zip` from the [Releases page](https://github.com/Itsloai121/nevo-uninstaller/releases).
2. Check that it's the real file. Run this in your download folder, and compare the result with the SHA-256 on the Releases page:

```powershell
Get-FileHash .\NEVO-Uninstaller-1.0.0-x64.zip -Algorithm SHA256
```

You should see 64 letters and digits. If even one is different, don't open the file.

3. Right-click the zip, choose **Extract All**, and open **`NEVO Uninstaller.exe`** in the new folder. Keep the files in that folder together.

> [!NOTE]
> Windows may say "Windows protected your PC", because the app isn't signed. If the SHA-256 is right, press **More info**, then **Run anyway**.

### Your first removal

1. **Pick** a program and press **Uninstall**.
2. **Finish its own uninstaller.** NEVO waits, then searches by itself.
3. **Read the list.** Ticked things surely belong to the program. Look at the others before you tick them.
4. **Delete.** Changed your mind? Open **Undo a removal** and press **Bring back**.

### Run it safely

> [!WARNING]
> Undo brings back the **leftovers** that NEVO deleted, not what the program's own uninstaller removed. Save your work from a program first.

- ✅ Try it on an unimportant program first. This is version 1.0, and so far it has only removed test programs.
- ✅ Leave a line unticked when you aren't sure. A leftover does no harm.
- ✅ Two things have **no undo**: cleaning browser, Windows and Office history, and uninstalling a Store app. Junk files go to the Recycle Bin unless you switch that off.
- ✅ Don't use "Run as administrator". NEVO asks when a job needs it.

> [!TIP]
> Program missing, or already half gone? Press **Not in the list?**.

<details>
<summary><b>All the settings</b></summary>

<br>

| Setting | Starts as | What it does |
|---|---|---|
| Light or dark | Light | Can also follow Windows |
| How deep to search | Normal | **Quick**: exact name only. **Normal**: also its maker's folder, services and file types. **Deep**: also things that only might belong to it |
| Uninstall without questions | Off | For programs that can uninstall silently |
| Show system parts and updates | Off | Removing them can break other programs |
| Make a Windows restore point first | Off | Windows asks for administrator rights each time |
| Delete backups after | 30 days | 7, 30 or 90 days, or never |
| Always keep | Empty | Things you told NEVO never to list again |

</details>

<details>
<summary><b>Keys</b></summary>

<br>

| Key | What it does |
|---|---|
| `Ctrl+F` | Search |
| `Ctrl+E` | Save the list of programs as text, CSV or HTML |
| `F5` | Refresh |
| Arrow keys, `Space`, `Enter` | Move through a list, tick, open |
| `Shift+F10` | Open the menu of the chosen line |

</details>

<details>
<summary><b>Something went wrong?</b></summary>

<br>

| What you see | What to do |
|---|---|
| "NEVO's working part didn't start" | An antivirus may have blocked `nevo-engine.exe`, or the files of the folder were separated. Extract the zip again |
| The window doesn't open | Install the [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/) from Microsoft. It normally comes with Windows 11 |
| A file stays because it's in use | NEVO says which program has it open. Close that program and try again |
| Nothing was found, but you know something stayed | Search again with **Deep** |

</details>

<details>
<summary><b>Build it yourself</b></summary>

<br>

Get the code:

```powershell
git clone https://github.com/Itsloai121/nevo-uninstaller.git
```

Go into the folder:

```powershell
cd nevo-uninstaller
```

Make a place for the Python parts:

```powershell
python -m venv .venv
```

Install them there:

```powershell
.venv\Scripts\python.exe -m pip install -r app\requirements.txt
```

Build the app:

```powershell
powershell -ExecutionPolicy Bypass -File tools\build.ps1
```

You should see `Ready:`, followed by the path of the new `NEVO Uninstaller.exe`.

Run every test. This takes a few minutes. The tests only touch a pretend PC that they build themselves, on a hidden desktop, so nothing opens on your screen:

```powershell
.venv\Scripts\python.exe tools\test.py
```

You should see `59 of 59 work` at the end.

</details>

---

## 🔬 Part 3 · Deep-dive: how it works

### The big picture

```mermaid
flowchart TD
    A["You pick a program"] --> B["Its own uninstaller runs"]
    B --> C{"Did it finish?"}
    C -- "no" --> D["NEVO stops, nothing is deleted"]
    C -- "yes" --> E["Search files and registry"]
    E --> F["Block list takes out<br>what must stay"]
    F --> G["You see each leftover<br>with a reason"]
    G --> H["Moved into a backup"]
    H --> I["Undo, or gone after 30 days"]
```

NEVO is two programs: the **window** (Python) takes your clicks, and the **engine** (Rust, a fast language) does the real work.

**1. Finding.** The engine compares names, folders and makers in the places where programs keep things, and in the registry (Windows' big list of settings).

**2. Checking.** A block list protects Windows, shared folders, your documents and other programs. It's asked when the list is made **and again right before each delete**.

**3. Deleting.** Each thing is moved into a backup, and every step is written down *before* it happens. If NEVO is stopped halfway, it still knows what to put back.

**4. Bringing back.** Undo reads those steps from last to first and reverses them.

<details>
<summary><b>How the administrator rights are kept small</b></summary>

<br>

NEVO runs without administrator rights. When a job needs them, Windows asks you, and a second copy of the engine starts for **that one job**.

- The job goes through a private channel with a random name.
- A fingerprint of the job (SHA-256) is fixed before you say yes. A job that was swapped on the way is refused.
- The helper checks the block list again by itself.
- Its backups lie in a folder that only administrators can change, so another program can't plant a fake one.
- With administrator rights, paths that lead through a link are refused.

</details>

<details>
<summary><b>What each file does</b></summary>

<br>

```text
app/
  main.py              starts the app
  nevo/                the window part: steps, settings, export (Python)
  ui/                  the pages you see (HTML, CSS, JavaScript)
engine/src/
  programs.rs          reads the list of installed programs
  run.rs               starts an uninstaller and waits for everything it started
  leftovers.rs         finds what stayed behind, and says why
  safety.rs            the block list
  backup.rs            moves things into a backup and back
  elevate.rs           the administrator helper
  startup.rs           programs that start with Windows
  store.rs             Microsoft Store apps
  clean.rs             junk files and history
  hunter.rs            Hunter mode
  bin/fake.rs          a pretend program, only for the tests
tests/                 59 tests that use the finished app with real clicks and keys
tools/                 build, tests, icon, licenses
docs/                  a longer explanation
```

More detail, and where to change what: [NEVO explained](docs/EXPLAINED.md).

</details>

---

## 🔒 Part 4 · Security, Scope & Metadata

### Security

| Question | Answer |
|---|---|
| **What files does it read or change?** | It reads your program folders and the registry. It deletes only what you ticked. Its settings and backups are in `%LOCALAPPDATA%\NEVO Uninstaller`, and backups made as administrator in `C:\ProgramData\NEVO Uninstaller` |
| **Does it use the internet?** | Its own code makes no connections. "Search the web" and a program's website open in your browser, only when you click. The window uses Microsoft's WebView2, which belongs to Windows and may connect by itself |
| **Does it need special permissions?** | Not to run. For programs installed for all users, Windows asks you for administrator rights each time |
| **Does it store personal data or passwords?** | No account, no tracking. A backup can contain a program's saved data until it expires |

**To remove NEVO:** close it, then delete its folder and the two folders above. That also deletes the backups.

**Found a bug?** Open an [issue](https://github.com/Itsloai121/nevo-uninstaller/issues). **Found a security problem?** Report it privately from the repo's [Security tab](https://github.com/Itsloai121/nevo-uninstaller/security), so it can be fixed before everyone knows about it.

### Scope

| ✅ It does | ❌ It doesn't |
|---|---|
| Remove programs and their leftovers | Watch a new install while it happens |
| Bring deleted leftovers back | Bring back what a program's own uninstaller deleted |
| Clean junk files and history | Remove browser extensions |
| Show programs that start with Windows | Show services and scheduled tasks |

**Known limits:** three things are built but weren't tested, because they change a real PC: removing a program installed for all users, making a restore point, and uninstalling a Store app. The app is in English only and doesn't update itself.

### Metadata

| | |
|---|---|
| **Version** | 1.0.0 |
| **Status** | First version, new |
| **Language** | Rust (engine), Python and JavaScript (window) |
| **Tested on** | Windows 11 Home, 64-bit |
| **License** | [MIT](LICENSE). The licenses of the parts inside are in `THIRD-PARTY-LICENSES.txt` in the download |
| **Author** | [Itsloai121](https://github.com/Itsloai121) |

<details>
<summary><b>Changelog</b></summary>

<br>

| Version | What changed |
|---|---|
| **1.0.0** | First version |

</details>

---

<div align="center">

**More from Itsloai121**

[DiskCanopy](https://github.com/Itsloai121/DiskCanopy): see which folders and files use up your disk
<br>
[WinCore](https://github.com/Itsloai121/WinCore): seven small native tools for Windows
<br>
[mythic-pen](https://github.com/Itsloai121/mythic-pen): draw over anything on your Windows screen

</div>
