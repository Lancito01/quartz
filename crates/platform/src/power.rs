//! The only place that locks, puts to sleep, signs out, restarts or shuts down this PC. `run` takes `takeover`'s `Yes`,
//! which nothing that could be a test gets.

use crate::takeover::Yes;
use windows::Win32::{
    Foundation::{CloseHandle, ERROR_NOT_ALL_ASSIGNED, GetLastError, HANDLE},
    Security::*,
    System::{
        Power::SetSuspendState, Shutdown::*, SystemInformation::GetTickCount64, Threading::*,
    },
};
use windows_core::Result;

#[derive(Clone, Copy, Debug)]
pub enum Do {
    Lock,
    Sleep,
    SignOut,
    Restart,
    ShutDown,
}

/// What came of asking.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Done,
    /// Nothing was asked of Windows, as this may be a test.
    Refused,
    /// Why Windows won't, for the flyout to show.
    Failed(String),
}

/// In seconds. It also counts while the PC sleeps, and has nothing to do with the time of day.
pub fn now() -> f64 {
    unsafe { GetTickCount64() as f64 / 1000.0 }
}

/// Can take as long as the PC sleeps.
pub fn run(ask: Do, _: Yes) -> Outcome {
    match really(ask) {
        Ok(()) => Outcome::Done,
        Err(error) if error.code() == ERROR_NOT_ALL_ASSIGNED.to_hresult() => {
            Outcome::Failed("This account isn't allowed to".into())
        }
        Err(error) => Outcome::Failed(error.message()),
    }
}

/// Never by force, so that programs can still save or object. Only `run` calls this.
fn really(ask: Do) -> Result<()> {
    let exit =
        |how| unsafe { ExitWindowsEx(how, SHTDN_REASON_MAJOR_OTHER | SHTDN_REASON_FLAG_PLANNED) };
    match ask {
        Do::Lock => unsafe { LockWorkStation() },
        Do::Sleep => {
            take_right()?;
            match unsafe { SetSuspendState(false, false, false) } {
                true => Ok(()),
                false => Err(windows_core::Error::from_thread()),
            }
        }
        Do::SignOut => exit(EWX_LOGOFF),
        Do::Restart => {
            take_right()?;
            exit(EWX_REBOOT)
        }
        // As the start menu does it, which makes the next start quicker where that's on.
        Do::ShutDown => {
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
