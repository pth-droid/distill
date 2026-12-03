//! Shared parts of the two process checks (verify-lifecycle and verify-child-stdin).
//! Windows only: the checks look at Windows processes, windows and Job Objects.

#[cfg(not(windows))]
compile_error!("the process checks run on Windows only");

pub mod engine;
pub mod http;
pub mod procs;
pub mod util;

/// Every fallible step reports a plain sentence, which the check prints as the reason for a FAIL.
pub type Outcome<T> = Result<T, String>;
