//! Windows process helpers for the lifecycle check: the process table, the live descendants of a process,
//! handles that keep watching a process after its ID is gone, the app window, Job Objects and listening ports.

use std::collections::{BTreeMap, HashMap};
use std::os::windows::io::AsRawHandle;
use std::process::Child;

use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, WAIT_TIMEOUT};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    GetExtendedTcpTable, MIB_TCPROW_OWNER_PID, MIB_TCPTABLE_OWNER_PID, TCP_TABLE_OWNER_PID_LISTENER,
};
use windows_sys::Win32::Networking::WinSock::AF_INET;
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};
use windows_sys::Win32::System::Threading::{GetProcessTimes, OpenProcess, TerminateProcess, WaitForSingleObject};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible, PostMessageW, WM_CLOSE,
};

use crate::util::wait_for;
use crate::Outcome;

const PROCESS_TERMINATE: u32 = 0x0001;
const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
const SYNCHRONIZE: u32 = 0x0010_0000;

/// {pid: (parent pid, lower-case exe name)} for every process now.
pub fn processes() -> HashMap<u32, (u32, String)> {
    let mut table = HashMap::new();
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(snapshot, &mut entry) != 0;
        while more {
            let length = entry.szExeFile.iter().position(|&unit| unit == 0).unwrap_or(entry.szExeFile.len());
            let name = String::from_utf16_lossy(&entry.szExeFile[..length]).to_lowercase();
            table.insert(entry.th32ProcessID, (entry.th32ParentProcessID, name));
            more = Process32NextW(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
    }
    table
}

/// When the process started (100 ns ticks), or None if that cannot be read.
pub fn started(pid: u32) -> Option<u64> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let mut times: [FILETIME; 4] = std::mem::zeroed();
        let ok = GetProcessTimes(handle, &mut times[0], &mut times[1], &mut times[2], &mut times[3]) != 0;
        CloseHandle(handle);
        ok.then(|| (u64::from(times[0].dwHighDateTime) << 32) | u64::from(times[0].dwLowDateTime))
    }
}

/// The live descendants of `root_pid` (not the root itself) as {pid: exe name}.
///
/// Windows reuses process IDs, and a process keeps the ID of a parent that has ended. A process that started
/// before its supposed parent therefore belongs to an earlier owner of that ID (once, a user's Discord looked
/// like a child of the shell's WebView2), so it is left out.
pub fn tree(root_pid: u32) -> BTreeMap<u32, String> {
    let table = processes();
    let mut found = BTreeMap::new();
    let mut frontier = vec![root_pid];
    while let Some(parent) = frontier.pop() {
        let parent_start = started(parent);
        for (&pid, (parent_pid, exe)) in &table {
            if *parent_pid != parent || found.contains_key(&pid) || pid == root_pid {
                continue;
            }
            if let (Some(parent_start), Some(child_start)) = (parent_start, started(pid)) {
                if child_start < parent_start {
                    continue;
                }
            }
            found.insert(pid, exe.clone());
            frontier.push(pid);
        }
    }
    found
}

/// A handle opened while the process is known to be ours, so its end is seen exactly, even if Windows later
/// reuses the process ID.
pub struct Watched {
    pub pid: u32,
    pub exe: String,
    handle: HANDLE,
}

impl Watched {
    /// Asks for the right to stop the process too. A process that refuses that (a sandboxed WebView2 renderer)
    /// is still watched with the right to see its end only.
    pub fn open(pid: u32, exe: &str) -> Watched {
        let handle = unsafe {
            let full = OpenProcess(SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE, 0, pid);
            if full.is_null() {
                OpenProcess(SYNCHRONIZE, 0, pid)
            } else {
                full
            }
        };
        Watched { pid, exe: exe.to_string(), handle }
    }

    /// False for a process that could not be opened at all.
    pub fn is_watched(&self) -> bool {
        !self.handle.is_null()
    }

    pub fn alive(&self) -> bool {
        !self.handle.is_null() && unsafe { WaitForSingleObject(self.handle, 0) } == WAIT_TIMEOUT
    }

    pub fn stop(&self) {
        if self.alive() {
            unsafe { TerminateProcess(self.handle, 1) };
        }
    }

    pub fn label(&self) -> String {
        format!("{}:{}", self.exe, self.pid)
    }
}

impl Drop for Watched {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe { CloseHandle(self.handle) };
            self.handle = std::ptr::null_mut();
        }
    }
}

/// A process this check started and the descendants it watches. Whatever is left running when this goes out of
/// scope, on any path including an early error, is stopped: only processes this check started are ever touched.
pub struct Started {
    pub child: Child,
    pub watched: Vec<Watched>,
}

impl Started {
    pub fn new(child: Child) -> Started {
        Started { child, watched: Vec::new() }
    }

