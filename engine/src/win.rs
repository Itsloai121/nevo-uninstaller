//! Small helpers around Windows calls. All unsafe code that isn't about one feature is here.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use base64::Engine;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::RestartManager::*;
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, Interface, PCWSTR, PWSTR};

pub fn wide(text: impl AsRef<OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain([0]).collect()
}

pub fn from_wide(text: &[u16]) -> String {
    String::from_utf16_lossy(&text[..text.iter().position(|&c| c == 0).unwrap_or(text.len())])
}

/// COM for the current thread, closed again when this is dropped.
pub struct Com(bool);
impl Com {
    pub fn new() -> Com {
        Com(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }.is_ok())
    }
}
impl Drop for Com {
    fn drop(&mut self) {
        if self.0 { unsafe { CoUninitialize() } }
    }
}

// ---------- time ----------

/// Seconds since 1970 from a Windows time (100 ns steps since 1601).
pub fn unix_time(filetime: u64) -> Option<i64> {
    (filetime > 0).then(|| (filetime / 10_000_000) as i64 - 11_644_473_600)
}

pub fn filetime_now() -> u64 {
    let t = unsafe { GetSystemTimeAsFileTime() };
    ((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64
}

pub fn now() -> i64 {
    unix_time(filetime_now()).unwrap_or(0)
}

// ---------- processes ----------

#[derive(Clone, Debug)]
pub struct Process {
    pub pid: u32,
    pub name: String,
}

pub fn processes() -> Vec<Process> {
    let mut out = vec![];
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(snap, &mut e).is_ok();
        while more {
            out.push(Process { pid: e.th32ProcessID, name: from_wide(&e.szExeFile) });
            more = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
    }
    out
}

pub fn exe_of(pid: u32) -> Option<PathBuf> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut buf, mut len) = ([0u16; 1024], 1024u32);
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(h);
        ok.ok().map(|_| PathBuf::from(String::from_utf16_lossy(&buf[..len as usize])))
    }
}

/// Process ids of everything that runs from this program file.
pub fn running(exe: &Path) -> Vec<u32> {
    let Some(name) = exe.file_name().map(|n| n.to_string_lossy().to_lowercase()) else { return vec![] };
    let wanted = crate::places::key_of(exe);
    processes().into_iter().filter(|p| p.name.to_lowercase() == name).filter(|p| exe_of(p.pid).is_some_and(|e| crate::places::key_of(&e) == wanted)).map(|p| p.pid).collect()
}

