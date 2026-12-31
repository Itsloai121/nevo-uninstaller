//! Where things are: the real Windows folders, or the same folders inside a closed test area.
//!
//! A test area is a folder under `.test-area` plus one key under `HKCU\Software\NEVO-Test`. With one
//! active, every folder and every registry path below is moved into it, so nothing real can be reached.

use std::path::{Path, PathBuf};

use serde::Deserialize;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::*;
use windows::core::GUID;

pub struct Area {
    pub dir: PathBuf,
    pub id: String,
    /// The test wants everything for all users to need the administrator helper.
    pub locked: bool,
    /// Program names that count as running, so a test never depends on the user's own browser.
    pub running: Vec<String>,
}

#[derive(Deserialize)]
struct Marker {
    id: String,
    #[serde(default)]
    locked: bool,
    #[serde(default)]
    running: Vec<String>,
}

impl Area {
    /// Only a folder made by the tests is accepted: it lies under `.test-area` and carries a marker file.
    pub fn open(dir: &Path) -> Result<Area, String> {
        let dir = std::path::absolute(dir).map_err(|e| e.to_string())?;
        if !dir.components().any(|c| c.as_os_str() == ".test-area") {
            return Err("a test area must lie inside a folder called .test-area".into());
        }
        let text = std::fs::read_to_string(dir.join("nevo-test-area.json")).map_err(|_| "this folder isn't a test area".to_string())?;
        let marker: Marker = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        let fine = (4..=40).contains(&marker.id.len()) && marker.id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
        if !fine {
            return Err("the test area has no usable id".into());
        }
        Ok(Area { dir, id: marker.id, locked: marker.locked, running: marker.running })
    }

    pub fn registry_root(&self) -> String {
        format!("Software\\NEVO-Test\\{}", self.id)
    }

    /// The last step of things that would leave the area (opening a web page, emptying the clipboard) is written down here.
    pub fn note(&self, what: &str, detail: &str) {
        use std::io::Write;
        let line = serde_json::json!({ "what": what, "detail": detail });
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(self.dir.join("outside.jsonl")) {
            let _ = writeln!(f, "{line}");
        }
    }
}

pub struct Places {
    pub area: Option<Area>,
    pub windows: PathBuf,
    pub program_files: PathBuf,
    pub program_files_x86: PathBuf,
    pub program_data: PathBuf,
    pub profile: PathBuf,
    pub public: PathBuf,
    pub roaming: PathBuf,
    pub local: PathBuf,
    pub local_low: PathBuf,
    pub temp: PathBuf,
    pub desktop: PathBuf,
    pub public_desktop: PathBuf,
    pub start_menu: PathBuf,
    pub common_start_menu: PathBuf,
    pub startup: PathBuf,
    pub common_startup: PathBuf,
    /// Folders with the user's own work. Nothing inside them is ever a leftover.
    pub personal: Vec<PathBuf>,
    pub own_data: PathBuf,
    pub admin_data: PathBuf,
    pub own_program: PathBuf,
}

fn known(id: &GUID) -> Option<PathBuf> {
    unsafe {
        let text = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let path = text.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(text.0 as _));
        path
    }
}

impl Places {
    pub fn real() -> Result<Places, String> {
        let must = |id: &GUID, name: &str| known(id).ok_or(format!("Windows didn't say where {name} is"));
        let local = must(&FOLDERID_LocalAppData, "AppData")?;
        let program_data = must(&FOLDERID_ProgramData, "ProgramData")?;
        let program_files = must(&FOLDERID_ProgramFiles, "Program Files")?;
        let personal = [
            FOLDERID_Documents, FOLDERID_Pictures, FOLDERID_Music, FOLDERID_Videos, FOLDERID_Downloads, FOLDERID_SkyDrive,
            FOLDERID_PublicDocuments, FOLDERID_PublicPictures, FOLDERID_PublicMusic, FOLDERID_PublicVideos, FOLDERID_PublicDownloads,
        ];
        Ok(Places {
            area: None,
            windows: must(&FOLDERID_Windows, "Windows")?,
            program_files_x86: known(&FOLDERID_ProgramFilesX86).unwrap_or_else(|| program_files.clone()),
            program_files,
            profile: must(&FOLDERID_Profile, "your user folder")?,
            public: must(&FOLDERID_Public, "the public folder")?,
            roaming: must(&FOLDERID_RoamingAppData, "AppData")?,
            local_low: must(&FOLDERID_LocalAppDataLow, "AppData")?,
            temp: std::env::temp_dir(),
            desktop: must(&FOLDERID_Desktop, "the desktop")?,
            public_desktop: must(&FOLDERID_PublicDesktop, "the desktop")?,
            start_menu: must(&FOLDERID_Programs, "the Start menu")?,
            common_start_menu: must(&FOLDERID_CommonPrograms, "the Start menu")?,
            startup: must(&FOLDERID_Startup, "the Startup folder")?,
            common_startup: must(&FOLDERID_CommonStartup, "the Startup folder")?,
            personal: personal.iter().filter_map(known).collect(),
            own_data: local.join("NEVO Uninstaller"),
            admin_data: program_data.join("NEVO Uninstaller"),
            own_program: own_program(),
            local,
            program_data,
        })
    }

