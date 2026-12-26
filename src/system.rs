//! Small Unix platform helpers kept outside display backends.

use std::error::Error;
use std::ffi::CStr;
use std::fmt;
use std::mem::MaybeUninit;
use std::ptr;

const INITIAL_PASSWD_BUFFER: usize = 16 * 1024;
const MAX_PASSWD_BUFFER: usize = 1024 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HardeningError {
    CoreLimit(i32),
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    Dumpable(i32),
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    NoNewPrivs,
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    NoNewPrivsCheck(i32),
}

impl fmt::Display for HardeningError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CoreLimit(code) => write!(f, "could not disable core dumps (errno {code})"),
            #[cfg(any(target_os = "linux", target_os = "freebsd"))]
            Self::Dumpable(code) => {
                write!(f, "could not disable process dumpability (errno {code})")
            }
            #[cfg(any(target_os = "linux", target_os = "freebsd"))]
            Self::NoNewPrivs => f.write_str(
                "NoNewPrivs is active; PAM may need a privileged helper, so locking is unsafe",
            ),
            #[cfg(any(target_os = "linux", target_os = "freebsd"))]
            Self::NoNewPrivsCheck(code) => {
                write!(
                    f,
                    "could not check NoNewPrivs before locking (errno {code})"
                )
            }
        }
    }
}

impl Error for HardeningError {}

/// Disable process dumps before any password input is accepted.
pub fn harden_process() -> Result<(), HardeningError> {
    #[cfg(target_os = "linux")]
    {
        // PAM stacks such as pam_unix may invoke a setuid password helper.
        // With NoNewPrivs it cannot gain the rights needed to check shadow,
        // and a successful session lock could become impossible to unlock.
        // SAFETY: PR_GET_NO_NEW_PRIVS takes no pointer arguments.
        let no_new_privs = unsafe { libc::prctl(libc::PR_GET_NO_NEW_PRIVS, 0, 0, 0, 0) };
        if no_new_privs < 0 {
            return Err(HardeningError::NoNewPrivsCheck(last_errno()));
        }
        if no_new_privs != 0 {
            return Err(HardeningError::NoNewPrivs);
        }
    }

    #[cfg(target_os = "freebsd")]
    {
        // The same reason: unix-selfauth-helper is setuid.
        let mut status: libc::c_int = 0;
        procctl(libc::PROC_NO_NEW_PRIVS_STATUS, &mut status)
            .map_err(HardeningError::NoNewPrivsCheck)?;
        if status == libc::PROC_NO_NEW_PRIVS_ENABLE {
            return Err(HardeningError::NoNewPrivs);
        }
    }

    let limit = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: `limit` is a valid immutable `rlimit` for the duration of the
    // call and `RLIMIT_CORE` has no additional pointer requirements.
    if unsafe { libc::setrlimit(libc::RLIMIT_CORE, &limit) } != 0 {
        return Err(HardeningError::CoreLimit(last_errno()));
    }

    #[cfg(target_os = "linux")]
    {
        // SAFETY: `PR_SET_DUMPABLE` takes one integer argument; remaining
        // variadic arguments are explicitly zeroed.
        if unsafe { libc::prctl(libc::PR_SET_DUMPABLE, 0, 0, 0, 0) } != 0 {
            return Err(HardeningError::Dumpable(last_errno()));
        }
    }
    #[cfg(target_os = "freebsd")]
    {
        // Neither core dumps nor debuggers. Programs PAM runs are not affected.
        let mut control: libc::c_int = libc::PROC_TRACE_CTL_DISABLE;
        procctl(libc::PROC_TRACE_CTL, &mut control).map_err(HardeningError::Dumpable)?;
    }
    Ok(())
}

/// Applies a command that takes one integer to this process.
#[cfg(target_os = "freebsd")]
fn procctl(command: libc::c_int, value: &mut libc::c_int) -> Result<(), i32> {
    // SAFETY: the callers only use commands whose argument is one `int`, and
    // `value` is a valid one for the duration of the call.
    let result = unsafe {
        libc::procctl(
            libc::P_PID,
            libc::getpid().into(),
            command,
            ptr::from_mut(value).cast(),
        )
    };
    if result == 0 {
        Ok(())
    } else {
        Err(last_errno())
    }
}

fn last_errno() -> i32 {
    std::io::Error::last_os_error().raw_os_error().unwrap_or(-1)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UserError {
    NotFound,
    InvalidEncoding,
    BufferLimit,
    AllocationFailed,
    System(i32),
}

impl fmt::Display for UserError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound => f.write_str("current user has no passwd entry"),
            Self::InvalidEncoding => f.write_str("current username is not valid UTF-8"),
            Self::BufferLimit => f.write_str("passwd entry exceeds the internal buffer limit"),
            Self::AllocationFailed => f.write_str("could not allocate passwd lookup buffer"),
            Self::System(code) => write!(f, "getpwuid_r failed with error {code}"),
        }
    }
}

impl Error for UserError {}

/// Resolve the real UID through the system passwd database. Environment
/// variables are intentionally not trusted for authentication identity.
pub fn current_username() -> Result<String, UserError> {
    // SAFETY: `getuid` has no arguments or preconditions.
    let uid = unsafe { libc::getuid() };
    let mut size = INITIAL_PASSWD_BUFFER;

    loop {
        let mut buffer = Vec::new();
        buffer
            .try_reserve_exact(size)
            .map_err(|_| UserError::AllocationFailed)?;
        buffer.resize(size, 0_u8);

        let mut entry = MaybeUninit::<libc::passwd>::zeroed();
        let mut result = ptr::null_mut();
        // SAFETY: `entry` points to writable storage, `buffer` is writable for
        // exactly `size` bytes, and `result` is a valid out-pointer. Pointers
        // returned inside `entry` remain valid while `buffer` is alive.
        let status = unsafe {
            libc::getpwuid_r(
                uid,
                entry.as_mut_ptr(),
                buffer.as_mut_ptr().cast(),
                size,
                &mut result,
            )
        };

        if status == libc::ERANGE {
            size = size.checked_mul(2).ok_or(UserError::BufferLimit)?;
            if size > MAX_PASSWD_BUFFER {
                return Err(UserError::BufferLimit);
            }
            continue;
        }
        if status != 0 {
            return Err(UserError::System(status));
        }
        if result.is_null() {
            return Err(UserError::NotFound);
        }

        // SAFETY: successful `getpwuid_r` returns a valid NUL-terminated
        // `pw_name` pointer into `buffer` for the lifetime of this scope.
        let name = unsafe { CStr::from_ptr((*entry.as_ptr()).pw_name) };
        return name
            .to_str()
            .map(str::to_owned)
            .map_err(|_| UserError::InvalidEncoding);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_a_nonempty_current_username() {
        let username = current_username().unwrap();
        assert!(!username.is_empty());
        assert!(!username.as_bytes().contains(&0));
    }
}