/// Asks the windows of a process to close, and ends it when it hasn't after three seconds.
pub fn stop_process(pid: u32) -> Result<(), String> {
    unsafe extern "system" fn close(h: HWND, pid: LPARAM) -> BOOL {
        let mut owner = 0;
        unsafe {
            GetWindowThreadProcessId(h, Some(&mut owner));
            if owner == pid.0 as u32 && IsWindowVisible(h).as_bool() {
                let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
        true.into()
    }
    unsafe {
        let h = OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION, false, pid)
            .map_err(|_| "Windows doesn't let NEVO stop this program. It may run as administrator.".to_string())?;
        let mut critical = BOOL(0);
        let _ = IsProcessCritical(h, &mut critical);
        if critical.as_bool() {
            let _ = CloseHandle(h);
            return Err("Windows needs this program to run.".into());
        }
        let _ = EnumWindows(Some(close), LPARAM(pid as isize));
        let mut done = WaitForSingleObject(h, 3000) == WAIT_OBJECT_0;
        if !done {
            done = TerminateProcess(h, 1).is_ok() && WaitForSingleObject(h, 3000) == WAIT_OBJECT_0;
        }
        let _ = CloseHandle(h);
        if done { Ok(()) } else { Err("The program didn't stop.".into()) }
    }
}

/// Names of the programs that keep this file open.
pub fn used_by(path: &Path) -> Vec<String> {
    unsafe {
        let (mut session, mut key) = (0u32, [0u16; CCH_RM_SESSION_KEY as usize + 1]);
        if RmStartSession(&mut session, None, PWSTR(key.as_mut_ptr())) != ERROR_SUCCESS {
            return vec![];
        }
        let file = wide(path);
        let mut names = vec![];
        if RmRegisterResources(session, Some(&[PCWSTR(file.as_ptr())]), None, None) == ERROR_SUCCESS {
            let (mut need, mut count, mut reason) = (0u32, 16u32, 0u32);
            let mut list = vec![RM_PROCESS_INFO::default(); 16];
            if RmGetList(session, &mut need, &mut count, Some(list.as_mut_ptr()), &mut reason) == ERROR_SUCCESS {
                names = list[..count as usize].iter().map(|p| from_wide(&p.strAppName)).filter(|n| !n.is_empty()).collect();
            }
        }
        let _ = RmEndSession(session);
        names.dedup();
        names
    }
}

// ---------- files ----------

/// One text from a program file's details, such as "CompanyName" or "FileDescription".
pub fn file_detail(path: &Path, what: &str) -> Option<String> {
    unsafe {
        let file = wide(path);
        let size = GetFileVersionInfoSizeW(PCWSTR(file.as_ptr()), None);
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(PCWSTR(file.as_ptr()), None, size, data.as_mut_ptr() as _).ok()?;
        let (mut ptr, mut len) = (std::ptr::null_mut(), 0u32);
        let mut language = "040904b0".to_string();
        if VerQueryValueW(data.as_ptr() as _, PCWSTR(wide(r"\VarFileInfo\Translation").as_ptr()), &mut ptr, &mut len).as_bool() && len >= 4 {
            let pair = ptr as *const u16;
            language = format!("{:04x}{:04x}", *pair, *pair.add(1));
        }
        let query = wide(format!(r"\StringFileInfo\{language}\{what}"));
        if !VerQueryValueW(data.as_ptr() as _, PCWSTR(query.as_ptr()), &mut ptr, &mut len).as_bool() || len == 0 {
            return None;
        }
        let text = from_wide(std::slice::from_raw_parts(ptr as *const u16, len as usize)).trim().to_string();
        (!text.is_empty()).then_some(text)
    }
}

pub fn expand(text: &str) -> String {
    if !text.contains('%') {
        return text.to_string();
    }
    unsafe {
        let source = wide(text);
        let mut out = vec![0u16; 4096];
        let n = windows::Win32::System::Environment::ExpandEnvironmentStringsW(PCWSTR(source.as_ptr()), Some(&mut out)) as usize;
        if n == 0 || n > out.len() { text.to_string() } else { from_wide(&out) }
    }
}

/// Where a shortcut points to, also when that file is already gone. Needs `Com`.
pub fn shortcut_target(link: &Path) -> Option<(PathBuf, String)> {
    unsafe {
        let shell: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let file: IPersistFile = shell.cast().ok()?;
        file.Load(PCWSTR(wide(link).as_ptr()), STGM_READ).ok()?;
        let mut path = [0u16; 1024];
        shell.GetPath(&mut path, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32).ok()?;
        let mut arguments = [0u16; 1024];
        let _ = shell.GetArguments(&mut arguments);
        let target = expand(&from_wide(&path));
        (!target.is_empty()).then(|| (PathBuf::from(target), from_wide(&arguments)))
    }
}

pub fn to_recycle_bin(paths: &[&Path]) -> Result<(), String> {
    // Each path ends with a zero, and one more zero ends the list.
    let mut from: Vec<u16> = paths.iter().flat_map(wide).collect();
    from.push(0);
    let mut op = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: PCWSTR(from.as_ptr()),
        fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI).0 as u16,
        ..Default::default()
    };
    let code = unsafe { SHFileOperationW(&mut op) };
    if code == 0 && !op.fAnyOperationsAborted.as_bool() { Ok(()) } else { Err(format!("Windows couldn't move it to the Recycle Bin ({code})")) }
}

pub fn empty_recycle_bin() -> Result<(), String> {
    // Windows also reports an error when the bin was empty already.
    let _ = unsafe { SHEmptyRecycleBinW(None, None, SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND) };
    Ok(())
}

pub fn copy_text(text: &str) -> Result<(), String> {
    use windows::Win32::Foundation::{GlobalFree, HANDLE};
    use windows::Win32::System::DataExchange::*;
    use windows::Win32::System::Memory::*;
    const UNICODE_TEXT: u32 = 13;
    let letters = wide(text);
    empty_clipboard()?;
    unsafe {
        OpenClipboard(None).map_err(|_| "Another program is using the clipboard.".to_string())?;
        let copied = GlobalAlloc(GMEM_MOVEABLE, letters.len() * 2).map_err(|e| e.message()).and_then(|memory| {
            std::ptr::copy_nonoverlapping(letters.as_ptr(), GlobalLock(memory) as *mut u16, letters.len());
            let _ = GlobalUnlock(memory);
            // On success the memory belongs to Windows.
            SetClipboardData(UNICODE_TEXT, Some(HANDLE(memory.0))).map(|_| ()).map_err(|e| { let _ = GlobalFree(Some(memory)); e.message() })
        });
        let _ = CloseClipboard();
        copied
    }
}

