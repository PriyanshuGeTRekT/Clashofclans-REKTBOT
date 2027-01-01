use super::Proc;
use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use windows_sys::Wdk::System::Threading::{NtQueryInformationProcess, ProcessCommandLineInformation};
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, LocalFree, ERROR_ACCESS_DENIED, ERROR_ELEVATION_REQUIRED, FILETIME, HANDLE, INVALID_HANDLE_VALUE, UNICODE_STRING};
use windows_sys::Win32::NetworkManagement::IpHelper::{GetExtendedTcpTable, MIB_TCPROW_OWNER_PID, TCP_TABLE_OWNER_PID_LISTENER};
use windows_sys::Win32::Networking::WinSock::AF_INET;
use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
use windows_sys::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS, ES_SYSTEM_REQUIRED};
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::Shell::{CommandLineToArgvW, ShellExecuteExW, SEE_MASK_FLAG_NO_UI, SHELLEXECUTEINFOW};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

/// While this lives the computer does not go to sleep by itself. The screen may still go dark.
/// It counts for the thread that made it, and has to end there too.
pub struct Awake(std::marker::PhantomData<*const ()>);

impl Awake {
    pub fn new() -> Awake {
        unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED) };
        Awake(std::marker::PhantomData)
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
    }
}

const STILL_ACTIVE: u32 = 259;

struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

fn process(pid: u32, access: u32) -> Option<Handle> {
    let h = unsafe { OpenProcess(access, 0, pid) };
    (!h.is_null()).then_some(Handle(h))
}

fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}

pub fn processes() -> Vec<Proc> {
    let mut out = vec![];
    unsafe {
        let h = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if h == INVALID_HANDLE_VALUE {
            return out;
        }
        let h = Handle(h);
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(h.0, &mut e);
        while more != 0 {
            let n = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
            out.push(Proc { pid: e.th32ProcessID, name: String::from_utf16_lossy(&e.szExeFile[..n]) });
            more = Process32NextW(h.0, &mut e);
        }
    }
    out
}

/// When a running process began, in seconds since 1970. None when there is no such process.
pub fn started(pid: u32) -> Option<f64> {
    let Some(h) = process(pid, PROCESS_QUERY_LIMITED_INFORMATION) else {
        // it is there, but belongs to somebody with more rights
        return (pid != 0 && unsafe { GetLastError() } == ERROR_ACCESS_DENIED).then_some(0.0);
    };
    let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let (mut code, mut began, mut a, mut b, mut c) = (0u32, zero, zero, zero, zero);
    unsafe {
        if GetExitCodeProcess(h.0, &mut code) == 0 || code != STILL_ACTIVE || GetProcessTimes(h.0, &mut began, &mut a, &mut b, &mut c) == 0 {
            return None;
        }
    }
    let ticks = (began.dwHighDateTime as u64) << 32 | began.dwLowDateTime as u64;
    Some(ticks as f64 / 1e7 - 11_644_473_600.0)
}

/// The command line a process was started with.
pub fn command(pid: u32) -> Option<Vec<String>> {
    let h = process(pid, PROCESS_QUERY_LIMITED_INFORMATION)?;
    let mut buf = vec![0u64; 8200];
    unsafe {
        let mut n = 0;
        if NtQueryInformationProcess(h.0, ProcessCommandLineInformation, buf.as_mut_ptr().cast(), (buf.len() * 8) as u32, &mut n) < 0 {
            return None;
        }
        let s = &*buf.as_ptr().cast::<UNICODE_STRING>();
        if s.Buffer.is_null() || s.Length == 0 {
            return None;
        }
        let mut line = std::slice::from_raw_parts(s.Buffer, s.Length as usize / 2).to_vec();
        line.push(0);
        let mut count = 0;
        let list = CommandLineToArgvW(line.as_ptr(), &mut count);
        if list.is_null() {
            return None;
        }
        let args = (0..count as usize).map(|i| {
            let p = *list.add(i);
            let n = (0..).take_while(|&k| *p.add(k) != 0).count();
            OsString::from_wide(std::slice::from_raw_parts(p, n)).to_string_lossy().into_owned()
        }).collect();
        LocalFree(list.cast());
        Some(args)
    }
}

/// End a process. Windows has no polite way for a program without a window, so `hard` changes nothing here.
pub fn end(pid: u32, _hard: bool) {
    if let Some(h) = process(pid, PROCESS_TERMINATE) {
        unsafe { TerminateProcess(h.0, 1) };
    }
}

