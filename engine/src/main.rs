//! nevo-engine: the working part of NEVO Uninstaller.
//!
//! The window (Python) starts `nevo-engine serve` and talks to it in lines of JSON:
//!
//!   in   {"id": 7, "do": "scan", "with": {...}}
//!   out  {"id": 7, "progress": {...}}            any number of times
//!   out  {"id": 7, "data": ...}   or   {"id": 7, "error": "..."}
//!
//! Every request runs on its own thread, so a long search never blocks the rest. The window can only name
//! things this program has listed before. It can't send a path to delete.

mod backup;
mod clean;
mod elevate;
mod hunter;
mod leftovers;
mod names;
mod places;
mod programs;
mod reg;
mod run;
mod safety;
mod startup;
mod store;
mod win;

use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value as Json, json};

use backup::Backup;
use elevate::Job;
use leftovers::{Depth, Item, Search, Subject, Target};
use places::{Area, Places};
use programs::Program;
use reg::{Hive, KeyPath, Registry};

struct Scan {
    items: Vec<Item>,
    subjects: Vec<String>,
    name: String,
}

struct Engine {
    places: Places,
    reg: Registry,
    /// Every program seen since the start. One that was just uninstalled is still needed for the search.
    programs: Mutex<HashMap<String, Program>>,
    scans: Mutex<HashMap<u64, Scan>>,
    junk: Mutex<HashMap<u64, Vec<clean::Junk>>>,
    cancels: Mutex<HashMap<u64, Arc<AtomicBool>>>,
    next: AtomicU64,
}

/// One request: where its answers go, and whether it was called off.
struct Call<'a> {
    id: u64,
    cancel: &'a AtomicBool,
}

impl Call<'_> {
    fn progress(&self, value: Json) {
        send(json!({ "id": self.id, "progress": value }));
    }
}

fn send(value: Json) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{value}");
    let _ = out.flush();
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|broken| broken.into_inner())
}

fn read<T: DeserializeOwned>(with: Json) -> Result<T, String> {
    serde_json::from_value(with).map_err(|e| format!("bad request: {e}"))
}

fn show<T: serde::Serialize>(value: T) -> Result<Json, String> {
    serde_json::to_value(value).map_err(|e| e.to_string())
}

fn main() {
    if let Err(e) = start() {
        eprintln!("nevo-engine: {e}");
        std::process::exit(1);
    }
}

fn start() -> Result<(), String> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut places = None;
    if let Some(i) = args.iter().position(|a| a == "--area") {
        let dir = args.get(i + 1).ok_or("--area needs a folder")?;
        places = Some(Places::inside(Area::open(Path::new(dir))?));
        args.drain(i..=i + 1);
    }
    let places = match places { Some(p) => p, None => Places::real()? };
    let reg = Registry::new(&places);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["serve"] => { serve(Engine { places, reg, programs: Default::default(), scans: Default::default(), junk: Default::default(), cancels: Default::default(), next: AtomicU64::new(1) }); Ok(()) }
        ["helper", pipe, expected] => elevate::serve(&places, &reg, pipe, expected),
        ["hunter", size] => hunter::run(size).map_err(|e| e.message()),
        _ => Err("this is the working part of NEVO Uninstaller. Start \"NEVO Uninstaller.exe\" instead".into()),
    }
}

#[derive(Deserialize)]
struct Request {
    id: u64,
    #[serde(rename = "do")]
    what: String,
    #[serde(default)]
    with: Json,
}

