//! What must never be deleted. Asked twice: when leftovers are listed, and again right before each delete.

use std::path::{Path, PathBuf};

use crate::names::plain;
use crate::places::{Places, is_inside, key_of, leads_to};
use crate::reg::{Hive, KeyPath};

/// Another installed program, so its things are left alone.
#[derive(Clone, Debug)]
pub struct Other {
    pub name: String,
    pub location: Option<PathBuf>,
    pub key: KeyPath,
}

const WINDOWS_FOLDERS: &[&str] = &[
    "microsoft", "windows", "windowsapps", "windowspowershell", "windowsdefender", "commonfiles", "microsoftshared", "packages", "packagecache", "temp",
    "programs", "internetexplorer", "windowsnt", "modifiablewindowsapps", "referenceassemblies", "msbuild", "dotnet", "connecteddevicesplatform", "d3dscache",
    "comms", "virtualstore", "crashdumps", "startmenu", "ssh", "regid199112commicrosoft", "usoshared", "usoprivate", "softwaredistribution",
];

/// Why this file or folder may not be deleted, or None when it may. Behind a link, the place it leads to counts too.
pub fn path_block(path: &Path, places: &Places, others: &[Other]) -> Option<String> {
    place_block(path, places, others).or_else(|| place_block(&leads_to(path)?, places, others))
}

fn place_block(path: &Path, places: &Places, others: &[Other]) -> Option<String> {
    let full = key_of(path);
    if places.may_change(path).is_err() {
        return Some("it is outside the test area".into());
    }
    let parts: Vec<&str> = full.split('\\').filter(|p| !p.is_empty()).collect();
    if parts.len() < 2 || !path.is_absolute() {
        return Some("it is a whole drive".into());
    }
    if parts.contains(&"..") {
        return Some("its path isn't clear".into());
    }
    if is_inside(path, &places.windows) {
        return Some("it belongs to Windows".into());
    }
    // The folder itself and everything above it. What is inside may still be a leftover.
    let roots = [
        &places.program_files, &places.program_files_x86, &places.program_data, &places.profile, &places.public, &places.roaming, &places.local,
        &places.local_low, &places.temp, &places.desktop, &places.public_desktop, &places.start_menu, &places.common_start_menu, &places.startup,
        &places.common_startup, &places.windows,
    ];
    if roots.iter().any(|r| is_inside(r, path)) {
        return Some("Windows needs this folder".into());
    }
    if places.personal.iter().any(|p| is_inside(path, p) || is_inside(p, path)) {
        return Some("it is in your own files".into());
    }
    for own in [&places.own_data, &places.admin_data, &places.own_program] {
        if !own.as_os_str().is_empty() && (is_inside(path, own) || is_inside(own, path)) {
            return Some("it belongs to NEVO".into());
        }
    }
    let shortcut = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk") || e.eq_ignore_ascii_case("url"));
    if (is_inside(path, &places.desktop) || is_inside(path, &places.public_desktop)) && !shortcut {
        return Some("it is on your desktop".into());
    }
    let parent_is = |r: &PathBuf| path.parent().is_some_and(|p| key_of(p) == key_of(r));
    let top = [&places.program_files, &places.program_files_x86, &places.program_data, &places.roaming, &places.local, &places.local_low];
    if top.iter().any(|r| parent_is(r)) && path.file_name().is_some_and(|n| WINDOWS_FOLDERS.contains(&plain(&n.to_string_lossy()).as_str())) {
        return Some("programs share this folder".into());
    }
    // Inside Microsoft's folders only the Start menu holds other programs' things.
    let menus = [&places.start_menu, &places.common_start_menu];
    for r in top {
        if is_inside(path, &r.join("Microsoft")) && !menus.iter().any(|m| is_inside(path, m)) {
            return Some("it belongs to Windows".into());
        }
    }
    others.iter().find_map(|o| {
        let l = o.location.as_ref()?;
        (is_inside(l, path) || is_inside(path, l)).then(|| format!("{} is there too", o.name))
    })
}

