//! Turning program names into something that can be compared with folder and key names.

/// Words that many programs share. A folder called like this says nothing about who made it.
const GENERIC: &[&str] = &[
    "app", "apps", "application", "applications", "assets", "bin", "browser", "cache", "client", "clients", "common", "commonfiles", "config",
    "current", "data", "default", "desktop", "driver", "drivers", "editor", "files", "game", "games", "helper", "install", "installer", "launcher",
    "lib", "local", "logs", "main", "manager", "media", "music", "node", "nodejs", "office", "packages", "player", "plugins", "policies", "product",
    "products", "program", "programs", "public", "python", "release", "resources", "roaming", "runtime", "sdk", "server", "service", "services",
    "settings", "setup", "shared", "software", "start", "startup", "studio", "support", "system", "system32", "temp", "test", "tool", "tools",
    "uninstall", "uninstaller", "update", "updater", "user", "users", "utilities", "utility", "version", "video", "win32", "win64", "windows",
    "x64", "x86", "java", "microsoft", "intel", "amd", "nvidia", "realtek", "google", "classes", "drive", "photo", "photos", "mail", "chat",
];

/// Company words that say what kind of company it is, not which one.
const COMPANY: &[&str] = &[
    "inc", "llc", "ltd", "limited", "gmbh", "corp", "corporation", "co", "company", "srl", "sro", "bv", "ab", "ag", "sa", "sas", "oy", "kg", "plc",
    "pty", "pte", "the",
];
const COMPANY_SOFT: &[&str] = &["foundation", "team", "software", "technologies", "technology", "project", "communications", "group", "labs", "studios", "systems", "international"];

/// Lowercase letters and digits of any language. `+` and `#` stay, or "Notepad++" would be "Notepad".
pub fn plain(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric() || *c == '+' || *c == '#').flat_map(char::to_lowercase).collect()
}

fn is_version(word: &str) -> bool {
    let w = word.trim_start_matches(['v', 'V']);
    w.contains('.') && w.starts_with(|c: char| c.is_ascii_digit()) && w.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_')
}

/// "Blender 5.0.2 (64-bit)" becomes "Blender".
pub fn clean(name: &str) -> String {
    let mut text = String::new();
    let mut depth = 0u32;
    for c in name.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            _ if depth == 0 => text.push(c),
            _ => {}
        }
    }
    let noise = ["x64", "x86", "64-bit", "32-bit", "64bit", "32bit", "amd64", "win64", "win32", "arm64", "version", "-", "–", "en-us"];
    let words: Vec<&str> = text.split_whitespace().filter(|w| !is_version(w) && !noise.contains(&w.to_lowercase().as_str())).collect();
    let cleaned = words.join(" ");
    if plain(&cleaned).is_empty() { name.trim().to_string() } else { cleaned }
}

/// "GIMP 3" becomes "GIMP". None when there is no number at the end.
fn without_number(name: &str) -> Option<String> {
    let (rest, last) = name.trim().rsplit_once(' ')?;
    (last.chars().all(|c| c.is_ascii_digit()) && !rest.is_empty()).then(|| rest.to_string())
}

pub fn publisher_names(publisher: &str) -> Vec<String> {
    let words: Vec<String> = publisher.split(|c: char| c.is_whitespace() || c == ',').map(|w| w.trim_matches('.').replace('.', "")).filter(|w| !w.is_empty()).collect();
    let without = |drop: &dyn Fn(&str) -> bool| plain(&words.iter().filter(|w| !drop(&w.to_lowercase())).cloned().collect::<String>());
    let hard = without(&|w| COMPANY.contains(&w));
    let soft = without(&|w| COMPANY.contains(&w) || COMPANY_SOFT.contains(&w));
    let mut out = vec![];
    for n in [hard, soft] {
        if usable(&n) && !out.contains(&n) {
            out.push(n);
        }
    }
    out
}

/// Long enough and special enough to recognise a program by.
pub fn usable(plain_name: &str) -> bool {
    plain_name.chars().count() >= 3 && !GENERIC.contains(&plain_name) && !plain_name.chars().all(|c| c.is_ascii_digit())
}

/// The names a program goes by. `strict` ones are certain, `loose` ones only hint at it.
#[derive(Clone, Default, Debug)]
pub struct Names {
    pub strict: Vec<String>,
    pub loose: Vec<String>,
}

