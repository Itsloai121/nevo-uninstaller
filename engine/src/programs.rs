//! The list of installed programs, read from the same registry keys Windows' own list uses.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::names::{Names, plain, publisher_names};
use crate::places::{Places, is_inside, key_of};
use crate::reg::{HIVES, Hive, KeyPath, Registry};
use crate::safety::Other;
use crate::win;

pub const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";

#[derive(Clone, Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Program {
    pub id: String,
    pub name: String,
    pub version: String,
    pub publisher: String,
    /// "2026-03-02", or empty when the program didn't say
    pub installed: String,
    pub bytes: Option<u64>,
    pub location: Option<PathBuf>,
    pub all_users: bool,
    /// "program", "system" or "update"
    pub kind: &'static str,
    pub broken: bool,
    pub msi: bool,
    pub has_quiet: bool,
    pub can_change: bool,
    /// Seconds since 1970
    pub last_opened: Option<i64>,
    pub website: Option<String>,
    pub help: Option<String>,
    pub updates: Option<String>,
    pub comment: Option<String>,
    pub command: String,
    pub key: String,
    #[serde(skip)]
    pub quiet: Option<String>,
    #[serde(skip)]
    pub change: Option<String>,
    #[serde(skip)]
    pub icon: Option<String>,
    #[serde(skip)]
    pub main_exe: Option<PathBuf>,
    #[serde(skip)]
    pub reg_key: KeyPath,
}

impl Program {
    pub fn as_other(&self) -> Other {
        Other { name: self.name.clone(), location: self.location.clone(), key: self.reg_key.clone() }
    }

    pub fn names(&self) -> Names {
        let folder = self.location.as_ref().and_then(|l| l.file_name()).map(|n| n.to_string_lossy().to_string());
        let main = self.main_exe.as_ref().and_then(|e| e.file_stem()).map(|n| n.to_string_lossy().to_string());
        Names::new(&self.name, Some(self.reg_key.leaf()), folder.as_deref(), main.as_deref(), &self.exe_names())
    }

    /// Program files at the top of the install folder. Helpers and uninstallers are left out.
    fn exe_names(&self) -> Vec<String> {
        let Some(l) = &self.location else { return vec![] };
        let Ok(dir) = std::fs::read_dir(l) else { return vec![] };
        dir.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("exe"))).filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().to_string())).filter(|n| !is_helper(n)).take(40).collect()
    }
}

/// Program files that nearly every program ships, so their name says nothing.
fn is_helper(stem: &str) -> bool {
    let s = stem.to_lowercase();
    ["unins", "setup", "install", "update", "crash", "report", "helper", "vcredist", "vc_redist", "dotnet", "elevat", "7z", "ffmpeg", "python", "node"].iter().any(|w| s.contains(w))
}

pub fn list(places: &Places, reg: &Registry) -> Vec<Program> {
    let opened = last_opened(reg);
    let mut out: Vec<Program> = vec![];
    for hive in HIVES {
        let root = KeyPath::new(hive, UNINSTALL);
        for name in reg.children(&root) {
            if let Some(p) = read(places, reg, root.join(&name), &opened) {
                // Some 32-bit keys mirror a 64-bit one.
                if !out.iter().any(|o| o.reg_key.leaf() == p.reg_key.leaf() && o.name == p.name && o.command == p.command) {
                    out.push(p);
                }
            }
        }
    }
    out.sort_by_key(|p| p.name.to_lowercase());
    out
}

