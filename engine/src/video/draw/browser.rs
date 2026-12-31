//! The browser of a drawing: which one, how it is started, and that it ends with all that belongs to it.

use std::ffi::OsString;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use super::Browser;
use crate::video::VideoError;

/// HTML-in-Canvas is stable from this version on (spec, section 2).
const LEAST_VERSION: u16 = 157;
const PREFIX: &str = "distill-drawing-";
const ID_BYTES: usize = 12;
const OWNER: &str = "owner";
/// How long the end of a browser is waited for. It takes some milliseconds.
const END_LIMIT: Duration = Duration::from_secs(5);

/// The first browser that is new enough. An old Edge does not hide a newer Chrome: it is passed over.
pub(super) fn find() -> Result<Browser, VideoError> {
    let found = crate::slide_export::browsers()
        .map_err(|_| missing("The DISTILL_BROWSER environment variable names a program that is not there. Fix it or remove it to make a video."))?;
    choose(found.map(PathBuf::from), file_version)
}

fn choose(found: impl Iterator<Item = PathBuf>, version: impl Fn(&Path) -> Option<[u16; 4]>) -> Result<Browser, VideoError> {
    let mut old = false;
    for path in found {
        match version(&path) {
            Some(version) if version[0] >= LEAST_VERSION => {
                return Ok(Browser { path, version: version.map(|part| part.to_string()).join(".") });
            }
            _ => old = true,
        }
    }
    if old {
        return Err(VideoError::new(
            "browser_old",
            format!("A video needs Microsoft Edge or Google Chrome of version {LEAST_VERSION} or later. Update the browser, then try again."),
        ));
    }
    Err(missing(&format!(
        "A video needs Microsoft Edge or Google Chrome of version {LEAST_VERSION} or later, and neither was found on this computer. Install one, then try again."
    )))
}

fn missing(message: &str) -> VideoError {
    VideoError::new("browser_missing", message)
}

/// The version in the program file. The program is not started.
#[cfg(windows)]
fn file_version(program: &Path) -> Option<[u16; 4]> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW, VS_FIXEDFILEINFO};

    let name: Vec<u16> = program.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: `name` ends with a zero and `block` has the size that Windows asked for. The answer of `VerQueryValueW`
    // points into `block`, which lives longer than the read, and is read only when it is as long as the structure.
    unsafe {
        let size = GetFileVersionInfoSizeW(name.as_ptr(), std::ptr::null_mut());
        if size == 0 {
            return None;
        }
        let mut block = vec![0_u8; size as usize];
        if GetFileVersionInfoW(name.as_ptr(), 0, size, block.as_mut_ptr() as _) == 0 {
            return None;
        }
        let (mut fixed, mut length) = (std::ptr::null_mut(), 0);
        let root = ['\\' as u16, 0];
        if VerQueryValueW(block.as_ptr() as _, root.as_ptr(), &mut fixed, &mut length) == 0
            || (length as usize) < std::mem::size_of::<VS_FIXEDFILEINFO>()
        {
            return None;
        }
        let fixed = (fixed as *const VS_FIXEDFILEINFO).read_unaligned();
        let (high, low) = (fixed.dwFileVersionMS, fixed.dwFileVersionLS);
        Some([(high >> 16) as u16, high as u16, (low >> 16) as u16, low as u16])
    }
}

#[cfg(not(windows))]
fn file_version(_: &Path) -> Option<[u16; 4]> {
    None
}

