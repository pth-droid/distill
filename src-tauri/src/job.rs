//! Windows owns the process tree when the shell exits, including an unexpected exit.
use std::os::windows::io::AsRawHandle;
use std::process::Child;
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
    SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};

pub struct ProcessJob(usize);

impl ProcessJob {
    pub fn attach(child: &Child) -> Result<Self, String> {
        unsafe {
            let handle = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if handle.is_null() {
                return Err(std::io::Error::last_os_error().to_string());
            }
            let job = Self(handle as usize);
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            if SetInformationJobObject(
                handle,
                JobObjectExtendedLimitInformation,
                &info as *const _ as _,
                std::mem::size_of_val(&info) as u32,
            ) == 0
            {
                return Err(std::io::Error::last_os_error().to_string());
            }
            if AssignProcessToJobObject(handle, child.as_raw_handle() as _) == 0 {
                return Err(std::io::Error::last_os_error().to_string());
            }
            Ok(job)
        }
    }
}

impl Drop for ProcessJob {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0 as _);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        process::Command,
        thread,
        time::{Duration, Instant},
    };
    #[test]
    fn closing_job_stops_its_process() {
        let mut child = Command::new("ping")
            .args(["-n", "30", "127.0.0.1"])
            .spawn()
            .unwrap();
        let job = ProcessJob::attach(&child).unwrap();
        drop(job);
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if child.try_wait().unwrap().is_some() {
                return;
            }
            thread::sleep(Duration::from_millis(50));
        }
        let _ = child.kill();
        panic!("process survived job close");
    }

    #[test]
    fn closing_job_stops_descendants() {
        use windows_sys::Win32::System::Threading::{OpenProcess, WaitForSingleObject};
        let dir = std::env::temp_dir().join(format!("distill-job-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let signal = dir.join("start");
        let pid_file = dir.join("pid");
        let script = format!("while (!(Test-Path -LiteralPath '{}')) {{ Start-Sleep -Milliseconds 50 }}; $p=Start-Process ping.exe -ArgumentList '-n','30','127.0.0.1' -WindowStyle Hidden -PassThru; Set-Content -LiteralPath '{}' -Value $p.Id; Wait-Process -Id $p.Id", signal.display(), pid_file.display());
        let mut parent = Command::new("powershell")
            .args(["-NoProfile", "-Command", &script])
            .spawn()
            .unwrap();
        let job = ProcessJob::attach(&parent).unwrap();
        std::fs::write(&signal, "go").unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        while !pid_file.is_file() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(50));
        }
        let pid: u32 = std::fs::read_to_string(&pid_file)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        let handle = unsafe { OpenProcess(0x0010_0000, 0, pid) };
        assert!(!handle.is_null());
        drop(job);
        assert_eq!(
            unsafe { WaitForSingleObject(handle, 5000) },
            0,
            "descendant survived job close"
        );
        unsafe {
            CloseHandle(handle);
        }
        parent.wait().unwrap();
        std::fs::remove_file(signal).unwrap();
        std::fs::remove_file(pid_file).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
}
