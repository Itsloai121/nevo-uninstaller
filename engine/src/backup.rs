//! Removing with a way back. Everything that is removed is moved into a backup first.
//!
//! A backup is a folder with `info.json`, a journal and the moved files. Each step is written to the journal
//! before it happens, so a backup is complete up to the last step even when the power goes out.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use serde::{Deserialize, Serialize};
use winreg::RegValue;

use crate::leftovers::{Target, weigh};
use crate::places::{Places, behind_link, is_inside, long};
use crate::reg::{Hive, KeyPath, Registry};
use crate::safety::Other;
use crate::win;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    pub id: String,
    /// What was removed, such as the name of the program
    pub name: String,
    /// "leftovers", "startup" or "entry"
    pub kind: String,
    pub created: i64,
    #[serde(default)]
    pub admin: bool,
}

#[derive(Serialize, Deserialize, Debug)]
#[serde(tag = "step", rename_all = "lowercase")]
enum Step {
    Move { n: u32, from: PathBuf },
    /// A folder that was emptied file by file, because something in it was in use.
    Emptied { from: PathBuf },
    Key { key: KeyPath, tree: Tree },
    Value { key: KeyPath, value: Value },
}

#[derive(Serialize, Deserialize, Debug, Default)]
struct Tree { values: Vec<Value>, keys: Vec<(String, Tree)> }

#[derive(Serialize, Deserialize, Debug, Clone)]
struct Value { name: String, kind: u32, data: String }

impl Value {
    fn from_reg(name: String, v: &RegValue) -> Value {
        Value { name, kind: v.vtype.clone() as u32, data: B64.encode(&v.bytes) }
    }
    fn to_reg(&self) -> Option<RegValue<'static>> {
        use winreg::enums::*;
        let vtype = match self.kind {
            0 => REG_NONE, 1 => REG_SZ, 2 => REG_EXPAND_SZ, 3 => REG_BINARY, 4 => REG_DWORD, 5 => REG_DWORD_BIG_ENDIAN, 6 => REG_LINK, 7 => REG_MULTI_SZ,
            8 => REG_RESOURCE_LIST, 9 => REG_FULL_RESOURCE_DESCRIPTOR, 10 => REG_RESOURCE_REQUIREMENTS_LIST, 11 => REG_QWORD, _ => return None,
        };
        Some(RegValue { bytes: B64.decode(&self.data).ok()?.into(), vtype })
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Stayed {
    pub shown: String,
    /// "inuse", "admin", "blocked" or "error"
    pub kind: String,
    pub why: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    /// Positions in the list that was given
    pub removed: Vec<usize>,
    pub needs_admin: Vec<usize>,
    pub stayed: Vec<Stayed>,
    pub bytes: u64,
    pub backup: Option<String>,
}

pub struct Backup<'a> {
    places: &'a Places,
    reg: &'a Registry,
    info: Info,
    dir: PathBuf,
    journal: Option<File>,
    next: u32,
}

enum Trouble { Admin, InUse(PathBuf), Other(PathBuf, String) }