fn serve(engine: Engine) {
    let engine = Arc::new(engine);
    let mut workers: Vec<std::thread::JoinHandle<()>> = vec![];
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let Ok(r) = serde_json::from_str::<Request>(&line) else { continue };
        if r.what == "cancel" {
            if let Some(c) = r.with["target"].as_u64().and_then(|t| lock(&engine.cancels).get(&t).cloned()) { c.store(true, Ordering::Relaxed) }
            send(json!({ "id": r.id, "data": null }));
            continue;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        lock(&engine.cancels).insert(r.id, cancel.clone());
        let e = engine.clone();
        workers.retain(|w| !w.is_finished());
        workers.push(std::thread::spawn(move || {
            let id = r.id;
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| e.answer(&r.what, r.with, &Call { id, cancel: &cancel })));
            lock(&e.cancels).remove(&id);
            send(match result {
                Ok(Ok(data)) => json!({ "id": id, "data": data }),
                Ok(Err(why)) => json!({ "id": id, "error": why }),
                Err(_) => json!({ "id": id, "error": "Something went wrong inside NEVO. Nothing more was changed." }),
            });
        }));
    }
    // The window is gone. Whatever is being moved right now is finished first, then this ends.
    for c in lock(&engine.cancels).values() { c.store(true, Ordering::Relaxed) }
    for w in workers { let _ = w.join(); }
}