fn read(places: &Places, reg: &Registry, key: KeyPath, opened: &HashMap<String, i64>) -> Option<Program> {
    let text = |n: &str| reg.text(&key, n);
    let name = text("DisplayName")?;
    let command = text("UninstallString").unwrap_or_default();
    let msi = reg.number(&key, "WindowsInstaller") == Some(1) || (command.to_lowercase().contains("msiexec") && product_code(key.leaf()).is_some());
    let is_update = text("ParentKeyName").is_some() || text("ReleaseType").is_some_and(|r| ["update", "hotfix", "security update", "service pack"].contains(&r.to_lowercase().as_str()));
    let is_system = reg.number(&key, "SystemComponent") == Some(1) || (command.is_empty() && text("QuietUninstallString").is_none() && !msi);
    let icon = text("DisplayIcon");
    let exe = program_file(&win::expand(&command));
    let icon_exe = icon.as_deref().map(|i| PathBuf::from(win::expand(i.rsplit_once(',').filter(|(_, n)| n.trim().parse::<i32>().is_ok()).map_or(i, |(f, _)| f).trim_matches(['"', ' ']))));
    let location = location(places, text("InstallLocation"), icon_exe.as_deref(), exe.as_deref());
    let main_exe = icon_exe.filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("exe")) && !is_helper(&p.file_stem().unwrap_or_default().to_string_lossy()));
    let last = location.as_ref().and_then(|l| {
        let l = key_of(l) + "\\";
        opened.iter().filter(|(p, _)| p.starts_with(&l)).map(|(_, t)| *t).max()
    });
    let quiet = text("QuietUninstallString").or_else(|| msi.then(|| msi_command(key.leaf(), true)).flatten());
    let web = |n: &str| text(n).filter(|u| u.starts_with("http://") || u.starts_with("https://"));
    Some(Program {
        id: key.shown(),
        version: text("DisplayVersion").unwrap_or_default(),
        publisher: text("Publisher").unwrap_or_default(),
        installed: text("InstallDate").and_then(|d| date(&d)).unwrap_or_default(),
        bytes: reg.number(&key, "EstimatedSize").filter(|&k| k > 0).map(|k| k as u64 * 1024),
        all_users: key.hive != Hive::User,
        kind: if is_update { "update" } else if is_system { "system" } else { "program" },
        broken: !msi && exe.as_ref().is_some_and(|e| e.is_absolute() && !e.exists()),
        has_quiet: quiet.is_some(),
        can_change: reg.number(&key, "NoModify") != Some(1) && text("ModifyPath").is_some(),
        change: text("ModifyPath"),
        last_opened: last,
        website: web("URLInfoAbout"),
        help: web("HelpLink"),
        updates: web("URLUpdateInfo"),
        comment: text("Comments"),
        command: if msi { msi_command(key.leaf(), false).unwrap_or(command) } else { command },
        key: key.shown(),
        icon,
        reg_key: key,
        name, location, msi, quiet, main_exe,
    })
}

/// "20260302" becomes "2026-03-02". Anything that isn't a date is dropped.
fn date(text: &str) -> Option<String> {
    let t = text.trim();
    if t.len() != 8 || !t.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (y, m, d): (u32, u32, u32) = (t[..4].parse().ok()?, t[4..6].parse().ok()?, t[6..].parse().ok()?);
    ((1990..2200).contains(&y) && (1..=12).contains(&m) && (1..=31).contains(&d)).then(|| format!("{y}-{m:02}-{d:02}"))
}

fn product_code(text: &str) -> Option<&str> {
    let hex = |c: char| c.is_ascii_hexdigit() || c == '-';
    (text.len() == 38 && text.starts_with('{') && text.ends_with('}') && text[1..37].chars().all(hex)).then_some(text)
}

/// Always a real uninstall (/X). Some programs register a repair (/I) instead.
fn msi_command(code: &str, quiet: bool) -> Option<String> {
    product_code(code).map(|c| format!("MsiExec.exe /X{c}{}", if quiet { " /passive /norestart" } else { "" }))
}

/// The program file at the start of a command, also when it has spaces but no quotes.
pub fn program_file(command: &str) -> Option<PathBuf> {
    let c = command.trim();
    if let Some(rest) = c.strip_prefix('"') {
        return rest.split_once('"').map(|(p, _)| PathBuf::from(p));
    }
    let cuts: Vec<usize> = c.match_indices(' ').map(|(i, _)| i).chain([c.len()]).collect();
    for end in &cuts {
        let p = Path::new(&c[..*end]);
        if p.is_file() || p.with_extension("exe").is_file() && p.extension().is_none() {
            return Some(p.to_path_buf());
        }
    }
    let lower = c.to_ascii_lowercase();
    if let Some(i) = lower.find(".exe") {
        return Some(PathBuf::from(&c[..i + 4]));
    }
    (!c.is_empty()).then(|| PathBuf::from(&c[..cuts[0]]))
}

/// The install folder. When the program doesn't name one, the folder of its icon or uninstaller is used,
/// but never a folder that Windows or several programs share.
fn location(places: &Places, given: Option<String>, icon: Option<&Path>, uninstaller: Option<&Path>) -> Option<PathBuf> {
    let clean = |p: &str| PathBuf::from(win::expand(p.trim().trim_matches('"')).trim_end_matches('\\'));
    let candidates = given.map(|g| clean(&g)).into_iter().chain([icon, uninstaller].into_iter().flatten().filter_map(|p| p.parent().map(Path::to_path_buf)));
    for c in candidates {
        let shared = is_inside(&c, &places.windows) || is_inside(&c, &places.program_data.join("Package Cache")) || is_inside(&c, &places.temp) || is_inside(&c, &places.program_files.join("Common Files"));
        if c.is_absolute() && !shared && crate::safety::path_block(&c, places, &[]).is_none() {
            return Some(c);
        }
    }
    None
}