impl<'a> Backup<'a> {
    /// Starts a new backup, or goes on with one when `id` is given. Nothing is written until something is removed.
    pub fn new(places: &'a Places, reg: &'a Registry, name: &str, kind: &str, admin: bool, id: Option<&str>) -> Result<Backup<'a>, String> {
        let root = places.backups(admin);
        if let Some(id) = id.filter(|id| valid(id) && root.join(id).join("info.json").exists()) {
            let dir = root.join(id);
            let next = fs::read_dir(dir.join("files")).map_err(text)?.flatten().filter_map(|e| e.file_name().to_string_lossy().parse::<u32>().ok()).max().map_or(0, |n| n + 1);
            let journal = fs::OpenOptions::new().append(true).open(dir.join("journal.jsonl")).map_err(text)?;
            return Ok(Backup { places, reg, info: read_info(&dir)?, dir, journal: Some(journal), next });
        }
        let mut random = [0u8; 4];
        getrandom::fill(&mut random).map_err(|e| e.to_string())?;
        let created = win::now();
        let id = format!("{created}-{}", random.iter().map(|b| format!("{b:02x}")).collect::<String>());
        Ok(Backup { places, reg, dir: root.join(&id), info: Info { id, name: name.into(), kind: kind.into(), created, admin }, journal: None, next: 0 })
    }

    fn log(&mut self, step: &Step) -> Result<(), String> {
        if self.journal.is_none() {
            self.places.may_change(&self.dir)?;
            if self.info.admin { crate::elevate::lock_folder(self.places)? }
            fs::create_dir_all(self.dir.join("files")).map_err(text)?;
            fs::write(self.dir.join("info.json"), serde_json::to_vec_pretty(&self.info).map_err(text)?).map_err(text)?;
            self.journal = Some(File::create(self.dir.join("journal.jsonl")).map_err(text)?);
        }
        let file = self.journal.as_mut().ok_or("the backup isn't open")?;
        let mut line = serde_json::to_vec(step).map_err(text)?;
        line.push(b'\n');
        file.write_all(&line).and_then(|_| file.sync_data()).map_err(text)
    }

    /// Removes one thing after another. Each is checked again first, because time has passed since the search.
    pub fn remove(&mut self, targets: &[(usize, Target)], others: &[Other], cancel: &AtomicBool, step: &dyn Fn(usize, &str)) -> Outcome {
        let mut out = Outcome::default();
        for (done, (index, target)) in targets.iter().enumerate() {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let shown = target.shown();
            step(done, &shown);
            if let Some(why) = target.block(self.places, others) {
                out.stayed.push(Stayed { shown, kind: "blocked".into(), why });
                continue;
            }
            let before = out.stayed.len();
            let result = match target {
                Target::Path { path } => self.remove_path(path, &mut out),
                Target::Key { key } => self.remove_key(key),
                Target::Value { key, name } => self.remove_value(key, name),
            };
            match result {
                Ok(()) if out.stayed.len() == before => out.removed.push(*index),
                Ok(()) => {}
                Err(Trouble::Admin) => out.needs_admin.push(*index),
                Err(Trouble::InUse(p)) => out.stayed.push(in_use(&p)),
                Err(Trouble::Other(p, why)) => out.stayed.push(Stayed { shown: if p.as_os_str().is_empty() { shown } else { p.display().to_string() }, kind: "error".into(), why }),
            }
        }
        out.backup = self.journal.is_some().then(|| self.info.id.clone());
        out
    }

    fn locked(&self, all_users: bool) -> bool {
        all_users && !self.info.admin && self.places.area.as_ref().is_some_and(|a| a.locked)
    }

    fn remove_path(&mut self, path: &Path, out: &mut Outcome) -> Result<(), Trouble> {
        let p = self.places;
        let everyone = [&p.program_files, &p.program_files_x86, &p.program_data, &p.public].iter().any(|r| is_inside(path, r));
        let Ok(meta) = long(path).symlink_metadata() else { return Ok(()) };
        if self.locked(everyone) || !may_delete(path) {
            return Err(Trouble::Admin);
        }
        if self.info.admin && behind_link(path) {
            return Err(Trouble::Other(path.to_path_buf(), LINK.into()));
        }
        let bytes = if meta.is_dir() { weigh(path, &AtomicBool::new(false)).0 } else { meta.len() };
        let mut left = vec![];
        self.take(path, &mut left)?;
        let left_bytes: u64 = left.iter().filter_map(|t| if let Trouble::InUse(p) = t { p.metadata().ok().map(|m| m.len()) } else { None }).sum();
        out.bytes += bytes.saturating_sub(left_bytes);
        for t in left {
            match t {
                Trouble::InUse(p) => out.stayed.push(in_use(&p)),
                Trouble::Other(p, why) => out.stayed.push(Stayed { shown: p.display().to_string(), kind: "error".into(), why }),
                Trouble::Admin => {}
            }
        }
        Ok(())
    }

    /// Moves a file or folder into the backup. When a folder can't be moved whole, its parts are moved one by one.
    fn take(&mut self, path: &Path, left: &mut Vec<Trouble>) -> Result<(), Trouble> {
        let fail = |e: String| Trouble::Other(path.to_path_buf(), e);
        let n = self.next;
        self.next += 1;
        self.log(&Step::Move { n, from: path.to_path_buf() }).map_err(fail)?;
        let to = self.dir.join("files").join(n.to_string());
        let error = match fs::rename(long(path), &to) {
            Ok(()) => return Ok(()),
            Err(e) => e,
        };
        if error.raw_os_error() == Some(17) {
            return self.copy_away(path, &to).map_err(fail);
        }
        let is_folder = long(path).symlink_metadata().is_ok_and(|m| m.is_dir());
        if !is_folder {
            return Err(if matches!(error.raw_os_error(), Some(32 | 33 | 5)) { Trouble::InUse(path.to_path_buf()) } else { fail(error.to_string()) });
        }
        self.log(&Step::Emptied { from: path.to_path_buf() }).map_err(fail)?;
        for e in fs::read_dir(long(path)).map_err(|e| fail(e.to_string()))?.flatten() {
            if let Err(t) = self.take(&path.join(e.file_name()), left) { left.push(t) }
        }
        let _ = fs::remove_dir(long(path));
        Ok(())
    }

    /// The backup is on another drive: copy everything, and delete the original only when the copy is complete.
    fn copy_away(&self, from: &Path, to: &Path) -> Result<(), String> {
        let bytes = weigh(from, &AtomicBool::new(false)).0;
        if free_space(&self.dir).is_some_and(|free| free < bytes + (200 << 20)) {
            return Err("there isn't enough room on the drive for a backup of it".into());
        }
        if let Err(e) = copy_tree(from, to) {
            let _ = fs::remove_dir_all(to).or_else(|_| fs::remove_file(to));
            return Err(format!("the backup copy failed: {e}"));
        }
        let gone = if long(from).is_dir() { fs::remove_dir_all(long(from)) } else { fs::remove_file(long(from)) };
        gone.map_err(|e| format!("a part of it is in use: {e}"))
    }

    fn remove_key(&mut self, key: &KeyPath) -> Result<(), Trouble> {
        let fail = |e: String| Trouble::Other(PathBuf::new(), e);
        if !self.reg.exists(key) {
            return Ok(());
        }
        if self.locked(key.hive != Hive::User) {
            return Err(Trouble::Admin);
        }
        if self.reg.write(key).is_err_and(|e| e.raw_os_error() == Some(5)) {
            return Err(Trouble::Admin);
        }
        let tree = read_tree(self.reg, key, 0).map_err(|e| fail(format!("it couldn't be read for the backup: {e}")))?;
        self.log(&Step::Key { key: key.clone(), tree }).map_err(fail)?;
        self.reg.delete_tree(key).map_err(|e| if e.raw_os_error() == Some(5) { Trouble::Admin } else { fail(e.to_string()) })
    }

    fn remove_value(&mut self, key: &KeyPath, name: &str) -> Result<(), Trouble> {
        let fail = |e: String| Trouble::Other(PathBuf::new(), e);
        let Some(value) = self.reg.open(key).ok().and_then(|k| k.get_raw_value(name).ok()) else { return Ok(()) };
        if self.locked(key.hive != Hive::User) {
            return Err(Trouble::Admin);
        }
        self.log(&Step::Value { key: key.clone(), value: Value::from_reg(name.into(), &value) }).map_err(fail)?;
        self.reg.delete_value(key, name).map_err(|e| if e.raw_os_error() == Some(5) { Trouble::Admin } else { fail(e.to_string()) })
    }
}

