//! Junk files, and the traces that browsers, Windows and Office keep.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};

use crate::leftovers::weigh;
use crate::places::{Places, is_inside, key_of, long};
use crate::reg::{Hive, KeyPath, Registry};
use crate::win;

// ---------- junk files ----------

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct JunkWish {
    pub patterns: Vec<String>,
    pub skip: Vec<String>,
    /// Extra folders or drives, searched for the patterns
    pub folders: Vec<PathBuf>,
    pub leave_recent: bool,
}

#[derive(Serialize, Clone, Debug)]
pub struct Junk {
    pub path: PathBuf,
    pub bytes: u64,
    pub group: &'static str,
}

const DAY: Duration = Duration::from_secs(24 * 60 * 60);
const MOST_FILES: usize = 100_000;

/// `*` stands for any letters and `?` for one. Upper and lower case are the same.
pub fn matches(pattern: &str, name: &str) -> bool {
    let (p, n): (Vec<char>, Vec<char>) = (pattern.to_lowercase().chars().collect(), name.to_lowercase().chars().collect());
    let (mut pi, mut ni, mut star, mut mark) = (0, 0, None, 0);
    while ni < n.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == n[ni]) && p[pi] != '*' {
            pi += 1;
            ni += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = ni;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ni = mark;
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|&c| c == '*')
}

pub fn find_junk(places: &Places, wish: &JunkWish, cancel: &AtomicBool, step: &dyn Fn(&str)) -> Vec<Junk> {
    let mut out = vec![];
    let reports = r"Microsoft\Windows\WER";
    let always = [
        (places.temp.clone(), "Temporary files"), (places.windows.join("Temp"), "Temporary files of Windows"), (places.local.join("CrashDumps"), "Crash reports"),
        (places.local.join(reports).join("ReportArchive"), "Error reports"), (places.local.join(reports).join("ReportQueue"), "Error reports"),
        (places.program_data.join(reports).join("ReportArchive"), "Error reports"), (places.program_data.join(reports).join("ReportQueue"), "Error reports"),
    ];
    let mut done: Vec<PathBuf> = vec![];
    for (folder, group) in always {
        if !done.iter().any(|d| is_inside(&folder, d)) {
            step(&folder.display().to_string());
            walk(places, &folder, wish, None, group, cancel, &mut out);
            done.push(folder);
        }
    }
    let patterns: Vec<String> = wish.patterns.iter().map(|p| p.trim().to_string()).filter(|p| p.chars().any(|c| c != '*' && c != '?' && c != '.')).collect();
    for folder in &wish.folders {
        step(&folder.display().to_string());
        walk(places, folder, wish, Some((&patterns, &done)), "Files that match your patterns", cancel, &mut out);
        done.push(folder.clone());
    }
    out.sort_by_key(|j| std::cmp::Reverse(j.bytes));
    out
}

type Matching<'a> = Option<(&'a [String], &'a [PathBuf])>;

fn walk(places: &Places, folder: &Path, wish: &JunkWish, matching: Matching, group: &'static str, cancel: &AtomicBool, out: &mut Vec<Junk>) {
    // A pattern search never goes where programs and Windows keep their files.
    let closed = |p: &Path| {
        [&places.windows, &places.program_files, &places.program_files_x86, &places.program_data, &places.roaming, &places.local, &places.local_low, &places.own_data, &places.admin_data].iter().any(|r| is_inside(p, r))
            || p.file_name().is_some_and(|n| { let n = n.to_string_lossy().to_lowercase(); n == "$recycle.bin" || n == "system volume information" || n == ".git" })
    };
    let mut todo = vec![folder.to_path_buf()];
    while let Some(dir) = todo.pop() {
        if cancel.load(Ordering::Relaxed) || out.len() >= MOST_FILES {
            return;
        }
        if places.may_change(&dir).is_err() || matching.is_some_and(|(_, done)| closed(&dir) || done.iter().any(|d| is_inside(&dir, d))) {
            continue;
        }
        for e in std::fs::read_dir(long(&dir)).into_iter().flatten().flatten() {
            let (path, name) = (dir.join(e.file_name()), e.file_name().to_string_lossy().to_string());
            let Ok(meta) = e.metadata() else { continue };
            if meta.is_dir() {
                todo.push(path);
            } else if meta.is_file() {
                let fresh = |t: std::io::Result<SystemTime>| t.is_ok_and(|t| SystemTime::now().duration_since(t).map_or(true, |age| age < DAY));
                let skip = wish.skip.iter().any(|p| matches(p.trim(), &name))
                    || (wish.leave_recent && (fresh(meta.modified()) || fresh(meta.created())))
                    || matching.is_some_and(|(patterns, _)| !patterns.iter().any(|p| matches(p, &name)));
                if !skip {
                    out.push(Junk { path, bytes: meta.len(), group });
                }
            }
        }
    }
}