pub fn empty_clipboard() -> Result<(), String> {
    use windows::Win32::System::DataExchange::*;
    unsafe {
        OpenClipboard(None).map_err(|_| "Another program is using the clipboard.".to_string())?;
        let done = EmptyClipboard().map_err(|e| e.message());
        let _ = CloseClipboard();
        done
    }
}

/// Starts a file, folder or web address the way a double-click does.
pub fn shell_open(what: &str, arguments: Option<&str>, verb: &str) -> Result<(), String> {
    let _com = Com::new();
    let (file, verb, args) = (wide(what), wide(verb), arguments.map(wide));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI | if from_wide(&verb) == "properties" { SEE_MASK_INVOKEIDLIST } else { 0 },
        lpFile: PCWSTR(file.as_ptr()),
        lpVerb: PCWSTR(verb.as_ptr()),
        lpParameters: PCWSTR(args.as_ref().map_or(std::ptr::null(), |a| a.as_ptr())),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut info) }.map_err(|e| format!("Windows couldn't open it: {}", e.message()))
}

// ---------- icons ----------

fn icon_png(icon: HICON) -> Option<String> {
    unsafe {
        let mut info = ICONINFO::default();
        GetIconInfo(icon, &mut info).ok()?;
        let screen = GetDC(None);
        let pixels = (|| {
            let mut bmp = BITMAP::default();
            if GetObjectW(info.hbmColor.into(), size_of::<BITMAP>() as i32, Some(&mut bmp as *mut _ as _)) == 0 {
                return None;
            }
            let (w, h) = (bmp.bmWidth, bmp.bmHeight);
            if !(1..=256).contains(&w) || !(1..=256).contains(&h) {
                return None;
            }
            let mut head = BITMAPINFO::default();
            head.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() };
            let mut px = vec![0u8; (w * h * 4) as usize];
            if GetDIBits(screen, info.hbmColor, 0, h as u32, Some(px.as_mut_ptr() as _), &mut head, DIB_RGB_COLORS) == 0 {
                return None;
            }
            if px.chunks_exact(4).all(|p| p[3] == 0) {
                // Old icons have no transparency of their own. A second black and white picture says what is see-through.
                let mut mask = vec![0u8; px.len()];
                let has = GetDIBits(screen, info.hbmMask, 0, h as u32, Some(mask.as_mut_ptr() as _), &mut head, DIB_RGB_COLORS) != 0;
                for (p, m) in px.chunks_exact_mut(4).zip(mask.chunks_exact(4)) {
                    p[3] = if has && m[0] != 0 { 0 } else { 255 };
                }
            }
            px.chunks_exact_mut(4).for_each(|p| p.swap(0, 2));
            Some((w as u32, h as u32, px))
        })();
        ReleaseDC(None, screen);
        let _ = DeleteObject(info.hbmColor.into());
        let _ = DeleteObject(info.hbmMask.into());
        let (w, h, px) = pixels?;
        let mut out = vec![];
        let mut png = png::Encoder::new(&mut out, w, h);
        png.set_color(png::ColorType::Rgba);
        png.set_depth(png::BitDepth::Eight);
        png.write_header().ok()?.write_image_data(&px).ok()?;
        Some(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(out)))
    }
}

/// The picture of a program or icon file as a data address the window can show. `source` is like "C:\a.exe,2".
pub fn icon(source: &str) -> Option<String> {
    let text = expand(source.trim().trim_matches('"'));
    let (file, index) = match text.rsplit_once(',') {
        Some((f, i)) if i.trim().parse::<i32>().is_ok() => (f.trim().trim_matches('"').to_string(), i.trim().parse().unwrap_or(0)),
        _ => (text, 0),
    };
    if !Path::new(&file).is_file() {
        return None;
    }
    unsafe {
        let mut found = [HICON::default(); 1];
        let mut name = [0u16; 260];
        let w = wide(&file);
        if w.len() > name.len() {
            return None;
        }
        name[..w.len()].copy_from_slice(&w);
        if PrivateExtractIconsW(&name, index, 48, 48, Some(&mut found), None, 0) == 0 || found[0].is_invalid() {
            return None;
        }
        let png = icon_png(found[0]);
        let _ = DestroyIcon(found[0]);
        png
    }
}

pub fn is_admin() -> bool {
    unsafe { IsUserAnAdmin() }.as_bool()
}