/// With administrator rights, a link that another program put in the way could lead into Windows itself.
const LINK: &str = "a link stands in its way, so NEVO left it alone";

fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn in_use(path: &Path) -> Stayed {
    let by = win::used_by(path);
    let why = if by.is_empty() { "a program has it open".into() } else { format!("{} has it open", by.join(" and ")) };
    Stayed { shown: path.display().to_string(), kind: "inuse".into(), why }
}

/// Asks Windows if this user may delete the file or folder, without doing it.
fn may_delete(path: &Path) -> bool {
    use windows::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED};
    use windows::Win32::Storage::FileSystem::*;
    use windows::core::PCWSTR;
    let name = win::wide(long(path));
    let share = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
    match unsafe { CreateFileW(PCWSTR(name.as_ptr()), DELETE.0, share, None, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT, None) } {
        Ok(h) => { let _ = unsafe { CloseHandle(h) }; true }
        Err(e) => e.code() != ERROR_ACCESS_DENIED.to_hresult(),
    }
}

fn free_space(near: &Path) -> Option<u64> {
    use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let mut free = 0u64;
    let dir = near.ancestors().find(|a| a.is_dir())?;
    unsafe { GetDiskFreeSpaceExW(windows::core::PCWSTR(win::wide(dir).as_ptr()), Some(&mut free), None, None) }.ok()?;
    Some(free)
}

