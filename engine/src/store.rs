//! Microsoft Store apps of the current user.

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use base64::Engine;
use serde::{Deserialize, Serialize};
use windows::ApplicationModel::{Package, PackageSignatureKind};
use windows::Management::Deployment::PackageManager;
use windows::core::HSTRING;

use crate::places::Places;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct App {
    pub id: String,
    pub family: String,
    pub name: String,
    pub publisher: String,
    pub version: String,
    pub installed: Option<i64>,
    pub location: Option<PathBuf>,
    /// Belongs to Windows, so it can't be removed
    #[serde(default)]
    pub system: bool,
    #[serde(default, skip_serializing)]
    pub logo: Option<PathBuf>,
}

/// In a test area the apps come from a list that the test wrote.
fn pretend(places: &Places) -> Option<PathBuf> {
    places.area.as_ref().map(|a| a.dir.join("store.json"))
}

pub fn list(places: &Places) -> Result<Vec<App>, String> {
    if let Some(file) = pretend(places) {
        return Ok(std::fs::read(file).ok().and_then(|t| serde_json::from_slice(&t).ok()).unwrap_or_default());
    }
    real().map_err(|e| format!("Windows didn't give the list of Store apps: {}", e.message()))
}

pub fn real() -> windows::core::Result<Vec<App>> {
    let mut out: Vec<App> = PackageManager::new()?.FindPackagesByUserSecurityId(&HSTRING::new())?.into_iter().filter_map(|p| read(&p).ok().flatten()).collect();
    out.sort_by_key(|a| a.name.to_lowercase());
    Ok(out)
}

fn read(p: &Package) -> windows::core::Result<Option<App>> {
    // Shared parts that apps bring along aren't apps.
    if p.IsFramework()? || p.IsResourcePackage()? {
        return Ok(None);
    }
    let id = p.Id()?;
    let v = id.Version()?;
    let plain_name = id.Name()?.to_string();
    let shown = p.DisplayName().map(|n| n.to_string()).unwrap_or_default();
    Ok(Some(App {
        id: id.FullName()?.to_string(),
        family: id.FamilyName()?.to_string(),
        name: if shown.is_empty() || shown.starts_with("ms-resource:") { plain_name } else { shown },
        publisher: p.PublisherDisplayName().map(|n| n.to_string()).unwrap_or_default(),
        version: format!("{}.{}.{}.{}", v.Major, v.Minor, v.Build, v.Revision),
        installed: p.InstalledDate().ok().and_then(|d| crate::win::unix_time(d.UniversalTime as u64)),
        location: p.InstalledPath().ok().map(|s| PathBuf::from(s.to_string())),
        system: p.SignatureKind()? == PackageSignatureKind::System,
        logo: p.Logo().ok().and_then(|u| u.AbsoluteUri().ok()).and_then(|u| file_of(&u.to_string())),
    }))
}

/// "file:///C:/a%20b.png" becomes "C:\a b.png".
fn file_of(address: &str) -> Option<PathBuf> {
    let rest = address.strip_prefix("file:///")?;
    let (mut bytes, mut it) = (vec![], rest.bytes());
    while let Some(b) = it.next() {
        if b == b'%' {
            let code = [it.next()?, it.next()?];
            bytes.push(u8::from_str_radix(std::str::from_utf8(&code).ok()?, 16).ok()?);
        } else {
            bytes.push(if b == b'/' { b'\\' } else { b });
        }
    }
    String::from_utf8(bytes).ok().map(PathBuf::from)
}

/// Apps ship their picture in several sizes, and the plain name often doesn't exist.
pub fn logo(app: &App) -> Option<String> {
    let wanted = app.logo.as_ref()?;
    let file = if wanted.is_file() {
        wanted.clone()
    } else {
        let stem = format!("{}.", wanted.file_stem()?.to_string_lossy().to_lowercase());
        std::fs::read_dir(wanted.parent()?).ok()?.flatten().map(|e| e.path())
            .filter(|p| p.file_name().is_some_and(|n| { let n = n.to_string_lossy().to_lowercase(); n.starts_with(&stem) && n.ends_with(".png") && !n.contains("contrast") }))
            .min_by_key(|p| p.metadata().map_or(u64::MAX, |m| m.len().abs_diff(4000)))?
    };
    let data = std::fs::read(file).ok().filter(|d| d.len() < 400_000)?;
    Some(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(data)))
}

pub fn size(app: &App) -> u64 {
    app.location.as_ref().map_or(0, |l| crate::leftovers::weigh(l, &AtomicBool::new(false)).0)
}

pub fn remove(places: &Places, id: &str) -> Result<(), String> {
    let mut apps = list(places)?;
    let app = apps.iter().find(|a| a.id == id).ok_or("This app is already gone.")?;
    if app.system {
        return Err("This app belongs to Windows and can't be removed.".into());
    }
    if let Some(file) = pretend(places) {
        places.area.as_ref().inspect(|a| a.note("store-remove", id));
        apps.retain(|a| a.id != id);
        return std::fs::write(file, serde_json::to_vec(&apps).map_err(|e| e.to_string())?).map_err(|e| e.to_string());
    }
    let result = PackageManager::new().and_then(|m| m.RemovePackageAsync(&HSTRING::from(id))).and_then(|o| o.join()).map_err(|e| e.message())?;
    match result.ErrorText() {
        Ok(t) if !t.is_empty() => Err(format!("Windows didn't remove it: {t}")),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn logo_addresses_become_paths() {
        assert_eq!(super::file_of("file:///C:/Program%20Files/a.png").unwrap().to_str(), Some(r"C:\Program Files\a.png"));
        assert!(super::file_of("https://x/y.png").is_none());
        assert!(super::file_of("file:///C:/%zz").is_none());
    }
}
