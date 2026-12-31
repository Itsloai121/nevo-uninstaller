//! The administrator helper. NEVO runs without administrator rights, and starts a second copy of this
//! program for the few jobs that need them.
//!
//! The job goes through a private pipe with a random name, and its fingerprint (SHA-256) is on the command
//! line that Windows shows and fixes. A job that was swapped on the way is refused. The helper checks every
//! single thing again with its own eyes, and keeps its backups where only administrators can change them.

use std::io::{BufRead, BufReader, Write};
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::sync::atomic::AtomicBool;

use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};
use sha2::{Digest, Sha256};
use windows::Win32::Foundation::*;
use windows::Win32::Security::Authorization::*;
use windows::Win32::Security::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Pipes::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
use windows::core::PCWSTR;

use crate::backup::{self, Backup};
use crate::leftovers::Target;
use crate::places::Places;
use crate::programs;
use crate::reg::Registry;
use crate::startup;
use crate::win;

#[derive(Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "kebab-case")]
pub enum Job {
    Remove { name: String, kind: String, targets: Vec<(usize, Target)>, subjects: Vec<String>, keep_days: u32 },
    Restore { id: String },
    DeleteBackup { id: String },
    Switch { id: String, on: bool },
    RestorePoint { name: String },
}

fn fingerprint(text: &str) -> String {
    Sha256::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// Runs a job with administrator rights. Windows asks the user first.
pub fn run(places: &Places, job: &Job) -> Result<Json, String> {
    let text = serde_json::to_string(job).map_err(|e| e.to_string())?;
    let mut random = [0u8; 16];
    getrandom::fill(&mut random).map_err(|e| e.to_string())?;
    let name = format!(r"\\.\pipe\nevo-{}", random.iter().map(|b| format!("{b:02x}")).collect::<String>());
    let pipe = unsafe {
        CreateNamedPipeW(PCWSTR(win::wide(&name).as_ptr()), PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_TYPE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS, 1, 1 << 16, 1 << 16, 0, None)
    };
    if pipe.is_invalid() {
        return Err("NEVO couldn't talk to its helper.".into());
    }
    let mut file = unsafe { std::fs::File::from_raw_handle(pipe.0) };
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut arguments = format!("helper {name} {}", fingerprint(&text));
    if let Some(a) = &places.area { arguments += &format!(" --area \"{}\"", a.dir.display()) }
    let (exe, args) = (win::wide(exe), win::wide(&arguments));
    // Inside a test area the helper starts without Windows' question, because a test must not show anything.
    let verb = win::wide(if places.area.is_some() { "open" } else { "runas" });
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(exe.as_ptr()),
        lpParameters: PCWSTR(args.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut info) }.map_err(|e| if e.code() == ERROR_CANCELLED.to_hresult() { "You said no to Windows' question, so this part stayed.".to_string() } else { e.message() })?;
    let helper = info.hProcess;
    // If the helper ends without connecting, connecting to our own pipe wakes this thread up again.
    let (watch, wake) = (helper.0 as isize, name.clone());
    std::thread::spawn(move || {
        unsafe { windows::Win32::System::Threading::WaitForSingleObject(HANDLE(watch as _), u32::MAX) };
        let _ = std::fs::OpenOptions::new().read(true).write(true).open(&wake);
    });
    let connected = unsafe { ConnectNamedPipe(HANDLE(file.as_raw_handle()), None) };
    if connected.is_err_and(|e| e.code() != ERROR_PIPE_CONNECTED.to_hresult()) {
        return Err("NEVO's helper didn't answer.".into());
    }
    let mut client = 0u32;
    let expected = unsafe { windows::Win32::System::Threading::GetProcessId(helper) };
    if unsafe { GetNamedPipeClientProcessId(HANDLE(file.as_raw_handle()), &mut client) }.is_err() || client != expected {
        return Err("Something else answered instead of NEVO's helper, so nothing was done.".into());
    }
    file.write_all(format!("{text}\n").as_bytes()).map_err(|e| e.to_string())?;
    let mut answer = String::new();
    BufReader::new(&file).read_line(&mut answer).map_err(|_| "NEVO's helper stopped before it was finished.".to_string())?;
    let answer: Json = serde_json::from_str(&answer).map_err(|_| "NEVO's helper stopped before it was finished.".to_string())?;
    match answer.get("error").and_then(Json::as_str) {
        Some(e) => Err(e.to_string()),
        None => Ok(answer["data"].clone()),
    }
}

/// The helper itself: one job, one answer, done.
pub fn serve(places: &Places, reg: &Registry, pipe: &str, expected: &str) -> Result<(), String> {
    if !pipe.starts_with(r"\\.\pipe\nevo-") {
        return Err("not a NEVO pipe".into());
    }
    let mut file = open_pipe(pipe)?;
    let mut text = String::new();
    BufReader::new(file.try_clone().map_err(|e| e.to_string())?).read_line(&mut text).map_err(|e| e.to_string())?;
    let text = text.trim_end();
    let result = if fingerprint(text) != expected {
        Err("The job was changed on the way, so nothing was done.".to_string())
    } else {
        serde_json::from_str(text).map_err(|e| e.to_string()).and_then(|job| work(places, reg, job))
    };
    let answer = match result { Ok(data) => json!({ "data": data }), Err(e) => json!({ "error": e }) };
    file.write_all(format!("{answer}\n").as_bytes()).map_err(|e| e.to_string())?;
    let _ = unsafe { FlushFileBuffers(HANDLE(file.as_raw_handle())) };
    Ok(())
}