impl Names {
    /// `shown` is the name in the list, `key` its registry key, `folder` the last part of where it is
    /// installed, `main` its main program file without ".exe", and `others` the other program files.
    pub fn new(shown: &str, key: Option<&str>, folder: Option<&str>, main: Option<&str>, others: &[String]) -> Names {
        let mut n = Names::default();
        let cleaned = clean(shown);
        let whole = plain(&cleaned);
        n.strict(&whole);
        if let Some(short) = without_number(&cleaned) {
            n.loose(&plain(&short));
        }
        if let Some(key) = key.filter(|k| !k.starts_with('{')) {
            n.related(&plain(&clean(key.trim_end_matches("_is1"))), &whole);
        }
        if let Some(folder) = folder {
            n.related(&plain(&clean(folder)), &whole);
        }
        if let Some(main) = main {
            n.related(&stem(main), &whole);
        }
        for exe in others {
            n.loose(&stem(exe));
        }
        n.loose.retain(|x| !n.strict.contains(x));
        n
    }

    /// Certain only when it is a start of the shown name, or the shown name is a start of it.
    fn related(&mut self, name: &str, whole: &str) {
        if usable(name) && (whole.starts_with(name) || name.starts_with(whole)) { self.strict(name) } else { self.loose(name) }
    }
    fn strict(&mut self, name: &str) {
        if usable(name) && !self.strict.iter().any(|x| x == name) { self.strict.push(name.to_string()) }
    }
    fn loose(&mut self, name: &str) {
        if usable(name) && !self.loose.iter().any(|x| x == name) { self.loose.push(name.to_string()) }
    }
    pub fn knows(&self, plain_name: &str) -> bool {
        self.strict.iter().chain(&self.loose).any(|n| n == plain_name)
    }
    /// "zoomupdater" starts with "zoom". Only for longer names, because short ones start too many words.
    pub fn starts(&self, plain_name: &str) -> bool {
        self.strict.iter().any(|n| n.chars().count() >= 4 && plain_name.starts_with(n.as_str()) && plain_name != n)
    }
}

/// "obs64" becomes "obs".
fn stem(exe: &str) -> String {
    let p = plain(exe);
    p.strip_suffix("64").or(p.strip_suffix("32")).filter(|s| !s.is_empty()).unwrap_or(&p).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_and_brackets_go() {
        for (from, to) in [
            ("Blender 5.0.2 (64-bit)", "Blender"), ("7-Zip 26.01 (x64)", "7-Zip"), ("Notepad++ (64-bit x64)", "Notepad++"),
            ("VLC media player", "VLC media player"), ("GIMP 3", "GIMP 3"), ("Foo version 1.2", "Foo"), ("برنامج القرآن 2.0", "برنامج القرآن"), ("(1.0)", "(1.0)"),
        ] {
            assert_eq!(clean(from), to);
        }
    }

    #[test]
    fn notepad_plus_plus_is_not_notepad() {
        let n = Names::new("Notepad++ (64-bit x64)", Some("Notepad++"), Some("Notepad++"), Some("notepad++"), &[]);
        assert!(n.knows("notepad++") && !n.knows("notepad"));
    }

    #[test]
    fn the_main_exe_counts_when_the_name_starts_with_it() {
        let n = Names::new("VLC media player", Some("VLC media player"), Some("VLC"), Some("vlc"), &["vlc-cache-gen".into()]);
        assert!(n.strict.contains(&"vlc".to_string()));
        assert!(n.loose.contains(&"vlccachegen".to_string()));
        let n = Names::new("OBS Studio", None, Some("obs-studio"), Some("obs64"), &[]);
        assert!(n.strict.contains(&"obs".to_string()) && n.strict.contains(&"obsstudio".to_string()));
    }

    #[test]
    fn shared_words_are_no_names() {
        let n = Names::new("Player", Some("Update"), Some("bin"), Some("launcher"), &["setup".into(), "java".into()]);
        assert!(n.strict.is_empty() && n.loose.is_empty(), "{n:?}");
    }

    #[test]
    fn a_number_at_the_end_only_hints() {
        let n = Names::new("Fallout 4", None, None, None, &[]);
        assert_eq!((n.strict, n.loose), (vec!["fallout4".to_string()], vec!["fallout".to_string()]));
    }

    #[test]
    fn makers_lose_their_company_words() {
        assert_eq!(publisher_names("Zoom Communications, Inc."), ["zoomcommunications", "zoom"]);
        assert_eq!(publisher_names("Mozilla Corporation"), ["mozilla"]);
        assert!(publisher_names("Microsoft Corporation").is_empty());
        assert!(publisher_names("").is_empty());
    }
}
