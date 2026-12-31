//! Finding what a program left behind. Every find carries the reason it was picked and whether that is certain.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};

use crate::names::{Names, plain, publisher_names};
use crate::places::{Places, is_inside, key_of};
use crate::programs::Program;
use crate::reg::{HIVES, Hive, KeyPath, Registry, as_text};
use crate::safety::{self, Other};
use crate::win;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Depth { Quick, Normal, Deep }

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Target {
    Path { path: PathBuf },
    Key { key: KeyPath },
    Value { key: KeyPath, name: String },
}

impl Target {
    pub fn shown(&self) -> String {
        match self {
            Target::Path { path } => path.display().to_string(),
            Target::Key { key } => key.shown(),
            Target::Value { key, name } => format!("{} : {name}", key.shown()),
        }
    }
    pub fn block(&self, places: &Places, others: &[Other]) -> Option<String> {
        match self {
            Target::Path { path } => safety::path_block(path, places, others),
            Target::Key { key } => safety::key_block(key, others),
            Target::Value { key, name } => safety::value_block(key, name),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub index: usize,
    pub target: Target,
    pub shown: String,
    /// "folder", "file", "shortcut", "key" or "value"
    pub kind: &'static str,
    pub reason: String,
    pub sure: bool,
    /// Something to know before ticking it
    pub note: Option<String>,
    pub bytes: u64,
    pub files: u64,
    /// The program it was found for
    pub program: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Blocked {
    pub shown: String,
    pub why: String,
}

/// What to look for.
pub struct Subject {
    pub name: String,
    pub names: Names,
    pub publishers: Vec<String>,
    pub location: Option<PathBuf>,
    pub key: Option<KeyPath>,
    pub exes: Vec<String>,
}

impl Subject {
    pub fn of(p: &Program) -> Subject {
        Subject {
            name: p.name.clone(),
            names: p.names(),
            publishers: publisher_names(&p.publisher),
            exes: p.location.as_ref().map(|l| exes_in(l)).unwrap_or_default().into_iter().chain(p.main_exe.iter().filter_map(|e| e.file_name()).map(|n| n.to_string_lossy().to_lowercase())).collect(),
            location: p.location.clone(),
            key: Some(p.reg_key.clone()),
        }
    }

    /// For a program that isn't in the list: only what the user typed.
    pub fn typed(name: &str, folder: Option<PathBuf>) -> Subject {
        let leaf = folder.as_ref().and_then(|f| f.file_name()).map(|n| n.to_string_lossy().to_string());
        Subject {
            name: name.trim().to_string(),
            names: Names::new(name, None, leaf.as_deref(), None, &[]),
            publishers: vec![],
            exes: folder.as_ref().map(|l| exes_in(l)).unwrap_or_default(),
            location: folder,
            key: None,
        }
    }
}

fn exes_in(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir).map(|d| d.flatten().map(|e| e.file_name().to_string_lossy().to_lowercase()).filter(|n| n.ends_with(".exe")).take(60).collect()).unwrap_or_default()
}

pub struct Search<'a> {
    pub places: &'a Places,
    pub reg: &'a Registry,
    pub others: &'a [Program],
    pub keep: &'a [String],
    pub cancel: &'a AtomicBool,
    pub step: &'a dyn Fn(&str),
}

#[derive(Default)]
pub struct Found {
    pub items: Vec<Item>,
    pub blocked: Vec<Blocked>,
}

struct Finder<'a> {
    s: &'a Search<'a>,
    it: &'a Subject,
    safe_others: Vec<Other>,
    /// The other programs with the names their folders and keys may have. Worked out once, because it reads the disk.
    other_names: Vec<(String, Names)>,
    seen: HashSet<String>,
    found: Found,
}

type Step<'a> = fn(&mut Finder<'a>);