/// The other side may learn who the helper is, but may not act in its name.
fn open_pipe(pipe: &str) -> Result<std::fs::File, String> {
    use std::os::windows::fs::OpenOptionsExt;
    std::fs::OpenOptions::new().read(true).write(true).security_qos_flags(SECURITY_IDENTIFICATION.0).open(pipe).map_err(|e| e.to_string())
}

fn work(places: &Places, reg: &Registry, job: Job) -> Result<Json, String> {
    match job {
        Job::Remove { name, kind, targets, subjects, keep_days } => {
            backup::purge(places, keep_days, true);
            let others: Vec<_> = programs::list(places, reg).iter().filter(|p| !subjects.contains(&p.id)).map(|p| p.as_other()).collect();
            let mut b = Backup::new(places, reg, &name, &kind, true, None)?;
            serde_json::to_value(b.remove(&targets, &others, &AtomicBool::new(false), &|_, _| {})).map_err(|e| e.to_string())
        }
        Job::Restore { id } => serde_json::to_value(backup::restore(places, reg, &id, true, &|_, _| {})?).map_err(|e| e.to_string()),
        Job::DeleteBackup { id } => backup::delete(places, &id, true).map(|_| Json::Null),
        Job::Switch { id, on } => {
            let entry = startup::list(places, reg).into_iter().find(|e| e.id == id).ok_or("This entry is gone.")?;
            startup::switch(reg, &entry, on).map(|_| Json::Null)
        }
        Job::RestorePoint { name } => restore_point(places, &name).map(|_| Json::Null),
    }
}

fn restore_point(places: &Places, name: &str) -> Result<(), String> {
    use windows::Win32::System::Restore::*;
    if let Some(a) = &places.area {
        a.note("restore-point", name);
        return Ok(());
    }
    let mut spec = RESTOREPOINTINFOW { dwEventType: BEGIN_SYSTEM_CHANGE, dwRestorePtType: APPLICATION_UNINSTALL, llSequenceNumber: 0, szDescription: [0; 256] };
    let mut description = [0u16; 256];
    for (to, from) in description.iter_mut().zip(format!("Before NEVO removed {name}").encode_utf16().take(200)) {
        *to = from;
    }
    spec.szDescription = description;
    let mut status = STATEMGRSTATUS::default();
    let ok = unsafe { SRSetRestorePointW(&spec, &mut status) }.as_bool();
    if ok { Ok(()) } else { Err("Windows didn't make a restore point. System protection may be off for this drive.".into()) }
}

/// Backups made with administrator rights come back with administrator rights, so only administrators may
/// change them. Otherwise another program could plant files in one and wait for "Bring back".
pub fn lock_folder(places: &Places) -> Result<(), String> {
    let dir = places.backups(true);
    if places.area.is_some() {
        return std::fs::create_dir_all(&dir).map_err(|e| e.to_string());
    }
    let refuse = |_| "The folder for administrator backups isn't safe to use.".to_string();
    unsafe {
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        let rules = win::wide("O:BAG:BAD:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;FRFX;;;BU)");
        ConvertStringSecurityDescriptorToSecurityDescriptorW(PCWSTR(rules.as_ptr()), SDDL_REVISION_1, &mut descriptor, None).map_err(|e| e.message())?;
        let attributes = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: descriptor.0, bInheritHandle: false.into() };
        let result = (|| {
            for d in [&places.admin_data, &dir] {
                let name = win::wide(d);
                match CreateDirectoryW(PCWSTR(name.as_ptr()), Some(&attributes)) {
                    Ok(()) => {}
                    // It was there already: it must be a real folder that an administrator owns.
                    Err(e) if e.code() == ERROR_ALREADY_EXISTS.to_hresult() => {
                        let meta = d.symlink_metadata().map_err(|e| e.to_string())?;
                        if !meta.is_dir() || meta.file_type().is_symlink() || !owned_by_admins(d) {
                            return Err(refuse(()));
                        }
                        SetFileSecurityW(PCWSTR(name.as_ptr()), DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION, descriptor).ok().map_err(|e| e.message())?;
                    }
                    Err(e) => return Err(e.message()),
                }
            }
            Ok(())
        })();
        let _ = LocalFree(Some(HLOCAL(descriptor.0)));
        result
    }
}

fn owned_by_admins(dir: &std::path::Path) -> bool {
    unsafe {
        let (mut owner, mut descriptor) = (PSID::default(), PSECURITY_DESCRIPTOR::default());
        let name = win::wide(dir);
        if GetNamedSecurityInfoW(PCWSTR(name.as_ptr()), SE_FILE_OBJECT, OWNER_SECURITY_INFORMATION, Some(&mut owner), None, None, None, &mut descriptor) != ERROR_SUCCESS {
            return false;
        }
        let ok = IsWellKnownSid(owner, WinBuiltinAdministratorsSid).as_bool() || IsWellKnownSid(owner, WinLocalSystemSid).as_bool();
        let _ = LocalFree(Some(HLOCAL(descriptor.0)));
        ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_changed_job_has_another_fingerprint() {
        assert_ne!(fingerprint(r#"{"do":"restore","id":"1"}"#), fingerprint(r#"{"do":"restore","id":"2"}"#));
        assert_eq!(fingerprint("abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}
