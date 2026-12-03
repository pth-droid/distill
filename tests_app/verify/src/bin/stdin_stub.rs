// Stand-in for yt-dlp in verify-child-stdin. It prints `{}` (a video with no captions) and exits.
//
// Why it touches stdin first: the real yt-dlp is a Python program, and the Python start-up wraps stdin in a
// buffered reader, which asks the stdin handle for its current file position (the C library's _lseeki64,
// which calls SetFilePointerEx). On Windows that call waits for the file object's lock. If the handle is the
// engine's own stdin pipe, the engine holds that lock for as long as its stop watcher has a read pending on
// it, so the call (and the whole Python start-up) does not return until the shell closes the pipe. Found by
// experiment: GetFileType and GetConsoleMode on the same handle return at once; SetFilePointerEx,
// PeekNamedPipe, GetNamedPipeInfo and GetFileInformationByHandle block. A tool given NUL as stdin is
// not affected, which is what the engine's take_stdin() arranges.
//
// This stub makes the one call that Python makes, so no Python is needed and the check still fails
// when a tool shares the watched pipe.
use std::io::Write;

#[cfg(windows)]
fn ask_stdin_position() {
    use windows_sys::Win32::Storage::FileSystem::{SetFilePointerEx, FILE_CURRENT};
    use windows_sys::Win32::System::Console::{GetStdHandle, STD_INPUT_HANDLE};
    unsafe {
        let stdin = GetStdHandle(STD_INPUT_HANDLE);
        let mut position = 0i64;
        // The answer does not matter (a pipe cannot seek); only that the call returns.
        SetFilePointerEx(stdin, 0, &mut position, FILE_CURRENT);
    }
}

#[cfg(not(windows))]
fn ask_stdin_position() {}

fn main() {
    ask_stdin_position();
    let mut out = std::io::stdout();
    let _ = out.write_all(b"{}");
    let _ = out.flush();
}