#[derive(Serialize, Default, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Cleaned {
    pub files: usize,
    pub bytes: u64,
    /// Files that a program has open, or that need administrator rights
    pub stayed: usize,
}

pub fn delete_junk(places: &Places, junk: &[Junk], to_bin: bool, cancel: &AtomicBool, step: &dyn Fn(usize)) -> Cleaned {
    let mut out = Cleaned::default();
    for (i, part) in junk.chunks(100).enumerate() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        step(i * 100);
        let part: Vec<&Junk> = part.iter().filter(|j| places.may_change(&j.path).is_ok()).collect();
        if to_bin {
            bin(places, &part.iter().map(|j| j.path.as_path()).collect::<Vec<_>>());
        } else {
            part.iter().for_each(|j| { let _ = std::fs::remove_file(long(&j.path)); });
        }
        for j in part {
            if long(&j.path).symlink_metadata().is_ok() { out.stayed += 1 } else { out.files += 1; out.bytes += j.bytes }
        }
    }
    drop_empty(&places.temp, true);
    out
}

fn bin(places: &Places, paths: &[&Path]) {
    if let Some(a) = &places.area {
        let bin = a.dir.join("RecycleBin");
        let _ = std::fs::create_dir_all(&bin);
        for p in paths {
            let _ = std::fs::rename(p, bin.join(p.file_name().unwrap_or_default()));
        }
        return;
    }
    // One file that is in use stops the whole group, so the rest is tried one by one.
    if win::to_recycle_bin(paths).is_err() {
        for p in paths.iter().filter(|p| p.exists()) {
            let _ = win::to_recycle_bin(&[p]);
        }
    }
}

/// Removes folders that are empty by now and older than a day.
fn drop_empty(dir: &Path, top: bool) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if e.file_type().is_ok_and(|t| t.is_dir()) { drop_empty(&e.path(), false) }
    }
    let old = dir.metadata().and_then(|m| m.created()).is_ok_and(|t| SystemTime::now().duration_since(t).is_ok_and(|a| a > DAY));
    if !top && old {
        let _ = std::fs::remove_dir(dir); // only works on an empty folder
    }
}

// ---------- traces ----------

#[derive(Serialize, Clone, Debug)]
pub struct Trace {
    pub id: String,
    /// "Brave", "Windows" or "Office"
    pub group: String,
    /// "browser", "windows" or "office"
    pub area: &'static str,
    pub title: &'static str,
    pub note: &'static str,
    pub bytes: u64,
    pub count: u64,
    /// The browser runs, so nothing of it can be cleaned now
    pub open: bool,
    #[serde(skip)]
    what: What,
}