/// What the browser is started with. Its sandbox stays on: no flag here may weaken it. The host rule leaves it no
/// address but this computer, for what the other flags do not turn off.
pub(super) fn arguments(profile: &Path, address: &str, width: u64, height: u64) -> Vec<OsString> {
    let mut user_data = OsString::from("--user-data-dir=");
    user_data.push(profile);
    let mut given: Vec<OsString> = vec!["--headless=new".into(), user_data];
    given.extend(
        [
            "--no-first-run", "--no-default-browser-check", "--disable-default-apps", "--disable-extensions",
            "--disable-component-extensions-with-background-pages", "--disable-sync", "--allow-browser-signin=false",
            "--disable-background-networking", "--disable-component-update", "--disable-domain-reliability", "--disable-breakpad",
            "--no-pings", "--no-proxy-server", "--host-resolver-rules=MAP * ~NOTFOUND , EXCLUDE 127.0.0.1", "--mute-audio",
            "--hide-scrollbars", "--force-device-scale-factor=1", "--force-color-profile=srgb", "--disable-frame-rate-limit",
            "--disable-gpu-vsync", "--disable-renderer-backgrounding", "--disable-background-timer-throttling",
        ]
        .map(OsString::from),
    );
    // The window is larger than the picture, so that no part of the stage lies outside it.
    given.push(format!("--window-size={},{}", width + 100, height + 200).into());
    given.push(address.into());
    given
}

/// A temporary folder for one browser. An engine that is killed leaves it behind; `sweep` then finds that nobody holds
/// its `owner` file any more.
struct Profile {
    root: PathBuf,
    owner: Option<File>,
}

impl Profile {
    fn create(parent: &Path) -> std::io::Result<Self> {
        let root = parent.join(format!("{PREFIX}{}", crate::random_hex(ID_BYTES)));
        std::fs::create_dir(&root)?;
        let mut profile = Self { root, owner: None };
        profile.owner = Some(alone(&profile.root.join(OWNER), true)?);
        std::fs::create_dir(profile.folder())?;
        Ok(profile)
    }

    fn folder(&self) -> PathBuf {
        self.root.join("profile")
    }

    /// What a killed engine leaves: the folder, and nobody who holds it.
    #[cfg(test)]
    fn abandon(mut self) -> PathBuf {
        self.owner = None;
        std::mem::take(&mut self.root)
    }
}

