//! The registry, with every path moved into the test area when there is one.

use std::io;

use serde::{Deserialize, Serialize};
use winreg::enums::*;
use winreg::{RegKey, RegValue};

use crate::places::Places;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, PartialOrd, Ord)]
pub enum Hive {
    #[serde(rename = "HKCU")]
    User,
    #[serde(rename = "HKLM")]
    Machine,
    /// What 32-bit programs see as HKLM\Software
    #[serde(rename = "HKLM32")]
    Machine32,
}

pub const HIVES: [Hive; 3] = [Hive::User, Hive::Machine, Hive::Machine32];

#[derive(Clone, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct KeyPath {
    pub hive: Hive,
    pub path: String,
}

impl KeyPath {
    pub fn new(hive: Hive, path: impl Into<String>) -> KeyPath {
        KeyPath { hive, path: path.into() }
    }
    pub fn join(&self, name: &str) -> KeyPath {
        KeyPath::new(self.hive, format!("{}\\{name}", self.path))
    }
    pub fn leaf(&self) -> &str {
        self.path.rsplit('\\').next().unwrap_or("")
    }
    /// The path as the Registry Editor shows it.
    pub fn shown(&self) -> String {
        match self.hive {
            Hive::User => format!("HKCU\\{}", self.path),
            Hive::Machine => format!("HKLM\\{}", self.path),
            Hive::Machine32 => match self.path.split_once('\\') {
                Some((first, rest)) if first.eq_ignore_ascii_case("software") => format!("HKLM\\Software\\WOW6432Node\\{rest}"),
                _ => format!("HKLM\\{}", self.path),
            },
        }
    }
    pub fn same_or_under(&self, other: &KeyPath) -> bool {
        let (a, b) = (self.path.to_lowercase(), other.path.to_lowercase());
        self.hive == other.hive && (a == b || (a.starts_with(&b) && a.as_bytes().get(b.len()) == Some(&b'\\')))
    }
}

pub struct Registry {
    area: Option<String>,
}

impl Registry {
    pub fn new(places: &Places) -> Registry {
        Registry { area: places.area.as_ref().map(|a| a.registry_root()) }
    }

    pub fn testing(&self) -> bool { self.area.is_some() }

    fn real(&self, key: &KeyPath) -> (RegKey, String, u32) {
        match &self.area {
            Some(root) => {
                let hive = match key.hive { Hive::User => "HKCU", Hive::Machine => "HKLM", Hive::Machine32 => "HKLM32" };
                (RegKey::predef(HKEY_CURRENT_USER), format!("{root}\\{hive}\\{}", key.path), 0)
            }
            None => match key.hive {
                Hive::User => (RegKey::predef(HKEY_CURRENT_USER), key.path.clone(), 0),
                Hive::Machine => (RegKey::predef(HKEY_LOCAL_MACHINE), key.path.clone(), KEY_WOW64_64KEY),
                Hive::Machine32 => (RegKey::predef(HKEY_LOCAL_MACHINE), key.path.clone(), KEY_WOW64_32KEY),
            },
        }
    }

    pub fn open(&self, key: &KeyPath) -> io::Result<RegKey> {
        let (root, path, view) = self.real(key);
        root.open_subkey_with_flags(path, KEY_READ | view)
    }

    pub fn write(&self, key: &KeyPath) -> io::Result<RegKey> {
        let (root, path, view) = self.real(key);
        root.create_subkey_with_flags(path, KEY_READ | KEY_WRITE | view).map(|(k, _)| k)
    }

    pub fn exists(&self, key: &KeyPath) -> bool {
        self.open(key).is_ok()
    }

    pub fn children(&self, key: &KeyPath) -> Vec<String> {
        self.open(key).map(|k| k.enum_keys().flatten().collect()).unwrap_or_default()
    }

    pub fn values(&self, key: &KeyPath) -> Vec<(String, RegValue<'static>)> {
        self.open(key).map(|k| k.enum_values().flatten().collect()).unwrap_or_default()
    }

    pub fn text(&self, key: &KeyPath, name: &str) -> Option<String> {
        self.open(key).ok()?.get_value::<String, _>(name).ok().map(|s| until_zero(&s)).filter(|s| !s.is_empty())
    }

    pub fn number(&self, key: &KeyPath, name: &str) -> Option<u32> {
        self.open(key).ok()?.get_value::<u32, _>(name).ok()
    }

    pub fn delete_tree(&self, key: &KeyPath) -> io::Result<()> {
        // An empty or one-part path would wipe a whole hive. No caller asks for that on purpose.
        if key.path.split('\\').filter(|p| !p.is_empty()).count() < 2 {
            return Err(io::Error::other("this key is too close to the root"));
        }
        let (root, path, view) = self.real(key);
        let (parent, name) = path.rsplit_once('\\').ok_or_else(|| io::Error::other("this key has no parent"))?;
        let parent = root.open_subkey_with_flags(parent, KEY_READ | KEY_WRITE | view)?;
        parent.delete_subkey_all(name)
    }

    pub fn delete_value(&self, key: &KeyPath, name: &str) -> io::Result<()> {
        let (root, path, view) = self.real(key);
        root.open_subkey_with_flags(path, KEY_SET_VALUE | view)?.delete_value(name)
    }
}

/// Text of a registry value, for looking for paths in it.
/// A text ends at its first zero, also when a sloppy installer wrote more behind it. Windows' own list does the same.
fn until_zero(text: &str) -> String {
    text.split('\0').next().unwrap_or("").trim().to_string()
}

pub fn as_text(value: &RegValue) -> Option<String> {
    match value.vtype {
        REG_SZ | REG_EXPAND_SZ | REG_MULTI_SZ => {
            let wide: Vec<u16> = value.bytes.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
            Some(until_zero(&String::from_utf16_lossy(&wide)))
        }
        _ => None,
    }
}