    /// Opens a handle for every process in the child's tree now.
    pub fn watch_tree(&mut self) -> BTreeMap<u32, String> {
        let ours = tree(self.child.id());
        self.watched = ours.iter().map(|(&pid, exe)| Watched::open(pid, exe)).collect();
        ours
    }

    /// Waits up to `seconds` for every watched process to end; returns the ones still running.
    pub fn survivors_after(&self, seconds: u64) -> Vec<String> {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(seconds);
        while std::time::Instant::now() < deadline && self.watched.iter().any(Watched::alive) {
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        self.watched.iter().filter(|process| process.alive()).map(Watched::label).collect()
    }
}

impl Drop for Started {
    fn drop(&mut self) {
        if matches!(self.child.try_wait(), Ok(None)) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
        for process in &self.watched {
            process.stop();
        }
    }
}

/// The visible top-level window titled "Distill" that belongs to process `pid`.
pub fn window_of(pid: u32) -> Option<isize> {
    struct Search {
        pid: u32,
        found: Option<isize>,
    }
    unsafe extern "system" fn visit(window: *mut std::ffi::c_void, context: isize) -> i32 {
        let search = &mut *(context as *mut Search);
        let mut owner = 0u32;
        GetWindowThreadProcessId(window, &mut owner);
        let mut title = [0u16; 256];
        let length = GetWindowTextW(window, title.as_mut_ptr(), title.len() as i32).max(0) as usize;
        let named = String::from_utf16_lossy(&title[..length]) == "Distill";
        if owner == search.pid && IsWindowVisible(window) != 0 && named {
            search.found = Some(window as isize);
            return 0; // stop looking
        }
        1
    }
    let mut search = Search { pid, found: None };
    unsafe { EnumWindows(Some(visit), &mut search as *mut Search as isize) };
    search.found
}

/// Asks the window to close, as the close button does.
pub fn post_close(window: isize) {
    unsafe { PostMessageW(window as *mut std::ffi::c_void, WM_CLOSE, 0, 0) };
}

/// A Job Object that ends every process in it when the check lets go of it: a safety net for an engine
/// this check starts itself.
pub struct KillOnCloseJob(HANDLE);

impl KillOnCloseJob {
    pub fn new() -> Outcome<KillOnCloseJob> {
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return Err(format!("CreateJobObject failed: {}", std::io::Error::last_os_error()));
            }
            let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let size = std::mem::size_of_val(&limits) as u32;
            if SetInformationJobObject(job, JobObjectExtendedLimitInformation, &limits as *const _ as *const _, size) == 0 {
                let error = std::io::Error::last_os_error();
                CloseHandle(job);
                return Err(format!("SetInformationJobObject failed: {error}"));
            }
            Ok(KillOnCloseJob(job))
        }
    }

    pub fn assign(&self, child: &Child) -> Outcome<()> {
        let done = unsafe { AssignProcessToJobObject(self.0, child.as_raw_handle() as HANDLE) } != 0;
        if done {
            Ok(())
        } else {
            Err(format!("AssignProcessToJobObject failed: {}", std::io::Error::last_os_error()))
        }
    }
}

impl Drop for KillOnCloseJob {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

/// One listening IPv4 port owned by `pid` now, if there is one.
fn listening_port_now(pid: u32) -> Option<u16> {
    let mut size = 0u32;
    let mut buffer: Vec<u32> = Vec::new();
    for _ in 0..4 {
        let status = unsafe {
            GetExtendedTcpTable(buffer.as_mut_ptr() as *mut _, &mut size, 0, u32::from(AF_INET), TCP_TABLE_OWNER_PID_LISTENER, 0)
        };
        match status {
            0 => return first_port_of(&buffer, pid),
            122 => buffer = vec![0u32; (size as usize).div_ceil(4) + 16], // ERROR_INSUFFICIENT_BUFFER: the table grew
            _ => return None,
        }
    }
    None
}

fn first_port_of(buffer: &[u32], pid: u32) -> Option<u16> {
    unsafe {
        let table = buffer.as_ptr() as *const MIB_TCPTABLE_OWNER_PID;
        let rows: &[MIB_TCPROW_OWNER_PID] = std::slice::from_raw_parts((*table).table.as_ptr(), (*table).dwNumEntries as usize);
        // The port sits in the low 16 bits of dwLocalPort, in network byte order.
        rows.iter().find(|row| row.dwOwningPid == pid).map(|row| u16::from_be((row.dwLocalPort & 0xFFFF) as u16))
    }
}

/// The port the engine with this process ID listens on (the shell reads it from the engine's stdout, so a
/// check that only sees the shell has to ask Windows).
pub fn listening_port(pid: u32, seconds: u64) -> Outcome<u16> {
    wait_for(&format!("engine {pid} has a listening port"), seconds, || Ok(listening_port_now(pid)))
}