impl Drop for Profile {
    fn drop(&mut self) {
        self.owner = None;
        if self.root.as_os_str().is_empty() {
            return;
        }
        // A process that was just ended may hold a file for a moment.
        for _ in 0..100 {
            if std::fs::remove_dir_all(&self.root).is_ok() || !self.root.exists() {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

/// Opens a file so that nobody else can open it while the handle lives.
fn alone(path: &Path, create: bool) -> std::io::Result<File> {
    let mut options = File::options();
    options.write(true).create_new(create);
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::share_mode(&mut options, 0);
    options.open(path)
}

/// Removes the folders of drawings whose engine is gone. Only a real folder of the exact name of a drawing is touched.
pub(super) fn sweep(parent: &Path) {
    let Ok(entries) = std::fs::read_dir(parent) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let named = name.to_str().and_then(|name| name.strip_prefix(PREFIX)).is_some_and(|id| {
            id.len() == ID_BYTES * 2 && id.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
        });
        if !named || !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            continue;
        }
        let gone = match alone(&entry.path().join(OWNER), false) {
            Ok(_) => true,
            // A removal that stopped halfway, or a drawing that starts at this moment.
            Err(error) => error.kind() == std::io::ErrorKind::NotFound && older_than_an_hour(&entry),
        };
        if gone {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

fn older_than_an_hour(entry: &std::fs::DirEntry) -> bool {
    let age = entry.metadata().and_then(|data| data.modified()).ok().and_then(|at| at.elapsed().ok());
    age.is_some_and(|age| age > Duration::from_secs(3600))
}

/// The process of the browser of a drawing. Without `without_compat_layer` it would end at once and hand its work to
/// a process that the drawing does not watch.
fn browser_command(program: &Path, arguments: Vec<OsString>) -> Command {
    let mut command = Command::new(program);
    command.args(arguments).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    crate::slide_export::without_compat_layer(&mut command);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
    command
}

/// A running browser with everything it started. Dropping it ends them all, waits for that and removes the profile.
pub(super) struct Running {
    child: Child,
    job: job::Job,
    /// The last field: it is dropped after the processes are gone.
    _profile: Profile,
}

impl Running {
    /// Starts the program with a profile of its own below `parent`. `arguments` gets the folder of the profile.
    pub(super) fn start(program: &Path, arguments: impl FnOnce(&Path) -> Vec<OsString>, parent: &Path) -> std::io::Result<Self> {
        let profile = Profile::create(parent)?;
        let mut command = browser_command(program, arguments(&profile.folder()));
        let mut child = command.spawn()?;
        match job::Job::holding(&child) {
            Ok(job) => Ok(Self { child, job, _profile: profile }),
            // Without the job nothing would end what the browser starts, so it does not run at all.
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                Err(error)
            }
        }
    }

    pub(super) fn has_ended(&mut self) -> bool {
        !matches!(self.child.try_wait(), Ok(None))
    }

    /// What the browser ended with; none while it runs.
    pub(super) fn exit_code(&mut self) -> Option<i32> {
        self.child.try_wait().ok().flatten().and_then(|status| status.code())
    }

}

impl Drop for Running {
    fn drop(&mut self) {
        let until = Instant::now() + END_LIMIT;
        loop {
            // Once more when a process was started while the others ended.
            self.job.end_all(until);
            if (self.has_ended() && self.job.is_empty()) || Instant::now() >= until {
                return;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }
}

/// A job object that holds the browser and everything it starts, as for a picture call (`providers::cli_picture`). It
/// ends them all when its handle closes, so also when the engine is killed.
#[cfg(windows)]
mod job {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectBasicAccountingInformation, JobObjectBasicProcessIdList,
        JobObjectExtendedLimitInformation, QueryInformationJobObject, SetInformationJobObject, TerminateJobObject, JOBOBJECT_BASIC_ACCOUNTING_INFORMATION,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };
    use windows_sys::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};

    pub struct Job(HANDLE);

    // SAFETY: a job handle may be used and closed from any thread.
    unsafe impl Send for Job {}

    impl Job {
        pub fn holding(child: &std::process::Child) -> std::io::Result<Job> {
            // SAFETY: plain Win32 calls on a handle that this function creates and `Job` closes, and on the handle of a
            // child that was not waited for.
            unsafe {
                let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if job.is_null() {
                    return Err(std::io::Error::last_os_error());
                }
                let job = Job(job);
                let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                let size = std::mem::size_of_val(&info) as u32;
                if SetInformationJobObject(job.0, JobObjectExtendedLimitInformation, &info as *const _ as _, size) == 0
                    || AssignProcessToJobObject(job.0, child.as_raw_handle() as HANDLE) == 0
                {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(job)
            }
        }

        /// Ends every process of the job and waits until they are gone, at the latest until `until`. The count of the job
        /// does not say that: it is zero some milliseconds before the last process is really gone.
        pub fn end_all(&self, until: Instant) {
            let processes = self.processes();
            // SAFETY: the handle is the job this value owns.
            unsafe {
                TerminateJobObject(self.0, 1);
            }
            for process in processes {
                process.is_gone(until.saturating_duration_since(Instant::now()));
            }
        }

        /// No process of the job lives any more.
        pub fn is_empty(&self) -> bool {
            // SAFETY: the handle is the job this value owns, and the buffer is the structure that is asked for.
            unsafe {
                let mut info: JOBOBJECT_BASIC_ACCOUNTING_INFORMATION = std::mem::zeroed();
                let size = std::mem::size_of_val(&info) as u32;
                let read = QueryInformationJobObject(self.0, JobObjectBasicAccountingInformation, &mut info as *mut _ as _, size, std::ptr::null_mut());
                read != 0 && info.ActiveProcesses == 0
            }
        }

        /// The processes of the job that live now. A held process keeps its number, so it is never taken for another one.
        pub fn processes(&self) -> Vec<Process> {
            // Two counters of 32 bits, then the ids, each as wide as a pointer.
            let mut list = [0_usize; 257];
            // SAFETY: the buffer is as long as the size that is given, and aligned for the ids. Each handle is checked and
            // then owned by one `Process`.
            unsafe {
                QueryInformationJobObject(self.0, JobObjectBasicProcessIdList, list.as_mut_ptr() as _, std::mem::size_of_val(&list) as u32, std::ptr::null_mut());
                let count = (list[0] >> 32).min(256);
                let opened = list[1..=count].iter().map(|pid| OpenProcess(PROCESS_SYNCHRONIZE, 0, *pid as u32));
                opened.filter(|handle| !handle.is_null()).map(|handle| Process(OwnedHandle::from_raw_handle(handle as _))).collect()
            }
        }
    }

    pub struct Process(OwnedHandle);

    impl Process {
        /// Whether the process is gone, at the latest after `limit`.
        pub fn is_gone(&self, limit: Duration) -> bool {
            // SAFETY: the handle is the process this value owns.
            unsafe { WaitForSingleObject(self.0.as_raw_handle() as HANDLE, limit.as_millis() as u32) == WAIT_OBJECT_0 }
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            // SAFETY: the handle is owned by this value and closed once.
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

#[cfg(not(windows))]
mod job {
    pub struct Job;

    impl Job {
        pub fn holding(_: &std::process::Child) -> std::io::Result<Job> {
            Err(std::io::ErrorKind::Unsupported.into())
        }

        pub fn end_all(&self, _: std::time::Instant) {}

        pub fn is_empty(&self) -> bool {
            true
        }

        pub fn processes(&self) -> Vec<Process> {
            Vec::new()
        }
    }

    pub struct Process;

    impl Process {
        pub fn is_gone(&self, _: std::time::Duration) -> bool {
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api_tests::{env_changes, EnvChange};

    fn found(list: &[(&str, Option<u16>)]) -> Result<Browser, VideoError> {
        let versions: Vec<_> = list.iter().map(|(name, major)| (PathBuf::from(name), *major)).collect();
        let paths: Vec<_> = versions.iter().map(|(path, _)| path.clone()).collect();
        choose(paths.into_iter(), |path| {
            let major = versions.iter().find(|(known, _)| known == path)?.1?;
            Some([major, 0, 4402, 72])
        })
    }

    // AC-V12: version 157 or later, the first in the order of the app.
    #[test]
    fn the_first_browser_that_is_new_enough_is_taken() {
        let edge = found(&[("edge", Some(157)), ("chrome", Some(200))]).unwrap();
        assert_eq!(edge, Browser { path: "edge".into(), version: "157.0.4402.72".into() });
        let chrome = found(&[("edge", Some(156)), ("chrome", Some(159))]).unwrap();
        assert_eq!(chrome.path, PathBuf::from("chrome"), "an old Edge hid a new Chrome");
        assert_eq!(found(&[("strange", None), ("chrome", Some(159))]).unwrap().path, PathBuf::from("chrome"));
    }

    #[test]
    fn no_browser_and_an_old_browser_have_their_own_code() {
        let none = found(&[]).unwrap_err();
        assert_eq!(none.code, "browser_missing");
        assert!(none.message.contains("Microsoft Edge") && none.message.contains("157"), "{none:?}");
        for old in [&[("edge", Some(156)), ("chrome", Some(120))][..], &[("strange", None)]] {
            let old = found(old).unwrap_err();
            assert_eq!(old.code, "browser_old");
            assert!(old.message.contains("Update") && old.message.contains("157"), "{old:?}");
        }
    }

    #[test]
    fn the_version_is_read_from_the_program_file() {
        let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");
        let windows = file_version(&system.join("kernel32.dll")).unwrap();
        assert!(windows[0] >= 6 && windows[2] > 0, "{windows:?}");
        let folder = Folder::new("version");
        let plain = folder.0.join("không có 'số' 100%.exe");
        std::fs::write(&plain, b"not a program").unwrap();
        assert_eq!(file_version(&plain), None);
        assert_eq!(file_version(&folder.0.join("gone.exe")), None);
    }

    /// The real search: a program without a version, named by the variable, is an old browser; a name without a file is
    /// a missing one, and its message holds no path.
    #[test]
    fn the_browser_of_the_environment_is_the_only_one_asked() {
        let folder = Folder::new("variable");
        let program = folder.0.join("msedge.exe");
        std::fs::write(&program, b"").unwrap();
        let _lock = env_changes();
        let mut env = EnvChange::new();
        env.set("DISTILL_BROWSER", Some(program.as_os_str()));
        assert_eq!(find().unwrap_err().code, "browser_old");
        env.set("DISTILL_BROWSER", Some(folder.0.join("gone.exe").as_os_str()));
        let gone = find().unwrap_err();
        assert_eq!(gone.code, "browser_missing");
        assert!(!gone.message.contains('\\'), "{gone:?}");
    }

    #[test]
    fn a_browser_for_a_video_does_not_get_the_compatibility_flag_of_windows() {
        let command = browser_command(Path::new("msedge"), Vec::new());
        assert!(command.get_envs().any(|(name, value)| name == "__COMPAT_LAYER" && value.is_none()));
    }

    // AC-V13: the sandbox stays on, the profile is the temporary one, and nothing asks for a window, a sign-in or the network.
    #[test]
    fn the_browser_is_started_alone_and_with_its_sandbox() {
        let profile = Path::new(r"C:\Tiếng Việt 'x' 100%\profile");
        let given: Vec<String> = arguments(profile, "http://127.0.0.1:5000/video-draw/ab", 1080, 1920)
            .into_iter().map(|argument| argument.into_string().unwrap()).collect();
        for wanted in [
            "--headless=new", r"--user-data-dir=C:\Tiếng Việt 'x' 100%\profile", "--no-first-run", "--disable-extensions", "--disable-sync",
            "--disable-background-networking", "--disable-component-update", "--allow-browser-signin=false", "--no-proxy-server",
            "--force-device-scale-factor=1",
        ] {
            assert!(given.iter().any(|flag| flag == wanted), "{wanted} is not in {given:?}");
        }
        assert_eq!(given.last().unwrap(), "http://127.0.0.1:5000/video-draw/ab");
        for never in ["sandbox", "disable-gpu\0", "remote-debugging", "disable-web-security", "single-process", "disable-site-isolation"] {
            assert!(!given.iter().any(|flag| format!("{flag}\0").contains(never)), "{never} is in {given:?}");
        }
    }

    // The folder of an engine that is gone is removed; the one of a live drawing and every other folder stay.
    #[test]
    fn a_folder_left_by_a_killed_engine_is_swept() {
        let folder = Folder::new("sweep");
        let live = Profile::create(&folder.0).unwrap();
        let left = Profile::create(&folder.0).unwrap();
        std::fs::create_dir_all(left.folder().join("Default")).unwrap();
        std::fs::write(left.folder().join("Default").join("Cookies"), b"x").unwrap();
        let left = left.abandon();
        let other = folder.0.join("distill-drawing-notes");
        std::fs::create_dir(&other).unwrap();
        sweep(&folder.0);
        assert!(live.root.is_dir() && other.is_dir());
        assert!(!left.exists(), "the left folder stayed");
        let root = live.root.clone();
        drop(live);
        assert!(!root.exists(), "the folder outlived its drawing");
    }

    /// The process and what it started end together, also when a stranger's process of the same program runs beside it.
    #[test]
    fn everything_that_was_started_ends_with_the_drop() {
        let gone = |process: &job::Process| process.is_gone(Duration::ZERO);
        let folder = Folder::new("tree");
        let shell = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join(r"System32\cmd.exe");
        let running = Running::start(&shell, |_| ["/d", "/c", "ping -n 60 127.0.0.1 & ping -n 60 127.0.0.1"].map(OsString::from).to_vec(), &folder.0).unwrap();
        let mut most = 0;
        for _ in 0..600 { // up to 30 s: a busy computer starts a program slowly
            most = most.max(running.job.processes().len());
            if most >= 3 {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(most >= 3, "the shell, its console and its child are not all held: {most}");
        let (held, root) = (running.job.processes(), running._profile.root.clone());
        assert!(root.is_dir() && held.len() >= 3 && !held.iter().any(gone));
        // The step of the drop that ends them: what the drop does after it would hide a process that still lives.
        running.job.end_all(Instant::now() + END_LIMIT);
        assert_eq!(held.iter().filter(|process| !gone(process)).count(), 0, "a process lives on");
        drop(running);
        assert!(!root.exists(), "the profile stayed");
    }

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let folder = std::env::temp_dir().join(format!("distill draw 'Tiếng Việt' 100% %d {name} {}", crate::random_hex(6)));
            std::fs::create_dir_all(&folder).unwrap();
            Self(folder)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}