const MACHINE_ROOTS: &[&str] = &[
    "software", "software\\classes", "software\\microsoft", "software\\policies", "software\\wow6432node", "software\\clients", "software\\registeredapplications",
    "software\\intel", "software\\amd", "software\\nvidia corporation", "software\\odbc", "software\\openssh", "software\\partner",
];
/// Places inside Microsoft's keys where every program writes its own part.
const OPEN_KEYS: &[&str] = &[
    "software\\microsoft\\windows\\currentversion\\uninstall", "software\\microsoft\\windows\\currentversion\\app paths",
];
const OPEN_VALUES: &[&str] = &[
    "software\\microsoft\\windows\\currentversion\\run", "software\\microsoft\\windows\\currentversion\\runonce",
    "software\\microsoft\\windows\\currentversion\\explorer\\startupapproved\\run", "software\\microsoft\\windows\\currentversion\\explorer\\startupapproved\\run32",
    "software\\microsoft\\windows\\currentversion\\explorer\\startupapproved\\startupfolder",
    "software\\microsoft\\windows nt\\currentversion\\appcompatflags\\layers", "software\\microsoft\\windows nt\\currentversion\\appcompatflags\\compatibility assistant\\store",
    "software\\classes\\local settings\\software\\microsoft\\windows\\shell\\muicache", "software\\registeredapplications",
    "system\\currentcontrolset\\services\\sharedaccess\\parameters\\firewallpolicy\\firewallrules",
];
/// Class keys that hold everybody's entries. Only something below them can belong to one program.
const CLASS_ROOTS: &[&str] = &["*", "allfilesystemobjects", "applications", "appid", "clsid", "component categories", "directory", "drive", "folder", "installer", "interface", "local settings", "protocols", "typelib", "unknown", "wow6432node", "systemfileassociations"];

/// Why this key may not be deleted, or None when it may.
pub fn key_block(key: &KeyPath, others: &[Other]) -> Option<String> {
    let path = key.path.to_lowercase();
    let parts: Vec<&str> = path.split('\\').collect();
    if parts.len() < 2 || parts.iter().any(|p| p.is_empty()) || MACHINE_ROOTS.contains(&path.as_str()) {
        return Some("Windows needs this key".into());
    }
    let one_below = |root: &str| path.strip_prefix(root).and_then(|r| r.strip_prefix('\\')).is_some_and(|r| !r.is_empty());
    if let Some(class) = path.strip_prefix("software\\classes\\") {
        let mut c = class.split('\\');
        let first = c.next().unwrap_or("");
        if first.starts_with('.') || (CLASS_ROOTS.contains(&first) && c.next().is_none()) || class == "wow6432node\\clsid" {
            return Some("Windows needs this key".into());
        }
    } else if path.starts_with("software\\microsoft\\") || path.starts_with("software\\policies\\") {
        if !OPEN_KEYS.iter().any(|k| one_below(k)) {
            return Some("it belongs to Windows".into());
        }
    } else if parts[0] == "system" {
        let service = one_below("system\\currentcontrolset\\services") && parts.len() == 4;
        if !(key.hive == Hive::Machine && service) {
            return Some("it belongs to Windows".into());
        }
    } else if parts[0] != "software" {
        return Some("it isn't a program's key".into());
    }
    others.iter().find(|o| o.key.same_or_under(key)).map(|o| format!("{} uses it", o.name))
}