pub fn find<'a>(search: &'a Search<'a>, subject: &'a Subject, depth: Depth) -> Found {
    let _com = win::Com::new();
    let mut f = Finder { s: search, it: subject, safe_others: search.others.iter().map(Program::as_other).collect(), other_names: search.others.iter().map(|o| (o.name.clone(), o.names())).collect(), seen: HashSet::new(), found: Found::default() };
    let steps: [(Depth, &str, Step<'a>); 12] = [
        (Depth::Quick, "Its own folder and list entry", Finder::own_places),
        (Depth::Quick, "Shortcuts", Finder::shortcuts),
        (Depth::Quick, "Programs that start with Windows", Finder::startup),
        (Depth::Quick, "Settings folders", Finder::named_folders),
        (Depth::Quick, "Registry settings", Finder::named_keys),
        (Depth::Normal, "The maker's folders", Finder::maker),
        (Depth::Normal, "Services", Finder::services),
        (Depth::Normal, "File types it opened", Finder::classes),
        (Depth::Normal, "Traces in Windows", Finder::traces),
        (Depth::Deep, "Parts it shared with Windows", Finder::components),
        (Depth::Deep, "Firewall rules", Finder::firewall),
        (Depth::Deep, "A closer look everywhere", Finder::everywhere),
    ];
    for (from, text, step) in steps {
        if depth >= from && !search.cancel.load(Ordering::Relaxed) {
            (search.step)(text);
            step(&mut f);
        }
    }
    f.finish()
}

impl Finder<'_> {
    // ---------- keeping finds ----------

    fn add(&mut self, target: Target, reason: String, sure: bool, note: Option<String>) {
        let shown = target.shown();
        let id = shown.to_lowercase();
        if self.seen.contains(&id) || self.s.keep.iter().any(|k| k.eq_ignore_ascii_case(&shown)) {
            return;
        }
        self.seen.insert(id);
        if let Some(why) = target.block(self.s.places, &self.safe_others) {
            self.found.blocked.push(Blocked { shown, why });
            return;
        }
        let (kind, bytes, files) = match &target {
            Target::Path { path } if path.is_dir() => { let (b, n) = weigh(path, self.s.cancel); ("folder", b, n) }
            Target::Path { path } => {
                let link = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk"));
                (if link { "shortcut" } else { "file" }, path.metadata().map_or(0, |m| m.len()), 1)
            }
            Target::Key { .. } => ("key", 0, 0),
            Target::Value { .. } => ("value", 0, 0),
        };
        let index = self.found.items.len();
        self.found.items.push(Item { index, target, shown, kind, reason, sure, note, bytes, files, program: self.it.name.clone() });
    }

    fn path(&mut self, path: PathBuf, reason: &str, sure: bool, note: Option<String>) {
        if path.symlink_metadata().is_ok() { self.add(Target::Path { path }, reason.into(), sure, note) }
    }
    fn key(&mut self, key: KeyPath, reason: &str, sure: bool, note: Option<String>) {
        if self.s.reg.exists(&key) { self.add(Target::Key { key }, reason.into(), sure, note) }
    }
    fn value(&mut self, key: &KeyPath, name: &str, reason: &str, sure: bool) {
        self.add(Target::Value { key: key.clone(), name: name.into() }, reason.into(), sure, None)
    }

    /// What lies inside a found folder or key goes with it, so it isn't listed twice. A certain find stays
    /// listed when the folder around it is only a maybe.
    fn finish(mut self) -> Found {
        let all = self.found.items.clone();
        self.found.items.retain(|i| !all.iter().any(|a| (a.sure || !i.sure) && a.index != i.index && holds(&a.target, &i.target)));
        self.found
    }

    // ---------- comparing ----------

    /// The text names a file inside the install folder.
    fn points_here(&self, text: &str) -> bool {
        let Some(l) = &self.it.location else { return false };
        let (text, folder) = (win::expand(text).to_lowercase().replace('/', "\\"), key_of(l));
        text.match_indices(&folder).any(|(i, _)| matches!(text.as_bytes().get(i + folder.len()), None | Some(b'\\' | b'"' | b',' | b' ' | b';' | b'|')))
            && !self.others_inside(&text)
    }
    fn others_inside(&self, text: &str) -> bool {
        self.safe_others.iter().filter_map(|o| o.location.as_ref()).map(|l| key_of(l) + "\\").any(|l| text.contains(&l))
    }

    /// Another installed program that goes by this name too.
    fn shared_with(&self, plain_name: &str) -> Option<String> {
        self.other_names.iter().find(|(_, n)| n.knows(plain_name)).map(|(name, _)| format!("{name} may use it too"))
    }
    fn maker_is_here(&self) -> Option<&Program> {
        self.s.others.iter().find(|o| publisher_names(&o.publisher).iter().any(|p| self.it.publishers.contains(p)))
    }

    /// How a folder or key name fits this program: the reason, if it is certain, and a note.
    fn fits(&self, name: &str, what: &str) -> Option<(String, bool, Option<String>)> {
        let p = plain(name);
        let cleaned = plain(&crate::names::clean(name));
        // "Notepad++" starts with "Notepad", but it is the exact name of another program.
        if !self.it.names.strict.contains(&p) && self.other_names.iter().any(|(_, n)| n.strict.contains(&p)) {
            return None;
        }
        let shared = self.shared_with(&p);
        if self.it.names.strict.contains(&p) {
            Some((format!("{what} has the name of the program"), shared.is_none(), shared))
        } else if self.it.names.strict.contains(&cleaned) {
            Some((format!("{what} has the name of the program with a version"), false, shared))
        } else if self.it.names.loose.contains(&p) {
            Some((format!("{what} has the name of one of its files"), false, shared))
        } else if self.it.names.starts(&p) {
            Some((format!("{what} starts with the name of the program"), false, shared))
        } else {
            None
        }
    }

    fn data_roots(&self) -> Vec<PathBuf> {
        let p = self.s.places;
        let mut v = vec![p.roaming.clone(), p.local.clone(), p.local_low.clone(), p.local.join("Programs"), p.program_data.clone(), p.program_files.clone(), p.program_files_x86.clone(), p.temp.clone()];
        v.dedup();
        v
    }

    // ---------- quick ----------

    fn own_places(&mut self) {
        if let Some(l) = self.it.location.clone() {
            // The folder must look like this program's: its name is in the path, or its uninstaller lived there.
            let known = l.components().any(|c| self.it.names.knows(&plain(&c.as_os_str().to_string_lossy())) || self.it.names.starts(&plain(&c.as_os_str().to_string_lossy())))
                || l.components().any(|c| self.it.publishers.contains(&plain(&c.as_os_str().to_string_lossy())));
            let note = (!known).then(|| "The folder has another name, so look inside before you tick it".to_string());
            self.path(l, "The program was installed here", known, note);
        }
        if let Some(k) = self.it.key.clone() {
            self.key(k, "Its entry in Windows' list of programs", true, None);
        }
    }

    fn shortcuts(&mut self) {
        let p = self.s.places;
        for root in [&p.start_menu, &p.common_start_menu, &p.desktop, &p.public_desktop] {
            let deep = if root == &p.start_menu || root == &p.common_start_menu { 3 } else { 0 };
            for (folder, links) in folders_with_links(root, deep) {
                let here: Vec<&PathBuf> = links.iter().filter(|l| win::shortcut_target(l).is_some_and(|(t, a)| self.points_here(&t.to_string_lossy()) || self.points_here(&a))).collect();
                let whole = !here.is_empty() && folder != *root && std::fs::read_dir(&folder).is_ok_and(|d| d.flatten().count() == here.len());
                if whole {
                    self.path(folder, "Start menu folder with only its shortcuts", true, None);
                } else {
                    here.into_iter().cloned().collect::<Vec<_>>().into_iter().for_each(|l| self.path(l, "Shortcut to the program", true, None));
                }
            }
        }
    }

    fn startup(&mut self) {
        for (key, name, command) in crate::startup::run_values(self.s.reg) {
            if self.points_here(&command) {
                self.value(&key, &name, "Starts the program with Windows", true);
                for approved in crate::startup::approved_keys(key.hive) {
                    if self.s.reg.open(&approved).is_ok_and(|k| k.get_raw_value(&name).is_ok()) {
                        self.value(&approved, &name, "Windows' note about that start", true);
                    }
                }
            }
        }
        for hive in [Hive::User, Hive::Machine, Hive::Machine32] {
            let root = KeyPath::new(hive, r"Software\Microsoft\Windows\CurrentVersion\App Paths");
            for name in self.s.reg.children(&root) {
                let k = root.join(&name);
                if self.s.reg.text(&k, "").is_some_and(|t| self.points_here(&t)) {
                    self.key(k, "Tells Windows where the program is", true, None);
                }
            }
        }
    }

    fn named_folders(&mut self) {
        for root in self.data_roots() {
            for name in folders(&root) {
                let here = root.join(&name);
                if self.it.publishers.contains(&plain(&name)) && !self.it.names.strict.contains(&plain(&name)) {
                    for inner in folders(&here) {
                        if let Some((why, sure, note)) = self.fits(&inner, "The folder").filter(|f| f.1) {
                            self.path(here.join(&inner), &format!("{why}, in its maker's folder"), sure, note);
                        }
                    }
                } else if let Some((why, sure, note)) = self.fits(&name, "The folder").filter(|f| f.1) {
                    self.path(here, &why, sure, note);
                }
            }
        }
    }

    fn named_keys(&mut self) {
        for hive in HIVES {
            let root = KeyPath::new(hive, "Software");
            for name in self.s.reg.children(&root) {
                let here = root.join(&name);
                if self.it.publishers.contains(&plain(&name)) && !self.it.names.strict.contains(&plain(&name)) {
                    for inner in self.s.reg.children(&here) {
                        if let Some((why, sure, note)) = self.fits(&inner, "The key").filter(|f| f.1) {
                            self.key(here.join(&inner), &format!("{why}, under its maker's name"), sure, note);
                        }
                    }
                } else if let Some((why, sure, note)) = self.fits(&name, "The key").filter(|f| f.1) {
                    self.key(here, &why, sure, note);
                }
            }
        }
    }

    // ---------- normal ----------

    fn maker(&mut self) {
        let other = self.maker_is_here().map(|p| p.name.clone());
        for root in self.data_roots() {
            for name in folders(&root) {
                let here = root.join(&name);
                if self.it.publishers.contains(&plain(&name)) && other.is_none() {
                    let covered = self.only_finds_inside(&here);
                    let note = (!covered).then(|| "There is more in it than this program's things".to_string());
                    self.path(here, "Its maker's folder, and no other program of theirs is installed", covered, note);
                } else if let Some((why, sure, note)) = self.fits(&name, "The folder") {
                    self.path(here, &why, sure, note);
                }
            }
        }
        for hive in HIVES {
            let root = KeyPath::new(hive, "Software");
            for name in self.s.reg.children(&root) {
                let here = root.join(&name);
                if self.it.publishers.contains(&plain(&name)) && other.is_none() {
                    let found = |c: &String| self.seen.contains(&here.join(c).shown().to_lowercase());
                    let covered = self.s.reg.children(&here).iter().all(found) && self.s.reg.values(&here).is_empty();
                    let note = (!covered).then(|| "There is more in it than this program's things".to_string());
                    self.key(here, "Its maker's key, and no other program of theirs is installed", covered, note);
                } else if let Some((why, sure, note)) = self.fits(&name, "The key") {
                    self.key(here, &why, sure, note);
                }
            }
        }
    }

    fn only_finds_inside(&self, folder: &Path) -> bool {
        std::fs::read_dir(folder).is_ok_and(|d| d.flatten().all(|e| {
            let path = e.path();
            self.seen.contains(&path.display().to_string().to_lowercase()) || (path.is_dir() && self.only_finds_inside(&path))
        }))
    }

    fn services(&mut self) {
        let root = KeyPath::new(Hive::Machine, r"SYSTEM\CurrentControlSet\Services");
        for name in self.s.reg.children(&root) {
            let k = root.join(&name);
            if self.s.reg.text(&k, "ImagePath").is_some_and(|t| self.points_here(t.trim_start_matches(r"\??\"))) {
                self.key(k, "A background service of the program", true, None);
            }
        }
    }

    fn classes(&mut self) {
        let skip = ["clsid", "interface", "typelib", "local settings", "wow6432node", "installer", "appid", "activatableclasses", "extensions", "packagedcom"];
        for hive in [Hive::User, Hive::Machine] {
            let root = KeyPath::new(hive, r"Software\Classes");
            for name in self.s.reg.children(&root) {
                if self.s.cancel.load(Ordering::Relaxed) { return }
                if name.starts_with('.') || skip.contains(&name.to_lowercase().as_str()) { continue }
                let k = root.join(&name);
                if self.opens_here(&k) {
                    self.key(k, "A file type that opens with the program", true, None);
                }
            }
            let apps = root.join("Applications");
            for name in self.s.reg.children(&apps) {
                let k = apps.join(&name);
                if self.opens_here(&k) {
                    self.key(k, "Lists the program under Open with", true, None);
                }
            }
        }
        for hive in [Hive::User, Hive::Machine] {
            let k = KeyPath::new(hive, r"Software\RegisteredApplications");
            for (name, value) in self.s.reg.values(&k) {
                let there = as_text(&value).map(|t| KeyPath::new(hive, t.trim_start_matches('\\')));
                let ours = there.is_some_and(|t| self.seen.iter().any(|s| t.shown().to_lowercase().starts_with(&format!("{s}\\"))));
                if ours || self.it.names.strict.contains(&plain(&name)) && self.shared_with(&plain(&name)).is_none() {
                    self.value(&k, &name, "Offers the program as a default app", ours);
                }
            }
        }
    }

    fn opens_here(&self, class: &KeyPath) -> bool {
        self.s.reg.children(&class.join("shell")).iter().any(|verb| self.s.reg.text(&class.join(&format!("shell\\{verb}\\command")), "").is_some_and(|c| self.points_here(&c)))
    }

    fn traces(&mut self) {
        let dumps = self.s.places.local.join("CrashDumps");
        for e in std::fs::read_dir(&dumps).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().to_lowercase();
            if self.it.exes.iter().any(|x| name.starts_with(&format!("{x}."))) {
                self.path(e.path(), "A crash report of the program", true, None);
            }
        }
        let user = |p: &str| KeyPath::new(Hive::User, p);
        for (key, why) in [
            (user(r"Software\Classes\Local Settings\Software\Microsoft\Windows\Shell\MuiCache"), "Windows' note of the program's name"),
            (user(r"Software\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\Compatibility Assistant\Store"), "Windows' note that it was started"),
            (user(r"Software\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\Layers"), "Its compatibility setting"),
        ] {
            for (name, _) in self.s.reg.values(&key) {
                if self.points_here(&name) {
                    self.value(&key, &name, why, true);
                }
            }
        }
    }

    // ---------- deep ----------

    fn components(&mut self) {
        for (hive, path) in [
            (Hive::User, r"Software\Classes\CLSID"), (Hive::Machine, r"Software\Classes\CLSID"), (Hive::Machine, r"Software\Classes\WOW6432Node\CLSID"), (Hive::User, r"Software\Classes\WOW6432Node\CLSID"),
        ] {
            let root = KeyPath::new(hive, path);
            for name in self.s.reg.children(&root) {
                if self.s.cancel.load(Ordering::Relaxed) { return }
                let k = root.join(&name);
                if ["InprocServer32", "LocalServer32"].iter().any(|s| self.s.reg.text(&k.join(s), "").is_some_and(|t| self.points_here(&t))) {
                    self.key(k, "A part of the program that others could load", true, None);
                }
            }
        }
        for (hive, path) in [(Hive::User, r"Software\Classes\TypeLib"), (Hive::Machine, r"Software\Classes\TypeLib")] {
            let root = KeyPath::new(hive, path);
            for name in self.s.reg.children(&root) {
                let k = root.join(&name);
                let here = self.s.reg.children(&k).iter().any(|v| self.s.reg.text(&k.join(v).join("HELPDIR"), "").is_some_and(|t| self.points_here(&t)));
                if here {
                    self.key(k, "Describes a part of the program", true, None);
                }
            }
        }
    }

    fn firewall(&mut self) {
        let k = KeyPath::new(Hive::Machine, r"SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy\FirewallRules");
        for (name, value) in self.s.reg.values(&k) {
            if as_text(&value).is_some_and(|t| t.split('|').filter_map(|p| p.strip_prefix("App=")).any(|p| self.points_here(p))) {
                self.value(&k, &name, "A firewall rule for the program", true);
            }
        }
    }

    fn everywhere(&mut self) {
        for root in self.data_roots() {
            for top in folders(&root) {
                self.walk(&root.join(top), 2);
            }
        }
        for hive in HIVES {
            let root = KeyPath::new(hive, "Software");
            for top in self.s.reg.children(&root) {
                if !["classes", "microsoft", "policies", "wow6432node"].contains(&top.to_lowercase().as_str()) {
                    self.walk_keys(&root.join(&top), 3);
                }
            }
        }
    }

    fn walk(&mut self, folder: &Path, deeper: u32) {
        if deeper == 0 || self.s.cancel.load(Ordering::Relaxed) || safety::path_block(folder, self.s.places, &self.safe_others).is_some() {
            return;
        }
        for name in folders(folder) {
            let here = folder.join(&name);
            if self.it.names.strict.contains(&plain(&name)) {
                let note = Some(format!("It is inside {}, so another program may use it", folder.file_name().unwrap_or_default().to_string_lossy()));
                self.path(here, "The folder has the name of the program", false, note);
            } else {
                self.walk(&here, deeper - 1);
            }
        }
    }

    fn walk_keys(&mut self, key: &KeyPath, deeper: u32) {
        if deeper == 0 || self.s.cancel.load(Ordering::Relaxed) || safety::key_block(key, &self.safe_others).is_some() {
            return;
        }
        for (name, value) in self.s.reg.values(key) {
            if !name.is_empty() && as_text(&value).is_some_and(|t| self.points_here(&t)) {
                self.value(key, &name, "It points into the program's folder", false);
            }
        }
        for name in self.s.reg.children(key) {
            let here = key.join(&name);
            if self.it.names.strict.contains(&plain(&name)) {
                self.key(here, "The key has the name of the program", false, Some(format!("It is under {}, so another program may use it", key.leaf())));
            } else {
                self.walk_keys(&here, deeper - 1);
            }
        }
    }
}

/// True when removing `outer` also removes `inner`.
fn holds(outer: &Target, inner: &Target) -> bool {
    match (outer, inner) {
        (Target::Path { path: o }, Target::Path { path: i }) => key_of(o) != key_of(i) && is_inside(i, o),
        (Target::Key { key: o }, Target::Key { key: i }) => !o.path.eq_ignore_ascii_case(&i.path) && i.same_or_under(o),
        (Target::Key { key: o }, Target::Value { key: i, .. }) => i.same_or_under(o),
        _ => false,
    }
}

fn folders(root: &Path) -> Vec<String> {
    std::fs::read_dir(root).map(|d| d.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.file_name().to_string_lossy().to_string()).collect()).unwrap_or_default()
}