    pub fn inside(area: Area) -> Places {
        let at = |p: &str| area.dir.join(p);
        let roaming = at(r"Users\me\AppData\Roaming");
        let menu = r"Microsoft\Windows\Start Menu\Programs";
        Places {
            windows: at("Windows"),
            program_files: at("Program Files"),
            program_files_x86: at("Program Files (x86)"),
            program_data: at("ProgramData"),
            profile: at(r"Users\me"),
            public: at(r"Users\Public"),
            local: at(r"Users\me\AppData\Local"),
            local_low: at(r"Users\me\AppData\LocalLow"),
            temp: at(r"Users\me\AppData\Local\Temp"),
            desktop: at(r"Users\me\Desktop"),
            public_desktop: at(r"Users\Public\Desktop"),
            start_menu: roaming.join(menu),
            common_start_menu: at("ProgramData").join(menu),
            startup: roaming.join(menu).join("Startup"),
            common_startup: at("ProgramData").join(menu).join("Startup"),
            personal: ["Documents", "Pictures", "Music", "Videos", "Downloads", "OneDrive"].iter().map(|p| at(r"Users\me").join(p)).collect(),
            own_data: at("nevo-data"),
            admin_data: at("nevo-admin-data"),
            own_program: own_program(),
            roaming,
            area: Some(area),
        }
    }

    pub fn backups(&self, admin: bool) -> PathBuf {
        if admin { self.admin_data.join("Backups") } else { self.own_data.join("Backups") }
    }

    /// The last gate before anything is written or deleted. In a test area it stops everything outside it.
    pub fn may_change(&self, path: &Path) -> Result<(), String> {
        match &self.area {
            Some(area) if !is_inside(path, &area.dir) => Err(format!("{} is outside the test area", path.display())),
            _ => Ok(()),
        }
    }
}

fn own_program() -> PathBuf {
    std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_default()
}

/// Lowercase text of a path without `\\?\`, without `..` and without a slash at the end, for comparing.
pub fn key_of(path: &Path) -> String {
    let full = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let text = full.to_string_lossy().replace('/', "\\");
    let text = text.strip_prefix(r"\\?\").unwrap_or(&text);
    text.trim_end_matches('\\').to_lowercase()
}

/// True when `path` is `folder` itself or lies somewhere in it.
pub fn is_inside(path: &Path, folder: &Path) -> bool {
    let (p, f) = (key_of(path), key_of(folder));
    !f.is_empty() && (p == f || (p.starts_with(&f) && p.as_bytes().get(f.len()) == Some(&b'\\')))
}

/// Windows stops at 260 letters unless a path starts with `\\?\`.
pub fn long(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    if text.starts_with(r"\\") || text.len() < 240 { path.to_path_buf() } else { PathBuf::from(format!(r"\\?\{text}")) }
}

/// Where a path really leads when a folder on the way is a link. None when it leads where it says.
pub fn leads_to(path: &Path) -> Option<PathBuf> {
    let there = path.ancestors().skip(1).find(|a| long(a).is_dir())?;
    let real = long(there).canonicalize().ok()?.join(path.strip_prefix(there).ok()?);
    (key_of(&real) != key_of(path)).then_some(real)
}

/// True when a folder on the way to this path is a link to somewhere else.
pub fn behind_link(path: &Path) -> bool {
    path.ancestors().skip(1).any(|a| long(a).symlink_metadata().is_ok_and(|m| m.file_type().is_symlink()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inside_compares_whole_folder_names() {
        let is = |p: &str, f: &str| is_inside(Path::new(p), Path::new(f));
        assert!(is(r"C:\Program Files\Foo\a.txt", r"c:\program files\foo\"));
        assert!(is(r"C:\Program Files\Foo", r"C:\Program Files\Foo"));
        assert!(!is(r"C:\Program Files\Foobar", r"C:\Program Files\Foo"));
        assert!(!is(r"C:\Program Files\Foo\..\Bar", r"C:\Program Files\Foo"));
    }

    #[test]
    fn a_normal_folder_is_no_test_area() {
        assert!(Area::open(Path::new(r"C:\Windows")).is_err());
    }
}