fn copy_tree(from: &Path, to: &Path) -> io::Result<()> {
    let meta = long(from).symlink_metadata()?;
    if meta.file_type().is_symlink() {
        return Ok(()); // a link to somewhere else isn't followed
    }
    if !meta.is_dir() {
        return fs::copy(long(from), long(to)).map(|_| ());
    }
    fs::create_dir_all(long(to))?;
    for e in fs::read_dir(long(from))? {
        let name = e?.file_name();
        copy_tree(&from.join(&name), &to.join(&name))?;
    }
    Ok(())
}

fn read_tree(reg: &Registry, key: &KeyPath, depth: u32) -> io::Result<Tree> {
    if depth > 60 {
        return Err(io::Error::other("it goes too deep"));
    }
    let k = reg.open(key)?;
    let mut tree = Tree::default();
    for v in k.enum_values() {
        let (name, value) = v?;
        tree.values.push(Value::from_reg(name, &value));
    }
    for name in k.enum_keys() {
        let name = name?;
        let inner = read_tree(reg, &key.join(&name), depth + 1)?;
        tree.keys.push((name, inner));
    }
    Ok(tree)
}

// ---------- the list of backups, and bringing one back ----------

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Listed {
    #[serde(flatten)]
    info: Info,
    bytes: u64,
    files: usize,
    registry: usize,
    things: Vec<String>,
}

/// Backup folders are named by NEVO. Anything else, such as "..\\x", isn't one.
fn valid(id: &str) -> bool {
    (10..40).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
}

fn read_info(dir: &Path) -> Result<Info, String> {
    serde_json::from_slice(&fs::read(dir.join("info.json")).map_err(text)?).map_err(text)
}

/// A last line that was cut off by a crash is left out: its step never happened.
fn read_steps(dir: &Path) -> Vec<Step> {
    fs::read_to_string(dir.join("journal.jsonl")).unwrap_or_default().lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
}

/// Only the folder a backup lies in says if it was made with administrator rights. What is written in it doesn't
/// count, because every program can write into the normal folder.
fn find(places: &Places, id: &str, admin: bool) -> Result<PathBuf, String> {
    if !valid(id) {
        return Err("There is no such backup.".into());
    }
    if admin {
        crate::elevate::lock_folder(places)?;
    }
    let dir = places.backups(admin).join(id);
    read_info(&dir).map(|_| dir).map_err(|_| "This backup is gone.".into())
}

pub fn is_admin(places: &Places, id: &str) -> bool {
    valid(id) && places.backups(true).join(id).join("info.json").exists()
}

pub fn list(places: &Places) -> Vec<Listed> {
    let mut out = vec![];
    for admin in [false, true] {
        for e in fs::read_dir(places.backups(admin)).into_iter().flatten().flatten() {
            let dir = e.path();
            let Ok(info) = read_info(&dir).map(|i| Info { admin, ..i }) else { continue };
            let (mut things, mut files, mut registry) = (vec![], 0, 0);
            for s in read_steps(&dir) {
                match s {
                    Step::Move { n, from } if dir.join("files").join(n.to_string()).symlink_metadata().is_ok() => { files += 1; things.push(from.display().to_string()) }
                    Step::Key { key, .. } => { registry += 1; things.push(key.shown()) }
                    Step::Value { key, value } => { registry += 1; things.push(format!("{} : {}", key.shown(), value.name)) }
                    _ => {}
                }
            }
            things.truncate(200);
            out.push(Listed { info, bytes: weigh(&dir.join("files"), &AtomicBool::new(false)).0, files, registry, things });
        }
    }
    out.sort_by_key(|b| -b.info.created);
    out
}

#[derive(Serialize, Deserialize, Default, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Restored {
    pub back: usize,
    pub stayed: Vec<Stayed>,
}