fn folders_with_links(root: &Path, deeper: u32) -> Vec<(PathBuf, Vec<PathBuf>)> {
    let Ok(dir) = std::fs::read_dir(root) else { return vec![] };
    let (mut links, mut out) = (vec![], vec![]);
    for e in dir.flatten() {
        let (path, kind) = (e.path(), e.file_type());
        if kind.as_ref().is_ok_and(|t| t.is_dir()) && deeper > 0 {
            out.extend(folders_with_links(&path, deeper - 1));
        } else if path.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")) {
            links.push(path);
        }
    }
    out.push((root.to_path_buf(), links));
    out
}

/// Bytes and number of files in a folder. Links to other places aren't followed.
pub fn weigh(folder: &Path, cancel: &AtomicBool) -> (u64, u64) {
    let (mut bytes, mut files, mut todo) = (0, 0, vec![folder.to_path_buf()]);
    while let Some(dir) = todo.pop() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        for e in std::fs::read_dir(crate::places::long(&dir)).into_iter().flatten().flatten() {
            match e.file_type() {
                Ok(t) if t.is_dir() => todo.push(e.path()),
                Ok(t) if t.is_file() => { bytes += e.metadata().map_or(0, |m| m.len()); files += 1 }
                _ => {}
            }
        }
    }
    (bytes, files)
}
