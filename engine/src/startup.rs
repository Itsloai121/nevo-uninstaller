//! Programs that start with Windows, and the same on/off switch Task Manager uses.

use std::path::PathBuf;

use serde::Serialize;
use winreg::RegValue;
use winreg::enums::REG_BINARY;

use crate::leftovers::Target;
use crate::places::Places;
use crate::programs::program_file;
use crate::reg::{HIVES, Hive, KeyPath, Registry, as_text};
use crate::win;

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_ONCE: &str = r"Software\Microsoft\Windows\CurrentVersion\RunOnce";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub command: String,
    pub exe: Option<PathBuf>,
    pub publisher: String,
    pub description: String,
    /// "you" or "everyone"
    pub who: &'static str,
    /// "registry", "once" or "folder"
    pub source: &'static str,
    pub on: bool,
    pub can_switch: bool,
    pub running: bool,
    pub missing: bool,
    #[serde(skip)]
    pub target: Target,
    #[serde(skip)]
    approved: Option<(KeyPath, String)>,
}

pub fn run_values(reg: &Registry) -> Vec<(KeyPath, String, String)> {
    let mut out = vec![];
    for hive in HIVES {
        for path in [RUN, RUN_ONCE] {
            let key = KeyPath::new(hive, path);
            for (name, value) in reg.values(&key) {
                if let Some(command) = as_text(&value).filter(|c| !c.is_empty() && !name.is_empty()) {
                    out.push((key.clone(), name, command));
                }
            }
        }
    }
    out
}

/// Where Windows notes whether a Run value is switched off.
pub fn approved_keys(hive: Hive) -> Vec<KeyPath> {
    match hive {
        Hive::Machine32 => vec![KeyPath::new(Hive::Machine, format!("{APPROVED}\\Run32"))],
        h => vec![KeyPath::new(h, format!("{APPROVED}\\Run"))],
    }
}

pub fn list(places: &Places, reg: &Registry) -> Vec<Entry> {
    let _com = win::Com::new();
    let mut out = vec![];
    for (key, name, command) in run_values(reg) {
        let once = key.path == RUN_ONCE;
        let approved = (!once).then(|| (approved_keys(key.hive)[0].clone(), name.clone()));
        let who = if key.hive == Hive::User { "you" } else { "everyone" };
        let exe = program_file(&win::expand(&command));
        out.push(entry(reg, Target::Value { key, name: name.clone() }, name, command, exe, who, if once { "once" } else { "registry" }, approved));
    }
    for (folder, hive, who) in [(&places.startup, Hive::User, "you"), (&places.common_startup, Hive::Machine, "everyone")] {
        for e in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let (path, file) = (e.path(), e.file_name().to_string_lossy().to_string());
            if file.eq_ignore_ascii_case("desktop.ini") || path.is_dir() { continue }
            let link = win::shortcut_target(&path);
            let command = link.as_ref().map_or(path.display().to_string(), |(t, a)| format!("{} {a}", t.display()).trim().to_string());
            let exe = Some(link.map_or(path.clone(), |(t, _)| t));
            let name = path.file_stem().map_or(file.clone(), |s| s.to_string_lossy().to_string());
            out.push(entry(reg, Target::Path { path }, name, command, exe, who, "folder", Some((KeyPath::new(hive, format!("{APPROVED}\\StartupFolder")), file))));
        }
    }
    out.sort_by_key(|e| e.name.to_lowercase());
    out
}

#[allow(clippy::too_many_arguments)]
fn entry(reg: &Registry, target: Target, name: String, command: String, exe: Option<PathBuf>, who: &'static str, source: &'static str, approved: Option<(KeyPath, String)>) -> Entry {
    // Windows keeps 12 bytes per entry. An odd first byte means "switched off".
    let off = approved.as_ref().and_then(|(k, n)| reg.open(k).ok()?.get_raw_value(n).ok()).is_some_and(|v| v.bytes.first().is_some_and(|b| b % 2 == 1));
    // "rundll32 something" is found by Windows itself, so only a full path can be missing.
    let missing = exe.as_ref().is_some_and(|e| e.is_absolute() && !e.exists());
    let detail = |what| exe.as_deref().and_then(|e| win::file_detail(e, what)).unwrap_or_default();
    Entry {
        id: target.shown(),
        publisher: detail("CompanyName"),
        description: detail("FileDescription"),
        running: !missing && exe.as_deref().is_some_and(|e| !win::running(e).is_empty()),
        can_switch: approved.is_some(),
        on: !off,
        name, command, exe, who, source, missing, target, approved,
    }
}

/// Switches a start on or off. The entry itself stays, so nothing is lost.
pub fn switch(reg: &Registry, e: &Entry, on: bool) -> Result<(), String> {
    let (key, name) = e.approved.as_ref().ok_or("This one starts only once, so there is nothing to switch.")?;
    let mut bytes = vec![0u8; 12];
    bytes[0] = if on { 2 } else { 3 };
    if !on {
        bytes[4..].copy_from_slice(&win::filetime_now().to_le_bytes());
    }
    reg.write(key).and_then(|k| k.set_raw_value(name, &RegValue { bytes: bytes.into(), vtype: REG_BINARY })).map_err(|e| {
        if e.raw_os_error() == Some(5) { "admin".into() } else { e.to_string() }
    })
}

pub fn for_everyone(e: &Entry) -> bool {
    e.who == "everyone"
}
