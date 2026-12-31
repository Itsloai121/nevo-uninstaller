"""Saves the list of programs as text, a table for Excel, or a web page."""

import csv
import html
import io
from datetime import date

COLUMNS = ("Name", "Version", "Maker", "Size", "Installed", "Folder")


def size(count: int | None) -> str:
    if not count:
        return ""
    value, unit = float(count), "B"
    for unit in ("B", "KB", "MB", "GB", "TB"):
        if value < 1000 or unit == "TB":
            break
        value /= 1024
    return f"{value:.0f} {unit}" if value >= 100 or unit in ("B", "KB") else f"{value:.1f} {unit}"


def row(p: dict) -> tuple[str, ...]:
    return (p["name"], p["version"], p["publisher"], size(p["bytes"]), p["installed"], p["location"] or "")


def as_txt(programs: list[dict]) -> str:
    lines = [f"Programs on this PC, {date.today().isoformat()}: {len(programs)}", ""]
    for p in programs:
        name, version, maker, much, when, folder = row(p)
        facts = [f"version {version}" if version else "", maker, much, f"installed {when}" if when else ""]
        lines += [name, "  " + ", ".join(f for f in facts if f)] if any(facts) else [name]
        if folder:
            lines.append(f"  {folder}")
    return "\r\n".join(lines) + "\r\n"


def as_csv(programs: list[dict]) -> str:
    out = io.StringIO()
    writer = csv.writer(out)
    writer.writerow(COLUMNS)
    for p in programs:
        # A cell that starts like a formula would run in Excel, and program names come from anyone.
        writer.writerow([f"'{c}" if c[:1] in tuple("=+-@\t\r") else c for c in row(p)])
    return out.getvalue()


def as_html(programs: list[dict]) -> str:
    cells = lambda tag, values: "".join(f"<{tag}>{html.escape(v)}</{tag}>" for v in values)
    rows = "\n".join(f"<tr>{cells('td', row(p))}</tr>" for p in programs)
    return f"""<!doctype html>
<html lang="en"><meta charset="utf-8"><title>Programs on this PC</title>
<style>body{{font:15px/1.5 "Segoe UI",sans-serif;background:#f8f0e6;color:#3a261a;padding:32px}}h1{{font:600 28px Georgia,serif}}
table{{border-collapse:collapse;background:#fffaf4}}th,td{{text-align:left;padding:8px 14px;border-bottom:1px solid #ead9c4}}</style>
<h1>{len(programs)} programs, {date.today().isoformat()}</h1>
<table><thead><tr>{cells('th', COLUMNS)}</tr></thead><tbody>
{rows}
</tbody></table></html>
"""


FORMATS = {"txt": as_txt, "csv": as_csv, "html": as_html}


def write(path: str, form: str, programs: list[dict]) -> None:
    # Excel only reads Arabic and accents right when the file starts with this mark.
    code = "utf-8-sig" if form in ("csv", "txt") else "utf-8"
    with open(path, "w", encoding=code, newline="") as f:
        f.write(FORMATS[form](programs))