#[derive(Clone, Debug)]
enum What {
    Files(Vec<PathBuf>),
    FirefoxHistory(Vec<PathBuf>),
    Keys(Vec<KeyPath>),
    Value(KeyPath, &'static str),
    Mixed(Vec<PathBuf>, Vec<KeyPath>),
    Clipboard,
    RecycleBin,
}

pub fn traces(places: &Places, reg: &Registry) -> Vec<Trace> {
    let mut out = browsers(places);
    out.extend(windows_traces(places, reg));
    out.extend(office(places, reg));
    out.retain(|t| t.count > 0 || matches!(t.what, What::Clipboard | What::RecycleBin));
    out
}

fn existing(list: Vec<PathBuf>) -> Vec<PathBuf> {
    list.into_iter().filter(|p| p.symlink_metadata().is_ok()).collect()
}

fn files_trace(id: String, group: &str, area: &'static str, title: &'static str, note: &'static str, files: Vec<PathBuf>, open: bool) -> Trace {
    let files = existing(files);
    let (mut bytes, mut count) = (0, 0);
    for f in &files {
        let (b, n) = if f.is_dir() { weigh(f, &AtomicBool::new(false)) } else { (f.metadata().map_or(0, |m| m.len()), 1) };
        bytes += b;
        count += n;
    }
    Trace { id, group: group.into(), area, title, note, bytes, count, open, what: What::Files(files) }
}

fn is_open(places: &Places, exe: &str) -> bool {
    match &places.area {
        Some(a) => a.running.iter().any(|r| r.eq_ignore_ascii_case(exe)),
        None => win::processes().iter().any(|p| p.name.eq_ignore_ascii_case(exe)),
    }
}

fn browsers(places: &Places) -> Vec<Trace> {
    let (l, r) = (&places.local, &places.roaming);
    let mut out = vec![];
    let chromium = [
        ("Chrome", l.join(r"Google\Chrome\User Data"), None, "chrome.exe"), ("Edge", l.join(r"Microsoft\Edge\User Data"), None, "msedge.exe"),
        ("Brave", l.join(r"BraveSoftware\Brave-Browser\User Data"), None, "brave.exe"), ("Vivaldi", l.join(r"Vivaldi\User Data"), None, "vivaldi.exe"),
        ("Opera", r.join(r"Opera Software\Opera Stable"), Some(l.join(r"Opera Software\Opera Stable")), "opera.exe"),
        ("Opera GX", r.join(r"Opera Software\Opera GX Stable"), Some(l.join(r"Opera Software\Opera GX Stable")), "opera.exe"),
    ];
    for (name, root, cache_root, exe) in chromium {
        let profiles = profiles(&root);
        if profiles.is_empty() { continue }
        let open = is_open(places, exe);
        let caches: Vec<PathBuf> = profiles.iter().cloned().chain(cache_root.iter().flat_map(|c| [c.clone(), c.join("Default")])).collect();
        let each = |dirs: &[PathBuf], names: &[&str]| dirs.iter().flat_map(|p| names.iter().map(|n| p.join(n)).collect::<Vec<_>>()).collect::<Vec<_>>();
        let mut push = |what: &str, title, note, files| out.push(files_trace(format!("{name}/{what}"), name, "browser", title, note, files, open));
        push("history", "History and list of downloads", "Bookmarks, passwords and the downloaded files stay",
            each(&profiles, &["History", "History-journal", "Visited Links", "Top Sites", "Top Sites-journal", "Shortcuts", "Shortcuts-journal", "Network Action Predictor", "Network Action Predictor-journal"]));
        push("cookies", "Cookies", "You will have to sign in to websites again", each(&profiles, &[r"Network\Cookies", r"Network\Cookies-journal", "Cookies", "Cookies-journal"]));
        push("cache", "Cache", "Pages load a little slower the first time", each(&caches, &["Cache", "Code Cache", "GPUCache", "DawnGraphiteCache", "DawnWebGPUCache", r"Service Worker\CacheStorage", r"Service Worker\ScriptCache", "Media Cache", "System Cache"]));
        push("tabs", "Open tabs from last time", "The browser starts without them", each(&profiles, &["Sessions", "Current Session", "Current Tabs", "Last Session", "Last Tabs"]));
    }
    let fox = |root: &Path| std::fs::read_dir(root.join(r"Mozilla\Firefox\Profiles")).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect::<Vec<_>>();
    let profiles = fox(r);
    if !profiles.is_empty() {
        let (name, open) = ("Firefox", is_open(places, "firefox.exe"));
        let each = |names: &[&str]| profiles.iter().flat_map(|p| names.iter().map(|n| p.join(n)).collect::<Vec<_>>()).collect::<Vec<_>>();
        let mut history = files_trace("Firefox/history".into(), name, "browser", "History and list of downloads", "Bookmarks, passwords and the downloaded files stay", each(&["places.sqlite"]), open);
        history.count = existing(each(&["places.sqlite"])).iter().map(|p| firefox_visits(p)).sum();
        history.what = What::FirefoxHistory(existing(each(&["places.sqlite"])));
        out.push(history);
        out.push(files_trace("Firefox/cookies".into(), name, "browser", "Cookies", "You will have to sign in to websites again", each(&["cookies.sqlite", "cookies.sqlite-wal", "cookies.sqlite-shm"]), open));
        out.push(files_trace("Firefox/cache".into(), name, "browser", "Cache", "Pages load a little slower the first time", fox(l).iter().flat_map(|p| [p.join("cache2"), p.join("startupCache")]).collect(), open));
        out.push(files_trace("Firefox/tabs".into(), name, "browser", "Open tabs from last time", "The browser starts without them", each(&["sessionstore.jsonlz4", "sessionstore-backups"]), open));
        out.push(files_trace("Firefox/forms".into(), name, "browser", "What you typed in forms", "Passwords stay", each(&["formhistory.sqlite", "formhistory.sqlite-wal", "formhistory.sqlite-shm"]), open));
    }
    out
}

fn profiles(root: &Path) -> Vec<PathBuf> {
    let looks_right = |p: &Path| p.join("Preferences").is_file() || p.join("History").is_file();
    let mut out: Vec<PathBuf> = std::fs::read_dir(root).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir() && looks_right(p)).collect();
    if looks_right(root) { out.push(root.to_path_buf()) }
    out
}

