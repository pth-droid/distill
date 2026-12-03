//! The engine's tools (yt-dlp, ffmpeg, transcribe-cli, a browser for export)
//! end when the engine ends, even when no desktop shell put the engine in its
//! Job Object: the shell failed before attaching it (brief risk 20.4), or the
//! engine runs on its own. Windows nests this job inside the shell's job.

/// Puts this process in a new kill-on-close Job Object whose only handle this
/// process holds, never closed on purpose: when the process ends, for any
/// reason, Windows closes the handle and ends every process still in the job.
/// Children inherit the job when they start, so call this before any child.
#[cfg(windows)]
pub fn contain_children() -> Result<(), String> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if job.is_null() {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let ready = SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            &info as *const _ as _,
            std::mem::size_of_val(&info) as u32,
        ) != 0
            && AssignProcessToJobObject(job, GetCurrentProcess()) != 0;
        if !ready {
            let error = std::io::Error::last_os_error().to_string();
            CloseHandle(job);
            return Err(error);
        }
        Ok(())
    }
}

#[cfg(not(windows))]
pub fn contain_children() -> Result<(), String> {
    Ok(())
}