/// Port on this computer -> the process that listens there.
pub fn listening() -> HashMap<u16, u32> {
    let mut size = 0u32;
    let mut buf: Vec<u32> = vec![];
    for _ in 0..4 {
        let p = if buf.is_empty() { std::ptr::null_mut() } else { buf.as_mut_ptr().cast() };
        if unsafe { GetExtendedTcpTable(p, &mut size, 0, AF_INET as u32, TCP_TABLE_OWNER_PID_LISTENER, 0) } == 0 && !buf.is_empty() {
            let rows = unsafe { std::slice::from_raw_parts(buf.as_ptr().add(1).cast::<MIB_TCPROW_OWNER_PID>(), buf[0] as usize) };
            return rows.iter().map(|r| (u16::from_be(r.dwLocalPort as u16), r.dwOwningPid)).collect();
        }
        buf = vec![0; size as usize / 4 + 64];
        size = (buf.len() * 4) as u32;
    }
    HashMap::new()
}

/// Start a program that goes on when the bot closes.
pub fn spawn(mut c: Command) -> std::io::Result<u32> {
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP).spawn().map(|p| p.id())
}

pub fn open(exe: &Path, args: &[String]) -> std::io::Result<()> {
    let folder = exe.parent().unwrap_or(Path::new("."));
    let mut c = Command::new(exe);
    c.args(args).current_dir(folder);
    match spawn(c) {
        Ok(_) => Ok(()),
        // some emulators want administrator rights: only the shell can ask for them
        Err(e) if e.raw_os_error() == Some(ERROR_ELEVATION_REQUIRED as i32) => {
            let line: Vec<String> = args.iter().map(|a| if a.contains(' ') || a.is_empty() { format!("\"{a}\"") } else { a.clone() }).collect();
            let (file, line, folder) = (wide(exe), wide(line.join(" ")), wide(folder));
            unsafe {
                let mut i: SHELLEXECUTEINFOW = std::mem::zeroed();
                i.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
                i.fMask = SEE_MASK_FLAG_NO_UI;
                (i.lpFile, i.lpParameters, i.lpDirectory, i.nShow) = (file.as_ptr(), line.as_ptr(), folder.as_ptr(), SW_SHOWNORMAL);
                if ShellExecuteExW(&mut i) != 0 { Ok(()) } else { Err(std::io::Error::last_os_error()) }
            }
        }
        Err(e) => Err(e),
    }
}

const UNINSTALL: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";
const UNINSTALL_32: &str = r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall";

/// Folders of the installed programs with one of these names, on any drive.
pub fn installed_in(names: &[&str]) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = vec![];
    for (hive, path) in [(windows_registry::LOCAL_MACHINE, UNINSTALL), (windows_registry::LOCAL_MACHINE, UNINSTALL_32), (windows_registry::CURRENT_USER, UNINSTALL)] {
        let Ok(root) = hive.open(path) else { continue };
        let Ok(keys) = root.keys() else { continue };
        for key in keys.filter_map(|k| root.open(k).ok()) {
            let title = key.get_string("DisplayName").unwrap_or_default().to_lowercase();
            let fits = |n: &&str| title.starts_with(&n.to_lowercase()) || title.split_whitespace().any(|w| w == n.to_lowercase());
            if !names.iter().any(fits) {
                continue;
            }
            for value in ["InstallLocation", "InstallDir", "DisplayIcon"] {
                let text = key.get_string(value).unwrap_or_default();
                let path = PathBuf::from(text.split(',').next().unwrap_or("").trim().trim_matches('"'));
                let folder = if path.is_dir() { path } else { path.parent().map(Path::to_path_buf).unwrap_or_default() };
                if folder.is_dir() && !found.contains(&folder) {
                    found.push(folder);
                }
            }
        }
    }
    found
}

/// A text from HKEY_LOCAL_MACHINE.
pub fn registry_text(path: &str, value: &str) -> Option<String> {
    windows_registry::LOCAL_MACHINE.open(path).ok()?.get_string(value).ok()
}

/// Show the new version in the list of installed programs, when the installer put this folder there.
pub fn set_listed_version(root: &Path, version: &str) {
    let path = format!(r"{UNINSTALL}\{{609983BA-D322-4D3D-965A-25888F80AD99}}_is1");
    let Ok(key) = windows_registry::CURRENT_USER.options().read().write().open(path) else { return };
    let place = key.get_string("InstallLocation").unwrap_or_default();
    let whole = |p: &Path| p.canonicalize().ok();
    if whole(Path::new(&place)).is_some_and(|p| Some(p) == whole(root)) {
        let _ = key.set_string("DisplayVersion", version);
    }
}