fn firefox_visits(file: &Path) -> u64 {
    rusqlite::Connection::open_with_flags(file, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).and_then(|c| c.query_row("SELECT count(*) FROM moz_historyvisits", [], |r| r.get::<_, i64>(0))).unwrap_or(0) as u64
}

/// Firefox keeps bookmarks and history in one file, so the history is taken out of it and the file stays.
fn clean_firefox(file: &Path) -> Result<(), String> {
    let mut c = rusqlite::Connection::open_with_flags(file, rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE).map_err(|e| e.to_string())?;
    let has = |c: &rusqlite::Connection, t: &str| c.query_row("SELECT count(*) FROM sqlite_master WHERE type='table' AND name=?1", [t], |r| r.get::<_, i64>(0)).unwrap_or(0) > 0;
    let (annotations, typed) = (has(&c, "moz_annos"), has(&c, "moz_inputhistory"));
    let t = c.transaction().map_err(|e| e.to_string())?;
    let run = |sql: &str| t.execute(sql, []).map(|_| ()).map_err(|e| e.to_string());
    run("DELETE FROM moz_historyvisits")?;
    if typed { run("DELETE FROM moz_inputhistory")? }
    run("DELETE FROM moz_places WHERE id NOT IN (SELECT fk FROM moz_bookmarks WHERE fk IS NOT NULL)")?;
    run("UPDATE moz_places SET visit_count = 0, last_visit_date = NULL")?;
    if annotations { run("DELETE FROM moz_annos WHERE place_id NOT IN (SELECT id FROM moz_places)")? }
    t.commit().map_err(|e| e.to_string())?;
    c.execute_batch("VACUUM; PRAGMA wal_checkpoint(TRUNCATE);").map_err(|e| e.to_string())
}