/// Why this value may not be deleted, or None when it may.
pub fn value_block(key: &KeyPath, name: &str) -> Option<String> {
    let path = key.path.to_lowercase();
    if name.is_empty() {
        return Some("it is the key's own value".into());
    }
    if OPEN_VALUES.contains(&path.as_str()) || (key_block(key, &[]).is_none() && path.starts_with("software\\") && !path.starts_with("software\\microsoft\\")) {
        None
    } else {
        Some("it belongs to Windows".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn real() -> Places { Places::real().unwrap() }
    fn block(p: &str) -> Option<String> { path_block(Path::new(p), &real(), &[]) }

    #[test]
    fn windows_and_shared_folders_stay() {
        for p in [
            r"C:\", r"C:\Windows", r"C:\Windows\System32\foo", r"C:\Program Files", r"C:\Program Files\Common Files", r"C:\Program Files\WindowsApps",
            r"C:\Program Files (x86)\Microsoft", r"C:\ProgramData", r"C:\ProgramData\Package Cache", r"C:\Users", r"C:\Program Files\..\Windows", "relative\\path",
        ] {
            assert!(block(p).is_some(), "{p} should be blocked");
        }
        let pl = real();
        for p in [pl.profile.clone(), pl.roaming.clone(), pl.local.join("Packages"), pl.local.join("Microsoft\\Edge"), pl.desktop.join("homework"), pl.own_data.join("Backups")] {
            assert!(path_block(&p, &pl, &[]).is_some(), "{} should be blocked", p.display());
        }
        for p in &pl.personal {
            assert!(path_block(&p.join("Zoom"), &pl, &[]).is_some());
        }
    }

    #[test]
    fn a_programs_own_folder_may_go() {
        let pl = real();
        for p in [pl.program_files.join("Foo Maker\\Foo"), pl.roaming.join("Foo"), pl.start_menu.join("Foo"), pl.desktop.join("Foo.lnk"), pl.local.join("Programs\\foo")] {
            assert_eq!(path_block(&p, &pl, &[]), None, "{}", p.display());
        }
    }

    #[test]
    fn folders_of_other_programs_stay() {
        let pl = real();
        let other = Other { name: "Bar".into(), location: Some(pl.program_files.join("Maker\\Bar")), key: KeyPath::new(Hive::Machine, r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Bar") };
        let o = std::slice::from_ref(&other);
        assert!(path_block(&pl.program_files.join("Maker"), &pl, o).is_some());
        assert!(path_block(&pl.program_files.join("Maker\\Bar\\sub"), &pl, o).is_some());
        assert_eq!(path_block(&pl.program_files.join("Maker\\Foo"), &pl, o), None);
        assert!(key_block(&other.key, o).is_some());
    }

    #[test]
    fn shared_keys_stay_and_own_keys_may_go() {
        let k = |p: &str| key_block(&KeyPath::new(Hive::Machine, p), &[]);
        for p in [
            "Software", r"Software\Microsoft", r"Software\Classes", r"Software\Classes\CLSID", r"Software\Classes\.txt", r"Software\Classes\Applications", r"Software\Classes\*",
            r"Software\Microsoft\Windows", r"Software\Microsoft\Windows\CurrentVersion\Uninstall", r"Software\Policies\Foo", r"SYSTEM\CurrentControlSet\Services", r"SYSTEM\CurrentControlSet\Control\Foo",
            r"SAM\Foo", r"Software\\Foo", r"Software\Wow6432Node",
        ] {
            assert!(k(p).is_some(), "{p} should be blocked");
        }
        for p in [
            r"Software\Foo", r"Software\Maker\Foo", r"Software\Classes\Foo.Document", r"Software\Classes\CLSID\{0}", r"Software\Classes\Applications\foo.exe",
            r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Foo", r"Software\Microsoft\Windows\CurrentVersion\App Paths\foo.exe", r"SYSTEM\CurrentControlSet\Services\Foo",
        ] {
            assert_eq!(k(p), None, "{p}");
        }
        assert!(key_block(&KeyPath::new(Hive::User, r"SYSTEM\CurrentControlSet\Services\Foo"), &[]).is_some());
    }

    #[test]
    fn values_only_where_programs_write_them() {
        let v = |p: &str, n: &str| value_block(&KeyPath::new(Hive::User, p), n);
        assert_eq!(v(r"Software\Microsoft\Windows\CurrentVersion\Run", "Foo"), None);
        assert_eq!(v(r"Software\Maker\Shared", "Foo"), None);
        assert!(v(r"Software\Microsoft\Windows\CurrentVersion\Explorer", "Foo").is_some());
        assert!(v(r"Software\Microsoft\Windows\CurrentVersion\Run", "").is_some());
    }
}