/// Puts everything back where it was. What is there again by now is left alone, and its backup is kept.
pub fn restore(places: &Places, reg: &Registry, id: &str, admin: bool, step: &dyn Fn(usize, &str)) -> Result<Restored, String> {
    let dir = find(places, id, admin)?;
    let mut out = Restored::default();
    for (i, s) in read_steps(&dir).into_iter().rev().enumerate() {
        match s {
            Step::Move { n, from } => {
                let stored = dir.join("files").join(n.to_string());
                if stored.symlink_metadata().is_err() {
                    continue;
                }
                step(i, &from.display().to_string());
                places.may_change(&from)?;
                let before = out.stayed.len();
                put_back(&stored, &from, admin, &mut out.stayed);
                out.back += usize::from(out.stayed.len() == before);
            }
            Step::Emptied { from } => {
                places.may_change(&from)?;
                if !(admin && behind_link(&from)) { let _ = fs::create_dir_all(long(&from)); }
            }
            Step::Key { key, tree } => {
                step(i, &key.shown());
                match write_tree(reg, &key, &tree) {
                    Ok(()) => out.back += 1,
                    Err(e) => out.stayed.push(Stayed { shown: key.shown(), kind: "error".into(), why: e.to_string() }),
                }
            }
            Step::Value { key, value } => {
                step(i, &key.shown());
                match write_tree(reg, &key, &Tree { values: vec![value], keys: vec![] }) {
                    Ok(()) => out.back += 1,
                    Err(e) => out.stayed.push(Stayed { shown: key.shown(), kind: "error".into(), why: e.to_string() }),
                }
            }
        }
    }
    if out.stayed.is_empty() {
        fs::remove_dir_all(&dir).map_err(text)?;
    }
    Ok(out)
}

fn put_back(stored: &Path, to: &Path, admin: bool, stayed: &mut Vec<Stayed>) {
    if admin && behind_link(to) {
        return stayed.push(Stayed { shown: to.display().to_string(), kind: "error".into(), why: LINK.into() });
    }
    if let Some(parent) = to.parent() {
        let _ = fs::create_dir_all(long(parent));
    }
    let mut keep = |why: String| stayed.push(Stayed { shown: to.display().to_string(), kind: "error".into(), why });
    if long(to).symlink_metadata().is_err() {
        match fs::rename(stored, long(to)) {
            Ok(()) => {}
            Err(e) if e.raw_os_error() == Some(17) => {
                if let Err(e) = copy_tree(stored, to) { return keep(e.to_string()) }
                let _ = if stored.is_dir() { fs::remove_dir_all(stored) } else { fs::remove_file(stored) };
            }
            Err(e) => keep(e.to_string()),
        }
    } else if stored.is_dir() && to.is_dir() {
        for e in fs::read_dir(stored).into_iter().flatten().flatten() {
            put_back(&e.path(), &to.join(e.file_name()), admin, stayed);
        }
        let _ = fs::remove_dir(stored);
    } else {
        keep("there is a newer one, so it was left alone".into());
    }
}

/// Values that are there by now are newer, so they stay.
fn write_tree(reg: &Registry, key: &KeyPath, tree: &Tree) -> io::Result<()> {
    let k = reg.write(key)?;
    for v in &tree.values {
        if k.get_raw_value(&v.name).is_err() {
            if let Some(value) = v.to_reg() { k.set_raw_value(&v.name, &value)? }
        }
    }
    for (name, inner) in &tree.keys {
        write_tree(reg, &key.join(name), inner)?;
    }
    Ok(())
}

pub fn delete(places: &Places, id: &str, admin: bool) -> Result<(), String> {
    let dir = find(places, id, admin)?;
    places.may_change(&dir)?;
    fs::remove_dir_all(&dir).map_err(|e| format!("The backup couldn't be deleted: {e}"))
}

/// Deletes backups older than this many days. 0 keeps them until the user deletes them.
pub fn purge(places: &Places, days: u32, admin: bool) -> usize {
    if days == 0 {
        return 0;
    }
    let limit = win::now() - days as i64 * 86_400;
    fs::read_dir(places.backups(admin)).into_iter().flatten().flatten()
        .filter(|e| valid(&e.file_name().to_string_lossy()))
        .filter_map(|e| read_info(&e.path()).ok())
        .filter(|i| i.created < limit)
        .filter(|i| delete(places, &i.id, admin).is_ok())
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_own_folder_names_are_backups() {
        assert!(valid("1798484388-12ab34cd"));
        for bad in ["..", r"..\..\x", "1798484388/12ab", "", "CON", "1798484388-12ab34cd.."] {
            assert!(!valid(bad), "{bad}");
        }
    }

    #[test]
    fn every_kind_of_value_survives() {
        use winreg::enums::*;
        for t in [REG_NONE, REG_SZ, REG_EXPAND_SZ, REG_BINARY, REG_DWORD, REG_MULTI_SZ, REG_QWORD] {
            let v = RegValue { bytes: vec![1, 0, 255, 7].into(), vtype: t };
            let back = Value::from_reg("x".into(), &v).to_reg().unwrap();
            assert!(back == v);
        }
    }
}
