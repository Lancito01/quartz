//! The only place that locks, puts to sleep, signs out, restarts or shuts down this PC. Everything goes through `run`,
//! which refuses whenever this could be a test.

use quartz_core::power::Action;
use windows::Win32::{
    Foundation::{CloseHandle, ERROR_NOT_ALL_ASSIGNED, GetLastError, HANDLE},
    Security::*,
    System::{Power::SetSuspendState, Shutdown::*, Threading::*},
};
use windows_core::Result;

/// What came of asking.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Done,
    /// Nothing was asked of Windows, as this may be a test.
    Refused,
    /// Why Windows won't, for the flyout to show.
    Failed(String),
}

/// Only the owner's own copy may, which has neither variable and isn't built for tests.
fn allowed(home: bool, pretend: bool, test: bool) -> bool {
    !home && !pretend && !test
}

/// Whether this can only be the owner's own copy.
pub fn is_real() -> bool {
    let set = |name| std::env::var_os(name).is_some();
    allowed(set("QUARTZ_HOME"), set("QUARTZ_PRETEND"), cfg!(test))
}

/// Can take as long as the PC sleeps.
pub fn run(action: Action) -> Outcome {
    if !is_real() {
        return Outcome::Refused;
    }
    match really(action) {
        Ok(()) => Outcome::Done,
        Err(error) if error.code() == ERROR_NOT_ALL_ASSIGNED.to_hresult() => {
            Outcome::Failed("This account isn't allowed to".into())
        }
        Err(error) => Outcome::Failed(error.message()),
    }
}

/// Never by force, so that programs can still save or object. Only `run` calls this.
fn really(action: Action) -> Result<()> {
    let exit =
        |how| unsafe { ExitWindowsEx(how, SHTDN_REASON_MAJOR_OTHER | SHTDN_REASON_FLAG_PLANNED) };
    match action {
        Action::Lock => unsafe { LockWorkStation() },
        // The bar does that itself.
        Action::Quit => Ok(()),
        Action::Sleep => {
            take_right()?;
            match unsafe { SetSuspendState(false, false, false) } {
                true => Ok(()),
                false => Err(windows_core::Error::from_thread()),
            }
        }
        Action::SignOut => exit(EWX_LOGOFF),
        Action::Restart => {
            take_right()?;
            exit(EWX_REBOOT)
        }
        // As the start menu does it, which makes the next start quicker where that's on.
        Action::ShutDown => {
            take_right()?;
            exit(EWX_SHUTDOWN | EWX_POWEROFF | EWX_HYBRID_SHUTDOWN)
        }
    }
}

/// Everyone usually has it, but has to say that they're using it.
fn take_right() -> Result<()> {
    unsafe {
        let mut token = HANDLE::default();
        let wanted = TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY;
        OpenProcessToken(GetCurrentProcess(), wanted, &mut token)?;
        let take = || {
            let mut right = TOKEN_PRIVILEGES {
                PrivilegeCount: 1,
                ..Default::default()
            };
            right.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;
            LookupPrivilegeValueW(None, SE_SHUTDOWN_NAME, &mut right.Privileges[0].Luid)?;
            AdjustTokenPrivileges(token, false, Some(&right), 0, None, None)?;
            // It succeeds without having given it.
            match GetLastError() {
                ERROR_NOT_ALL_ASSIGNED => Err(ERROR_NOT_ALL_ASSIGNED.to_hresult().into()),
                _ => Ok(()),
            }
        };
        let taken = take();
        _ = CloseHandle(token);
        taken
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only the decision, as nothing here may come near the rest.
    #[test]
    fn nothing_that_could_be_a_test_reaches_windows() {
        for bits in 0..8 {
            let [home, pretend, test] = [1, 2, 4].map(|bit| bits & bit != 0);
            assert_eq!(allowed(home, pretend, test), bits == 0, "{bits:03b}");
        }
        assert!(!allowed(false, false, cfg!(test)));
    }
}
