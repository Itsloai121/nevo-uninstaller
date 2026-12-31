//! A pretend program for the tests. It never touches anything outside the folder it lies in, except the
//! registry key it is told to remove, which must be under HKCU\Software\NEVO-Test.
//!
//!   fake.exe uninstall [--cancel] [--handover] [--slow ms] --key <key> [--leave name]...
//!   fake.exe window <title>       opens a window until it is closed
//!   fake.exe hold <file>          keeps a file open until its input closes

use std::path::PathBuf;
use std::time::Duration;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let exe = std::env::current_exe().expect("own path");
    let here = exe.parent().expect("own folder").to_path_buf();
    assert!(here.components().any(|c| c.as_os_str() == ".test-area"), "only runs inside a test area");
    let after = |name: &str| args.iter().enumerate().filter(|(_, a)| *a == name).filter_map(|(i, _)| args.get(i + 1).cloned()).collect::<Vec<_>>();
    let has = |name: &str| args.iter().any(|a| a == name);
    match args.first().map(String::as_str) {
        Some("uninstall") => {
            note(&here, &format!("uninstall {}", args[1..].join(" ")));
            if has("--cancel") {
                return;
            }
            if has("--handover") {
                // Like many real uninstallers: a copy goes on while the first one is already gone.
                let copy = here.join("Un_copy.exe");
                std::fs::copy(&exe, &copy).expect("copy");
                let rest: Vec<&String> = args.iter().filter(|a| *a != "--handover").collect();
                std::process::Command::new(copy).args(rest).spawn().expect("start copy");
                return;
            }
            let wait = after("--slow").first().and_then(|s| s.parse().ok()).unwrap_or(300);
            std::thread::sleep(Duration::from_millis(wait));
            let mut stay = after("--leave");
            stay.extend(["uninstalls.log".into(), "Un_copy.exe".into()]);
            for e in std::fs::read_dir(&here).into_iter().flatten().flatten() {
                if e.path() != exe && !stay.contains(&e.file_name().to_string_lossy().to_string()) {
                    let _ = std::fs::remove_file(e.path());
                }
            }
            for key in after("--key") {
                assert!(key.starts_with(r"Software\NEVO-Test\"), "only removes test keys");
                let (parent, leaf) = key.rsplit_once('\\').expect("key");
                let parent = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).open_subkey_with_flags(parent, winreg::enums::KEY_ALL_ACCESS).expect("parent key");
                let _ = parent.delete_subkey_all(leaf);
            }
        }
        Some("window") => window(args.get(1).map_or("Fake", String::as_str)),
        Some("hold") => {
            // Like most programs: others may read the file meanwhile, but not move or delete it.
            use std::os::windows::fs::OpenOptionsExt;
            let _file = std::fs::OpenOptions::new().read(true).share_mode(1).open(&args[1]).expect("file");
            println!("holding");
            let _ = std::io::copy(&mut std::io::stdin(), &mut std::io::sink());
        }
        _ => note(&here, &args.join(" ")),
    }
}

fn note(here: &std::path::Path, text: &str) {
    use std::io::Write;
    let log: PathBuf = here.join("uninstalls.log");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(log) {
        let _ = writeln!(f, "{text}");
    }
}

fn window(title: &str) {
    use windows::Win32::Foundation::*;
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::{PCWSTR, w};
    unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        unsafe {
            if m == WM_DESTROY {
                PostQuitMessage(0);
                return LRESULT(0);
            }
            DefWindowProcW(h, m, wp, lp)
        }
    }
    let text: Vec<u16> = title.encode_utf16().chain([0]).collect();
    unsafe {
        let instance = HINSTANCE(GetModuleHandleW(None).expect("module").0);
        let class = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: instance, lpszClassName: w!("NevoFake"), hbrBackground: HBRUSH(GetStockObject(WHITE_BRUSH).0), ..Default::default() };
        RegisterClassW(&class);
        let h = CreateWindowExW(WINDOW_EX_STYLE(0), w!("NevoFake"), PCWSTR(text.as_ptr()), WS_OVERLAPPEDWINDOW | WS_VISIBLE, 200, 200, 500, 360, None, None, Some(instance), None).expect("window");
        println!("window {}", h.0 as isize);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            DispatchMessageW(&m);
        }
    }
}
