//! Running a program's own uninstaller, and knowing when it has really finished.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde::Serialize;
use windows::Win32::Foundation::*;
use windows::Win32::System::JobObjects::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{PCWSTR, PWSTR};

use crate::places::is_inside;
use crate::programs::{Program, program_file};
use crate::reg::Registry;
use crate::win;

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Finished {
    /// The program's entry is gone from Windows' list
    pub gone: bool,
    pub code: u32,
}

/// Starts the uninstaller and waits. Many uninstallers copy themselves away and go on from there, so all
/// programs it starts are followed too.
pub fn uninstall(p: &Program, quiet: bool, reg: &Registry, stop_waiting: &AtomicBool) -> Result<Finished, String> {
    let command = if quiet { p.quiet.as_ref().unwrap_or(&p.command) } else { &p.command };
    let command = win::expand(command);
    if command.trim().is_empty() {
        return Err("This program has no uninstaller. Use Force remove.".into());
    }
    let mut started = start(&command, reg.testing())?;
    let entry_gone = || !reg.exists(&p.reg_key);
    let mut code = 0;
    let mut calm = 0;
    while !stop_waiting.load(Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(250));
        let main_runs = unsafe { WaitForSingleObject(started.process, 0) } == WAIT_TIMEOUT;
        if !main_runs {
            let _ = unsafe { GetExitCodeProcess(started.process, &mut code) };
        }
        // A web page that the uninstaller opened at the end doesn't count as "still working".
        let busy = main_runs || started.children().iter().any(|&pid| win::exe_of(pid).is_some_and(|e| !entry_gone() || works_on(&e, p)));
        // Between closing and starting its copy an uninstaller is gone for a moment.
        calm = if busy { 0 } else { calm + 1 };
        if calm >= if entry_gone() { 2 } else { 6 } {
            break;
        }
    }
    started.close();
    Ok(Finished { gone: entry_gone(), code })
}

fn works_on(exe: &Path, p: &Program) -> bool {
    p.location.as_ref().is_some_and(|l| is_inside(exe, l)) || is_inside(exe, &std::env::temp_dir())
}

struct Started { process: HANDLE, job: Option<HANDLE> }

impl Started {
    fn children(&self) -> Vec<u32> {
        let Some(job) = self.job else { return vec![] };
        #[repr(C)]
        struct List { head: JOBOBJECT_BASIC_PROCESS_ID_LIST, more: [usize; 255] }
        let mut list: List = unsafe { std::mem::zeroed() };
        let ok = unsafe { QueryInformationJobObject(Some(job), JobObjectBasicProcessIdList, &mut list as *mut _ as _, size_of::<List>() as u32, None) };
        if ok.is_err() {
            return vec![];
        }
        let ids = std::iter::once(list.head.ProcessIdList[0]).chain(list.more);
        ids.take(list.head.NumberOfProcessIdsInList as usize).map(|p| p as u32).collect()
    }
    fn close(&mut self) {
        unsafe {
            let _ = CloseHandle(self.process);
            if let Some(j) = self.job.take() { let _ = CloseHandle(j); }
        }
    }
}

/// Its own console, because Windows lets console programs share the one of NEVO's engine otherwise, and the pipe to the
/// window with it: a question would stay invisible, and the window wouldn't notice when the engine stops.
/// In the test area that console is invisible.
fn start(command: &str, testing: bool) -> Result<Started, String> {
    let flags = CREATE_SUSPENDED | if testing { CREATE_NO_WINDOW } else { CREATE_NEW_CONSOLE };
    let mut line = win::wide(command);
    let folder = program_file(command).and_then(|f| f.parent().filter(|p| p.is_dir()).map(win::wide));
    let mut info = PROCESS_INFORMATION::default();
    let si = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, ..Default::default() };
    unsafe {
        let made = CreateProcessW(None, Some(PWSTR(line.as_mut_ptr())), None, None, false, flags, None, folder.as_ref().map_or(PCWSTR::null(), |f| PCWSTR(f.as_ptr())), &si, &mut info);
        match made {
            Ok(()) => {
                let job = CreateJobObjectW(None, None).ok();
                if let Some(j) = job { let _ = AssignProcessToJobObject(j, info.hProcess); }
                ResumeThread(info.hThread);
                let _ = CloseHandle(info.hThread);
                Ok(Started { process: info.hProcess, job })
            }
            Err(e) if e.code() == ERROR_ELEVATION_REQUIRED.to_hresult() => start_as_admin(command),
            Err(e) => Err(format!("Its uninstaller didn't start: {}", e.message())),
        }
    }
}

/// The uninstaller itself asks for administrator rights, so Windows shows its own question.
fn start_as_admin(command: &str) -> Result<Started, String> {
    let exe = program_file(command).ok_or("Its uninstaller has no program file.")?;
    let rest = command.trim().trim_start_matches('"');
    let arguments = rest.get(exe.as_os_str().len()..).unwrap_or("").trim_start_matches('"').trim();
    let (file, args) = (win::wide(&exe), win::wide(arguments));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(args.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut info) }.map_err(|e| if e.code() == ERROR_CANCELLED.to_hresult() { "You said no to Windows' question, so nothing was uninstalled.".to_string() } else { format!("Its uninstaller didn't start: {}", e.message()) })?;
    Ok(Started { process: info.hProcess, job: None })
}