#[derive(Deserialize)]
struct OneId { id: String }

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ScanWish {
    #[serde(default)]
    ids: Vec<String>,
    depth: Depth,
    #[serde(default)]
    keep: Vec<String>,
    #[serde(default)]
    typed: String,
    folder: Option<PathBuf>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RemoveWish {
    scan: u64,
    items: Vec<usize>,
    #[serde(default)]
    admin: bool,
    /// Goes on with this backup, after "try again"
    backup: Option<String>,
    #[serde(default)]
    keep_days: u32,
}

impl Engine {
    fn answer(&self, what: &str, with: Json, call: &Call) -> Result<Json, String> {
        match what {
            "hello" => Ok(json!({ "version": env!("CARGO_PKG_VERSION"), "admin": win::is_admin(), "test": self.places.area.is_some() })),

            // ---------- programs ----------
            "programs" => {
                let list = programs::list(&self.places, &self.reg);
                lock(&self.programs).extend(list.iter().map(|p| (p.id.clone(), p.clone())));
                show(list)
            }
            "pictures" => {
                #[derive(Deserialize)]
                struct Wish { ids: Vec<String> }
                for id in read::<Wish>(with)?.ids {
                    if call.cancel.load(Ordering::Relaxed) { break }
                    if let Some(p) = self.known(&id) { call.progress(json!({ "id": id, "picture": self.picture(&p) })) }
                }
                Ok(Json::Null)
            }
            "size" => {
                let p = self.program(&read::<OneId>(with)?.id)?;
                show(p.location.map(|l| leftovers::weigh(&l, call.cancel).0))
            }
            "uninstall" => {
                #[derive(Deserialize)]
                struct Wish { id: String, #[serde(default)] quiet: bool }
                let w: Wish = read(with)?;
                show(run::uninstall(&self.program(&w.id)?, w.quiet, &self.reg, call.cancel)?)
            }
            "change" => {
                let p = self.program(&read::<OneId>(with)?.id)?;
                let command = p.change.as_ref().filter(|_| p.can_change).ok_or("This program can't be changed.")?;
                let command = win::expand(command);
                let exe = programs::program_file(&command).ok_or("This program can't be changed.")?;
                let arguments = command.trim().trim_start_matches('"').get(exe.as_os_str().len()..).unwrap_or("").trim_start_matches('"').trim().to_string();
                self.outside("change", &format!("{} {arguments}", exe.display()), || win::shell_open(&exe.to_string_lossy(), Some(&arguments), "open"))
            }
            "restore-point" => elevate::run(&self.places, &Job::RestorePoint { name: read::<OneId>(with)?.id }),

            // ---------- leftovers ----------
            "scan" => self.scan(read(with)?, call),
            "remove" => self.remove(read(with)?, call),
            "remove-entry" => {
                let p = self.program(&read::<OneId>(with)?.id)?;
                self.take_away(&p.name.clone(), "entry", vec![(0, Target::Key { key: p.reg_key.clone() })], vec![p.id.clone()], call)
            }

            // ---------- undo ----------
            "backups" => show(backup::list(&self.places)),
            "restore" => {
                let id = read::<OneId>(with)?.id;
                let admin = backup::is_admin(&self.places, &id);
                if admin && !win::is_admin() {
                    return elevate::run(&self.places, &Job::Restore { id });
                }
                show(backup::restore(&self.places, &self.reg, &id, admin, &|n, text| call.progress(json!({ "done": n, "now": text })))?)
            }
            "delete-backup" => {
                let id = read::<OneId>(with)?.id;
                let admin = backup::is_admin(&self.places, &id);
                if admin && !win::is_admin() {
                    return elevate::run(&self.places, &Job::DeleteBackup { id });
                }
                show(backup::delete(&self.places, &id, admin)?)
            }
            "purge" => {
                #[derive(Deserialize)]
                struct Wish { days: u32 }
                show(backup::purge(&self.places, read::<Wish>(with)?.days, false))
            }

            // ---------- startup ----------
            "startup" => show(startup::list(&self.places, &self.reg)),
            "startup-switch" => {
                #[derive(Deserialize)]
                struct Wish { id: String, on: bool }
                let w: Wish = read(with)?;
                let e = self.start(&w.id)?;
                let locked = startup::for_everyone(&e) && self.places.area.as_ref().is_some_and(|a| a.locked);
                match if locked { Err("admin".into()) } else { startup::switch(&self.reg, &e, w.on) } {
                    Err(why) if why == "admin" => elevate::run(&self.places, &Job::Switch { id: w.id, on: w.on }),
                    other => show(other?),
                }
            }
            "startup-remove" => {
                let e = self.start(&read::<OneId>(with)?.id)?;
                self.take_away(&e.name.clone(), "startup", vec![(0, e.target)], vec![], call)
            }
            "startup-run" => {
                let e = self.start(&read::<OneId>(with)?.id)?;
                let exe = e.exe.filter(|x| x.is_file()).ok_or("Its program file is gone.")?;
                let command = win::expand(&e.command);
                let arguments = command.trim().trim_start_matches('"').get(exe.as_os_str().len()..).unwrap_or("").trim_start_matches('"').trim().to_string();
                show(win::shell_open(&exe.to_string_lossy(), Some(&arguments), "open")?)
            }
            "startup-stop" => {
                let e = self.start(&read::<OneId>(with)?.id)?;
                let pids = e.exe.as_deref().map(win::running).unwrap_or_default();
                pids.into_iter().try_for_each(|p| self.stop(p))?;
                Ok(Json::Null)
            }

            // ---------- Store apps ----------
            "store" => show(store::list(&self.places)?),
            "store-pictures" => {
                for app in store::list(&self.places)? {
                    if call.cancel.load(Ordering::Relaxed) { break }
                    call.progress(json!({ "id": app.id, "picture": store::logo(&app), "bytes": store::size(&app) }));
                }
                Ok(Json::Null)
            }
            "store-remove" => show(store::remove(&self.places, &read::<OneId>(with)?.id)?),

            // ---------- cleaners ----------
            "junk" => {
                let wish: clean::JunkWish = read(with)?;
                let found = clean::find_junk(&self.places, &wish, call.cancel, &|t| call.progress(json!({ "now": t })));
                let id = self.next.fetch_add(1, Ordering::Relaxed);
                let (files, bytes) = (found.len(), found.iter().map(|j| j.bytes).sum::<u64>());
                let shown: Vec<_> = found.iter().take(2000).cloned().collect();
                let mut junk = lock(&self.junk);
                junk.clear();
                junk.insert(id, found);
                show(json!({ "scan": id, "files": files, "bytes": bytes, "shown": shown }))
            }
            "junk-delete" => {
                #[derive(Deserialize)]
                #[serde(rename_all = "camelCase")]
                struct Wish { scan: u64, except: Vec<usize>, to_bin: bool }
                let w: Wish = read(with)?;
                let found = lock(&self.junk).remove(&w.scan).ok_or("Search again first.")?;
                let except: std::collections::HashSet<usize> = w.except.into_iter().collect();
                let chosen: Vec<_> = found.into_iter().enumerate().filter(|(i, _)| !except.contains(i)).map(|(_, j)| j).collect();
                show(clean::delete_junk(&self.places, &chosen, w.to_bin, call.cancel, &|n| call.progress(json!({ "done": n, "of": chosen.len() }))))
            }
            "folder-problem" => {
                #[derive(Deserialize)]
                struct Wish { folder: PathBuf }
                show(clean::folder_problem(&self.places, &read::<Wish>(with)?.folder))
            }
            "traces" => show(clean::traces(&self.places, &self.reg)),
            "clean" => {
                #[derive(Deserialize)]
                struct Wish { ids: Vec<String> }
                show(clean::clean(&self.places, &self.reg, &read::<Wish>(with)?.ids))
            }

            // ---------- Hunter mode ----------
            "caught" => {
                #[derive(Deserialize)]
                struct Wish { exe: PathBuf }
                self.caught(&read::<Wish>(with)?.exe)
            }
            "stop" => {
                #[derive(Deserialize)]
                struct Wish { pid: u32, exe: PathBuf }
                let w: Wish = read(with)?;
                // Windows uses process numbers again, so the program must still be the same.
                if win::exe_of(w.pid).is_none_or(|e| places::key_of(&e) != places::key_of(&w.exe)) {
                    return Ok(Json::Null);
                }
                show(self.stop(w.pid)?)
            }

            // ---------- opening things ----------
            "copy" => {
                #[derive(Deserialize)]
                struct Wish { text: String }
                let text = read::<Wish>(with)?.text;
                self.outside("copy", &text, || win::copy_text(&text))
            }
            "open" => self.open(with),
            _ => Err(format!("unknown request: {what}")),
        }
    }

    fn known(&self, id: &str) -> Option<Program> {
        lock(&self.programs).get(id).cloned()
    }
    fn program(&self, id: &str) -> Result<Program, String> {
        self.known(id).ok_or("This program isn't in the list any more.".into())
    }
    fn start(&self, id: &str) -> Result<startup::Entry, String> {
        startup::list(&self.places, &self.reg).into_iter().find(|e| e.id == id).ok_or("This entry is gone. Refresh the page.".into())
    }

    fn picture(&self, p: &Program) -> Option<String> {
        let own = p.icon.as_deref().and_then(win::icon);
        let main = || p.main_exe.as_ref().and_then(|e| win::icon(&e.to_string_lossy()));
        own.or_else(main).or_else(|| {
            // Windows Installer keeps the picture under the product code with its parts written backwards.
            let code: String = p.reg_key.leaf().chars().filter(char::is_ascii_hexdigit).collect();
            if !p.msi || code.len() != 32 { return None }
            let packed: String = [8, 4, 4, 2, 2, 2, 2, 2, 2, 2, 2].iter().scan(0, |at, n| { let part: String = code[*at..*at + n].chars().rev().collect(); *at += n; Some(part) }).collect();
            [Hive::User, Hive::Machine].iter().find_map(|h| self.reg.text(&KeyPath::new(*h, format!(r"Software\Classes\Installer\Products\{packed}")), "ProductIcon")).and_then(|i| win::icon(&i))
        }).or_else(|| programs::program_file(&win::expand(&p.command)).filter(|_| !p.msi).and_then(|e| win::icon(&e.to_string_lossy())))
    }

    fn scan(&self, w: ScanWish, call: &Call) -> Result<Json, String> {
        let mut subjects: Vec<Subject> = w.ids.iter().map(|id| self.program(id).map(|p| Subject::of(&p))).collect::<Result<_, _>>()?;
        if !w.typed.trim().is_empty() || w.folder.is_some() {
            if let Some(f) = w.folder.as_ref().filter(|f| !f.is_dir()) { return Err(format!("There is no folder {}.", f.display())) }
            subjects.push(Subject::typed(&w.typed, w.folder));
        }
        let first = subjects.first().ok_or("There is nothing to search for.")?;
        let name = if subjects.len() == 1 { first.name.clone() } else { format!("{} and {} more", first.name, subjects.len() - 1) };
        let others: Vec<Program> = programs::list(&self.places, &self.reg).into_iter().filter(|p| !w.ids.contains(&p.id)).collect();
        let (mut items, mut blocked): (Vec<Item>, Vec<leftovers::Blocked>) = (vec![], vec![]);
        for s in &subjects {
            let step = |t: &str| call.progress(json!({ "now": t, "program": s.name }));
            let search = Search { places: &self.places, reg: &self.reg, others: &others, keep: &w.keep, cancel: call.cancel, step: &step };
            let found = leftovers::find(&search, s, w.depth);
            for i in found.items {
                if !items.iter().any(|x| x.shown.eq_ignore_ascii_case(&i.shown)) { items.push(i) }
            }
            blocked.extend(found.blocked);
        }
        items.iter_mut().enumerate().for_each(|(n, i)| i.index = n);
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let answer = json!({ "scan": id, "name": name, "items": items, "blocked": blocked, "stopped": call.cancel.load(Ordering::Relaxed) });
        let mut scans = lock(&self.scans);
        scans.clear();
        scans.insert(id, Scan { items, subjects: w.ids, name });
        Ok(answer)
    }

    fn remove(&self, w: RemoveWish, call: &Call) -> Result<Json, String> {
        let (targets, subjects, name) = {
            let scans = lock(&self.scans);
            let s = scans.get(&w.scan).ok_or("Search again first.")?;
            let mut t: Vec<(usize, Target)> = w.items.iter().filter_map(|&i| s.items.get(i).map(|x| (i, x.target.clone()))).collect();
            // Shortcuts and values first, so they are read before the folders and keys around them go.
            t.sort_by_key(|(i, _)| match s.items[*i].kind { "folder" => 2, "key" => 3, _ => 1 });
            (t, s.subjects.clone(), s.name.clone())
        };
        if w.admin && !win::is_admin() {
            return elevate::run(&self.places, &Job::Remove { name, kind: "leftovers".into(), targets, subjects, keep_days: w.keep_days });
        }
        let others = self.others(&subjects);
        let total = targets.len();
        let mut b = Backup::new(&self.places, &self.reg, &name, "leftovers", false, w.backup.as_deref())?;
        show(b.remove(&targets, &others, call.cancel, &|n, text| call.progress(json!({ "done": n, "of": total, "now": text }))))
    }

    /// Removes one small thing with a backup, with the administrator helper when it belongs to everyone.
    fn take_away(&self, name: &str, kind: &str, targets: Vec<(usize, Target)>, subjects: Vec<String>, call: &Call) -> Result<Json, String> {
        let mut b = Backup::new(&self.places, &self.reg, name, kind, false, None)?;
        let out = b.remove(&targets, &self.others(&subjects), call.cancel, &|_, _| {});
        if !out.needs_admin.is_empty() {
            return elevate::run(&self.places, &Job::Remove { name: name.into(), kind: kind.into(), targets, subjects, keep_days: 0 });
        }
        match out.stayed.first() {
            Some(s) => Err(format!("It couldn't be removed: {}.", s.why)),
            None => show(out),
        }
    }

    fn others(&self, without: &[String]) -> Vec<safety::Other> {
        programs::list(&self.places, &self.reg).iter().filter(|p| !without.contains(&p.id)).map(Program::as_other).collect()
    }

    fn caught(&self, exe: &Path) -> Result<Json, String> {
        let list = programs::list(&self.places, &self.reg);
        lock(&self.programs).extend(list.iter().map(|p| (p.id.clone(), p.clone())));
        let owner = programs::owner(&list, exe);
        let starts: Vec<_> = startup::list(&self.places, &self.reg).into_iter().filter(|e| e.exe.as_ref().is_some_and(|x| places::key_of(x) == places::key_of(exe) || owner.and_then(|o| o.location.as_ref()).is_some_and(|l| places::is_inside(x, l)))).collect();
        let picture = owner.and_then(|p| self.picture(p)).or_else(|| win::icon(&exe.to_string_lossy()));
        Ok(json!({ "program": owner, "starts": starts, "picture": picture, "folder": exe.parent(), "windows": places::is_inside(exe, &self.places.windows), "publisher": win::file_detail(exe, "CompanyName") }))
    }

    fn stop(&self, pid: u32) -> Result<(), String> {
        let exe = win::exe_of(pid).ok_or("The program isn't running any more.")?;
        self.places.may_change(&exe)?;
        if pid == std::process::id() || places::is_inside(&exe, &self.places.own_program) {
            return Err("That is NEVO itself.".into());
        }
        win::stop_process(pid)
    }

    /// Does something visible outside NEVO. A test area only writes down what would have happened.
    fn outside(&self, what: &str, detail: &str, act: impl FnOnce() -> Result<(), String>) -> Result<Json, String> {
        match &self.places.area {
            Some(a) => { a.note(what, detail); Ok(Json::Null) }
            None => act().map(|_| Json::Null),
        }
    }

    fn open(&self, with: Json) -> Result<Json, String> {
        #[derive(Deserialize)]
        struct Wish { what: String, #[serde(default)] program: String, #[serde(default)] text: String, scan: Option<u64>, item: Option<usize>, start: Option<String>, app: Option<String> }
        let w: Wish = read(with)?;
        let address = |url: Option<String>| -> Result<Json, String> {
            let url = url.filter(|u| (u.starts_with("https://") || u.starts_with("http://")) && !u.contains(char::is_whitespace)).ok_or("There is no web page for it.")?;
            self.outside("web", &url, || win::shell_open(&url, None, "open"))
        };
        let item = || -> Result<Target, String> {
            let scans = lock(&self.scans);
            scans.get(&w.scan.unwrap_or(0)).and_then(|s| s.items.get(w.item.unwrap_or(usize::MAX))).map(|i| i.target.clone()).ok_or("Search again first.".into())
        };
        let folder = |path: &Path| -> Result<Json, String> {
            let select = !path.is_dir();
            let shown = path.display().to_string();
            if select && !path.exists() { return Err("This folder is gone.".into()) }
            self.outside("folder", &shown, || if select { win::shell_open("explorer.exe", Some(&format!("/select,\"{shown}\"")), "open") } else { win::shell_open(&shown, None, "explore") })
        };
        match w.what.as_str() {
            "website" => address(self.program(&w.program)?.website),
            "help" => address(self.program(&w.program)?.help),
            "updates" => address(self.program(&w.program)?.updates),
            "search" => {
                let coded: String = w.text.trim().bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
                address(Some(format!("https://www.google.com/search?q={coded}")))
            }
            "folder" => folder(&self.program(&w.program)?.location.ok_or("This program didn't say where it is.")?),
            "start-folder" => folder(&self.start(&w.start.unwrap_or_default())?.exe.ok_or("It has no program file.")?),
            "app-folder" => { let id = w.app.unwrap_or_default(); folder(&store::list(&self.places)?.into_iter().find(|a| a.id == id).and_then(|a| a.location).ok_or("This app didn't say where it is.")?) }
            "app-store" => {
                let id = w.app.unwrap_or_default();
                let family = store::list(&self.places)?.into_iter().find(|a| a.id == id).ok_or("This app is gone.")?.family;
                let url = format!("ms-windows-store://pdp/?PFN={family}");
                self.outside("store", &url, || win::shell_open(&url, None, "open"))
            }
            "registry" => self.registry_editor(&self.program(&w.program)?.reg_key),
            "item" => match item()? {
                Target::Path { path } => folder(&path),
                Target::Key { key } | Target::Value { key, .. } => self.registry_editor(&key),
            },
            _ => Err("unknown thing to open".into()),
        }
    }

    /// The Registry Editor opens at the key it was at last, so that note is changed first.
    fn registry_editor(&self, key: &KeyPath) -> Result<Json, String> {
        let full = format!("Computer\\{}", key.shown().replacen("HKCU", "HKEY_CURRENT_USER", 1).replacen("HKLM", "HKEY_LOCAL_MACHINE", 1));
        self.reg.write(&KeyPath::new(Hive::User, r"Software\Microsoft\Windows\CurrentVersion\Applets\Regedit")).and_then(|k| k.set_value("LastKey", &full)).map_err(|e| e.to_string())?;
        self.outside("registry", &full, || win::shell_open("regedit.exe", None, "open"))
    }
}