fn windows_traces(places: &Places, reg: &Registry) -> Vec<Trace> {
    let explorer = |p: &str| KeyPath::new(Hive::User, format!(r"Software\Microsoft\Windows\CurrentVersion\{p}"));
    let recent = places.roaming.join(r"Microsoft\Windows\Recent");
    let links: Vec<PathBuf> = std::fs::read_dir(&recent).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_file() && p.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk"))).collect();
    let inside = |p: PathBuf| std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_file()).collect::<Vec<_>>();
    let keys = |id: &str, title, note, list: Vec<KeyPath>| Trace { id: format!("Windows/{id}"), group: "Windows".into(), area: "windows", title, note, bytes: 0, count: list.iter().map(|k| entries(reg, k)).sum(), open: false, what: What::Keys(list) };
    let files = |id: &str, title, note, list| files_trace(format!("Windows/{id}"), "Windows", "windows", title, note, list, false);
    let docs = explorer(r"Explorer\RecentDocs");
    let mut recent_trace = files("recent", "Recent files", "The files themselves stay", links.clone());
    recent_trace.count += entries(reg, &docs);
    recent_trace.what = What::Mixed(links, vec![docs]);
    let regedit = explorer(r"Applets\Regedit");
    let last_key = u64::from(reg.text(&regedit, "LastKey").is_some());
    let thumbs = inside(places.local.join(r"Microsoft\Windows\Explorer")).into_iter().filter(|p| p.file_name().is_some_and(|n| { let n = n.to_string_lossy().to_lowercase(); n.starts_with("thumbcache_") || n.starts_with("iconcache_") })).collect();
    let single = |id: &str, title, note, what, count| Trace { id: format!("Windows/{id}"), group: "Windows".into(), area: "windows", title, note, bytes: 0, count, open: false, what };
    vec![
        recent_trace,
        files("jumplists", "Lists on taskbar icons", "What you pinned in those lists goes too", [inside(recent.join("AutomaticDestinations")), inside(recent.join("CustomDestinations"))].concat()),
        keys("run", "Commands typed in Run", "", vec![explorer(r"Explorer\RunMRU")]),
        keys("typed", "Addresses typed in File Explorer", "", vec![explorer(r"Explorer\TypedPaths")]),
        keys("search", "Searches in File Explorer", "", vec![explorer(r"Explorer\WordWheelQuery")]),
        keys("dialogs", "Folders and files from Open and Save windows", "", ["OpenSavePidlMRU", "LastVisitedPidlMRU", "LastVisitedPidlMRULegacy", "CIDSizeMRU"].iter().map(|k| explorer(&format!(r"Explorer\ComDlg32\{k}"))).collect()),
        keys("paint", "Recent pictures in Paint", "", vec![explorer(r"Applets\Paint\Recent File List")]),
        single("regedit", "Last place in the Registry Editor", "", What::Value(regedit, "LastKey"), last_key),
        files("thumbnails", "Small preview pictures", "Windows makes them again", thumbs),
        files("dumps", "Crash reports", "", inside(places.local.join("CrashDumps"))),
        single("clipboard", "What you copied last", "", What::Clipboard, 0),
        single("recyclebin", "Recycle Bin", "Its files are gone for good", What::RecycleBin, 0),
    ]
}

fn entries(reg: &Registry, key: &KeyPath) -> u64 {
    let own = reg.values(key).iter().filter(|(n, _)| !n.is_empty() && !n.eq_ignore_ascii_case("MRUListEx") && !n.eq_ignore_ascii_case("MRUList")).count() as u64;
    own + reg.children(key).iter().map(|c| entries(reg, &key.join(c))).sum::<u64>()
}

fn office(places: &Places, reg: &Registry) -> Vec<Trace> {
    let recent = places.roaming.join(r"Microsoft\Office\Recent");
    let mut out: Vec<Trace> = ["Word", "Excel", "PowerPoint", "Access"].into_iter().map(|app| {
        let mut keys = vec![];
        for version in ["12.0", "14.0", "15.0", "16.0"] {
            let root = KeyPath::new(Hive::User, format!(r"Software\Microsoft\Office\{version}\{app}"));
            keys.extend(["File MRU", "Place MRU"].map(|m| root.join(m)));
            for user in reg.children(&root.join("User MRU")) {
                keys.extend(["File MRU", "Place MRU"].map(|m| root.join("User MRU").join(&user).join(m)));
            }
        }
        keys.retain(|k| reg.exists(k));
        Trace { id: format!("Office/{app}"), group: "Office".into(), area: "office", title: app, note: "The files themselves stay", bytes: 0, count: keys.iter().map(|k| entries(reg, k)).sum(), open: false, what: What::Keys(keys) }
    }).collect();
    let links = std::fs::read_dir(recent).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
    out.push(files_trace("Office/recent".into(), "Office", "office", "Shortcuts to recent files", "The files themselves stay", links, false));
    out
}