/// Windows notes when a program was last opened from the Start menu or a folder. The names are written with
/// every letter moved 13 places, and some folders are written as a code.
fn last_opened(reg: &Registry) -> HashMap<String, i64> {
    let root = KeyPath::new(Hive::User, r"Software\Microsoft\Windows\CurrentVersion\Explorer\UserAssist");
    let folders = [
        ("{6D809377-6AF0-444B-8957-A3773F02200E}", "ProgramW6432"), ("{7C5A40EF-A0FB-4BFC-874A-C0F2E0B9FA8E}", "ProgramFiles(x86)"),
        ("{905E63B6-C1BF-494E-B29C-65B732D3D21A}", "ProgramFiles"), ("{F1B32785-6FBA-4FCF-9D55-7B8E7F157091}", "LOCALAPPDATA"), ("{3EB685DB-65F9-4CF6-A03A-E3EF65729F3D}", "APPDATA"),
    ];
    let mut out = HashMap::new();
    for guid in reg.children(&root) {
        for (name, value) in reg.values(&root.join(&guid).join("Count")) {
            let mut path: String = name.chars().map(|c| match c {
                'a'..='z' => (((c as u8 - b'a' + 13) % 26) + b'a') as char,
                'A'..='Z' => (((c as u8 - b'A' + 13) % 26) + b'A') as char,
                _ => c,
            }).collect();
            for (code, variable) in folders {
                if let (Some(rest), Ok(folder)) = (path.strip_prefix(code), std::env::var(variable)) {
                    path = format!("{folder}{rest}");
                }
            }
            if value.bytes.len() >= 68 && path.contains(":\\") {
                let time = u64::from_le_bytes(value.bytes[60..68].try_into().unwrap_or_default());
                if let Some(t) = win::unix_time(time) {
                    let old = out.entry(path.to_lowercase()).or_insert(t);
                    *old = t.max(*old);
                }
            }
        }
    }
    out
}

/// The installed program a program file belongs to: the one with the longest folder around it.
pub fn owner<'a>(list: &'a [Program], exe: &Path) -> Option<&'a Program> {
    let by_folder = list.iter().filter(|p| p.location.as_ref().is_some_and(|l| is_inside(exe, l))).max_by_key(|p| p.location.as_ref().map_or(0, |l| l.as_os_str().len()));
    by_folder.or_else(|| {
        let maker = win::file_detail(exe, "CompanyName").map(|c| publisher_names(&c)).unwrap_or_default();
        let name = plain(&win::file_detail(exe, "ProductName")?);
        list.iter().find(|p| p.names().strict.contains(&name) && publisher_names(&p.publisher).iter().any(|n| maker.contains(n)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_program_in_a_command() {
        for (command, exe) in [
            (r#""C:\Program Files\Foo\unins000.exe" /SILENT"#, r"C:\Program Files\Foo\unins000.exe"),
            (r"C:\Program Files\Not There\unins.exe /S _?=C:\x", r"C:\Program Files\Not There\unins.exe"),
            (r"MsiExec.exe /X{0}", "MsiExec.exe"), (r"C:\Windows\System32\cmd.exe /c x", r"C:\Windows\System32\cmd.exe"),
        ] {
            assert_eq!(program_file(command), Some(PathBuf::from(exe)));
        }
        assert_eq!(program_file("  "), None);
    }

    #[test]
    fn repair_commands_become_uninstall_commands() {
        let code = "{12345678-ABCD-1234-ABCD-1234567890AB}";
        assert_eq!(msi_command(code, false).unwrap(), format!("MsiExec.exe /X{code}"));
        assert_eq!(msi_command("{not a code}", false), None);
    }

    #[test]
    fn dates_must_be_dates() {
        assert_eq!(date("20260302").as_deref(), Some("2026-03-02"));
        for bad in ["2026-03-02", "20261302", "00000000", "", "١٢٣٤٥٦٧٨"] {
            assert_eq!(date(bad), None);
        }
    }

    #[test]
    fn shared_folders_are_no_install_folder() {
        let p = Places::real().unwrap();
        let at = |s: &str| location(&p, Some(s.into()), None, None);
        for bad in [r"C:\", r"C:\Program Files", r"C:\Windows\Installer", "Foo", ""] {
            assert_eq!(at(bad), None, "{bad}");
        }
        assert_eq!(at("\"C:\\Program Files\\Foo\\\""), Some(PathBuf::from(r"C:\Program Files\Foo")));
    }
}