#[derive(Serialize, Debug)]
pub struct TraceDone {
    id: String,
    ok: bool,
    why: String,
}

/// Cleans the chosen traces. Looks again first, so a browser that was opened meanwhile is left alone.
pub fn clean(places: &Places, reg: &Registry, ids: &[String]) -> Vec<TraceDone> {
    let now = traces(places, reg);
    ids.iter().map(|id| {
        let result = match now.iter().find(|t| &t.id == id) {
            None => Ok(()), // nothing of it is left
            Some(t) if t.open => Err(format!("{} is open. Close it and try again.", t.group)),
            Some(t) => clean_one(places, reg, &t.what),
        };
        TraceDone { id: id.clone(), ok: result.is_ok(), why: result.err().unwrap_or_default() }
    }).collect()
}

fn clean_one(places: &Places, reg: &Registry, what: &What) -> Result<(), String> {
    match what {
        What::Files(files) => wipe(places, files),
        What::FirefoxHistory(files) => files.iter().try_for_each(|f| { places.may_change(f)?; clean_firefox(f) }),
        What::Keys(keys) => keys.iter().try_for_each(|k| empty_key(reg, k)),
        What::Value(key, name) => reg.delete_value(key, name).map_err(|e| e.to_string()),
        What::Mixed(files, keys) => wipe(places, files).and(keys.iter().try_for_each(|k| empty_key(reg, k))),
        What::Clipboard => match &places.area { Some(a) => { a.note("clipboard", "emptied"); Ok(()) } None => win::empty_clipboard() },
        What::RecycleBin => match &places.area { Some(a) => { a.note("recycle-bin", "emptied"); Ok(()) } None => win::empty_recycle_bin() },
    }
}

fn wipe(places: &Places, files: &[PathBuf]) -> Result<(), String> {
    let mut left = 0;
    for f in files {
        places.may_change(f)?;
        let _ = if f.is_dir() { std::fs::remove_dir_all(long(f)) } else { std::fs::remove_file(long(f)) };
        left += usize::from(f.symlink_metadata().is_ok());
    }
    if left == 0 { Ok(()) } else { Err(format!("{left} of {} are in use and stayed.", files.len())) }
}

fn empty_key(reg: &Registry, key: &KeyPath) -> Result<(), String> {
    for c in reg.children(key) {
        reg.delete_tree(&key.join(&c)).map_err(|e| e.to_string())?;
    }
    for (name, _) in reg.values(key) {
        reg.delete_value(key, &name).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Folders the user may add to the junk search: not Windows' own.
pub fn folder_problem(places: &Places, folder: &Path) -> Option<String> {
    if !folder.is_dir() {
        return Some("This folder doesn't exist.".into());
    }
    let closed = [&places.windows, &places.program_files, &places.program_files_x86, &places.program_data];
    closed.iter().any(|c| is_inside(folder, c)).then(|| format!("{} belongs to Windows or programs, so it isn't searched.", key_of(folder)))
}

#[cfg(test)]
mod tests {
    use super::matches;

    #[test]
    fn patterns() {
        for (p, n, yes) in [
            ("*.tmp", "a.TMP", true), ("*.tmp", "a.tmp.txt", false), ("~*", "~x", true), ("thumbs.db", "Thumbs.db", true), ("a?c*", "abcdef", true),
            ("a?c", "ac", false), ("*", "anything", true), ("*a*b", "xaxxb", true), ("*.bak", "تقرير.bak", true), ("", "x", false),
        ] {
            assert_eq!(matches(p, n), yes, "{p} on {n}");
        }
    }
}
