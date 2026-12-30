//! Starts a process that may do nothing but compute and talk back through two pipes, for code that isn't Quartz's own:
//! in an AppContainer without any capability (no network, none of the user's files), without win32k (no windows, screen,
//! clipboard or keys) and in a job that ends with Quartz (no children, capped memory and processor).

use std::{
    ffi::OsString, fs::File, os::windows::ffi::OsStrExt, os::windows::io::FromRawHandle, path::Path,
};
use windows::Win32::{
    Foundation::*,
    Security::{
        Authorization::*,
        Isolation::{CreateAppContainerProfile, DeriveAppContainerSidFromAppContainerName},
        *,
    },
    Storage::FileSystem::{FILE_GENERIC_EXECUTE, FILE_GENERIC_READ},
    System::{JobObjects::*, Pipes::CreatePipe, Threading::*},
};
use windows_core::{Error, HRESULT, HSTRING, PCWSTR, PWSTR, Result, w};

/// Not in the crate: `PROCESS_CREATION_MITIGATION_POLICY_WIN32K_SYSTEM_CALL_DISABLE_ALWAYS_ON`.
const NO_WIN32K: u64 = 1 << 28;
const CHILD_RESTRICTED: u32 = 1;

/// How much memory it may commit, and how much of all processors it may use, in hundredths of a percent.
const MEMORY: usize = 256 * 1024 * 1024;
const PROCESSOR: u32 = 1000;

struct Owned(HANDLE);

impl Drop for Owned {
    fn drop(&mut self) {
        unsafe { _ = CloseHandle(self.0) };
    }
}

// A handle of a kernel object can be used from any thread.
unsafe impl Send for Owned {}
unsafe impl Sync for Owned {}

/// One that runs. It ends when this is dropped.
pub struct Child {
    job: Owned,
    process: Owned,
}

/// What's written to it and read from it.
// Handles of a process can be used from any thread.
unsafe impl Send for Child {}

pub struct Pipes {
    pub to: File,
    pub from: File,
}

impl Child {
    pub fn kill(&self) {
        unsafe { _ = TerminateJobObject(self.job.0, 1) };
    }

    /// How it ended, if it has.
    pub fn ended(&self) -> Option<u32> {
        unsafe {
            if WaitForSingleObject(self.process.0, 0) != WAIT_OBJECT_0 {
                return None;
            }
            let mut code = 0;
            GetExitCodeProcess(self.process.0, &mut code).ok()?;
            Some(code)
        }
    }

    pub fn id(&self) -> u32 {
        unsafe { GetProcessId(self.process.0) }
    }
}

impl Drop for Child {
    fn drop(&mut self) {
        self.kill();
    }
}

fn pipe() -> Result<(Owned, Owned)> {
    let (mut read, mut write) = (HANDLE::default(), HANDLE::default());
    unsafe { CreatePipe(&mut read, &mut write, None, 1 << 16)? };
    Ok((Owned(read), Owned(write)))
}

fn inherit(handle: &Owned) -> Result<()> {
    unsafe { SetHandleInformation(handle.0, HANDLE_FLAG_INHERIT.0, HANDLE_FLAG_INHERIT) }
}

fn file(handle: Owned) -> File {
    let raw = handle.0.0;
    std::mem::forget(handle);
    unsafe { File::from_raw_handle(raw) }
}

/// Every variable it gets and no other, as the user's own can hold secrets. Windows wants `LOCALAPPDATA` there for an
/// AppContainer, and puts the folder of that in its place.
fn environment(variables: &[(OsString, OsString)]) -> Vec<u16> {
    let needed = ["LOCALAPPDATA", "SystemDrive", "SystemRoot"];
    let needed = needed
        .into_iter()
        .filter_map(|name| Some((name.into(), std::env::var_os(name)?)));
    let mut variables: Vec<(OsString, OsString)> =
        needed.chain(variables.iter().cloned()).collect();
    variables.sort();
    let mut all = Vec::new();
    for (name, value) in &variables {
        all.extend(name.encode_wide());
        all.push(u16::from(b'='));
        all.extend(value.encode_wide());
        all.push(0);
    }
    all.push(0);
    all
}

fn job(ui: bool) -> Result<Owned> {
    unsafe {
        let job = Owned(CreateJobObjectW(None, PCWSTR::null())?);
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
            | JOB_OBJECT_LIMIT_ACTIVE_PROCESS
            | JOB_OBJECT_LIMIT_PROCESS_MEMORY
            | JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION;
        limits.BasicLimitInformation.ActiveProcessLimit = 1;
        limits.ProcessMemoryLimit = MEMORY;
        SetInformationJobObject(
            job.0,
            JobObjectExtendedLimitInformation,
            (&raw const limits).cast(),
            size_of_val(&limits) as u32,
        )?;
        let mut rate = JOBOBJECT_CPU_RATE_CONTROL_INFORMATION {
            ControlFlags: JOB_OBJECT_CPU_RATE_CONTROL_ENABLE | JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP,
            ..Default::default()
        };
        rate.Anonymous.CpuRate = PROCESSOR;
        // Windows refuses this where the job would be inside one that has it already.
        _ = SetInformationJobObject(
            job.0,
            JobObjectCpuRateControlInformation,
            (&raw const rate).cast(),
            size_of_val(&rate) as u32,
        );
        if ui {
            let ui = JOBOBJECT_BASIC_UI_RESTRICTIONS {
                UIRestrictionsClass: JOB_OBJECT_UILIMIT_DESKTOP
                    | JOB_OBJECT_UILIMIT_DISPLAYSETTINGS
                    | JOB_OBJECT_UILIMIT_EXITWINDOWS
                    | JOB_OBJECT_UILIMIT_GLOBALATOMS
                    | JOB_OBJECT_UILIMIT_HANDLES
                    | JOB_OBJECT_UILIMIT_READCLIPBOARD
                    | JOB_OBJECT_UILIMIT_SYSTEMPARAMETERS
                    | JOB_OBJECT_UILIMIT_WRITECLIPBOARD,
            };
            SetInformationJobObject(
                job.0,
                JobObjectBasicUIRestrictions,
                (&raw const ui).cast(),
                size_of_val(&ui) as u32,
            )?;
        }
        Ok(job)
    }
}

/// Starts `exe` with one argument, under a name of its own: two of different names can't open each other.
pub fn spawn(
    exe: &Path,
    argument: &str,
    name: &str,
    variables: &[(OsString, OsString)],
) -> Result<(Child, Pipes)> {
    let (their_in, our_out) = pipe()?;
    let (our_in, their_out) = pipe()?;
    inherit(&their_in)?;
    inherit(&their_out)?;
    unsafe {
        // Windows only starts a process of a name it knows. Known once, it stays known.
        let known = HSTRING::from(name);
        let container =
            match CreateAppContainerProfile(&known, &known, w!("A widget of Quartz's"), None) {
                Ok(container) => container,
                Err(error) if error.code() == ERROR_ALREADY_EXISTS.to_hresult() => {
                    DeriveAppContainerSidFromAppContainerName(&known)?
                }
                Err(error) => return Err(error),
            };
        let security = SECURITY_CAPABILITIES {
            AppContainerSid: container,
            ..Default::default()
        };
        let handles = [their_in.0, their_out.0];
        let mitigation = NO_WIN32K;
        let children = CHILD_RESTRICTED;
        let mut size = 0;
        _ = InitializeProcThreadAttributeList(None, 4, None, &mut size);
        let mut space = vec![0u64; size.div_ceil(8)];
        let list = LPPROC_THREAD_ATTRIBUTE_LIST(space.as_mut_ptr().cast());
        InitializeProcThreadAttributeList(Some(list), 4, None, &mut size)?;
        let set = |attribute: u32, value: *const std::ffi::c_void, size: usize| {
            UpdateProcThreadAttribute(list, 0, attribute as usize, Some(value), size, None, None)
        };
        let started = (|| {
            set(
                PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES,
                (&raw const security).cast(),
                size_of_val(&security),
            )?;
            set(
                PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
                handles.as_ptr().cast(),
                size_of_val(&handles),
            )?;
            set(
                PROC_THREAD_ATTRIBUTE_MITIGATION_POLICY,
                (&raw const mitigation).cast(),
                size_of_val(&mitigation),
            )?;
            set(
                PROC_THREAD_ATTRIBUTE_CHILD_PROCESS_POLICY,
                (&raw const children).cast(),
                size_of_val(&children),
            )?;
            let mut startup = STARTUPINFOEXW::default();
            startup.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
            startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES | STARTF_FORCEOFFFEEDBACK;
            startup.StartupInfo.hStdInput = their_in.0;
            startup.StartupInfo.hStdOutput = their_out.0;
            startup.lpAttributeList = list;
            let mut line: Vec<u16> = format!("\"{}\" {argument}", exe.display())
                .encode_utf16()
                .chain([0])
                .collect();
            let environment = environment(variables);
            let mut started = PROCESS_INFORMATION::default();
            CreateProcessW(
                &HSTRING::from(exe.as_os_str()),
                Some(PWSTR(line.as_mut_ptr())),
                None,
                None,
                true,
                EXTENDED_STARTUPINFO_PRESENT
                    | CREATE_UNICODE_ENVIRONMENT
                    | CREATE_SUSPENDED
                    | DETACHED_PROCESS,
                Some(environment.as_ptr().cast()),
                // Somewhere it can stand, as it can't in ours.
                w!("C:\\Windows\\System32"),
                (&raw const startup).cast(),
                &mut started,
            )?;
            Ok::<_, Error>(started)
        })();
        DeleteProcThreadAttributeList(list);
        FreeSid(container);
        let started = started?;
        let (process, thread) = (Owned(started.hProcess), Owned(started.hThread));
        // The one with limits on windows too, unless we're in a job that already stands in the way of those.
        let put = |ui| -> Result<Owned> {
            let job = job(ui)?;
            AssignProcessToJobObject(job.0, process.0)?;
            Ok(job)
        };
        let job = match put(true).or_else(|_| put(false)) {
            Ok(job) => job,
            Err(error) => {
                _ = TerminateProcess(process.0, 1);
                return Err(error);
            }
        };
        if ResumeThread(thread.0) == u32::MAX {
            _ = TerminateProcess(process.0, 1);
            return Err(Error::from_thread());
        }
        let pipes = Pipes {
            to: file(our_out),
            from: file(our_in),
        };
        Ok((Child { job, process }, pipes))
    }
}

/// Lets what runs in an AppContainer read a file of ours, which in a folder of the user's it couldn't. Only reading and
/// running: this is for Quartz's own program and for widgets the owner has allowed, none of which are secrets.
pub fn allow_read(path: &Path) -> Result<()> {
    let name = HSTRING::from(path.as_os_str());
    unsafe {
        let mut all_packages = PSID::default();
        ConvertStringSidToSidW(w!("S-1-15-2-1"), &mut all_packages)?;
        let free = |memory: *mut std::ffi::c_void| _ = LocalFree(Some(HLOCAL(memory)));
        let (mut before, mut descriptor) =
            (std::ptr::null_mut::<ACL>(), PSECURITY_DESCRIPTOR::default());
        let read = GetNamedSecurityInfoW(
            &name,
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            None,
            None,
            Some(&mut before),
            None,
            &mut descriptor,
        )
        .ok();
        let added = read.and_then(|()| {
            let entry = EXPLICIT_ACCESS_W {
                grfAccessPermissions: (FILE_GENERIC_READ | FILE_GENERIC_EXECUTE).0,
                grfAccessMode: GRANT_ACCESS,
                grfInheritance: NO_INHERITANCE,
                Trustee: TRUSTEE_W {
                    TrusteeForm: TRUSTEE_IS_SID,
                    TrusteeType: TRUSTEE_IS_WELL_KNOWN_GROUP,
                    ptstrName: PWSTR(all_packages.0.cast()),
                    ..Default::default()
                },
            };
            let mut after = std::ptr::null_mut::<ACL>();
            SetEntriesInAclW(Some(&[entry]), Some(before), &mut after).ok()?;
            let set = SetNamedSecurityInfoW(
                &name,
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION,
                None,
                None,
                Some(after),
                None,
            )
            .ok();
            free(after.cast());
            set
        });
        free(descriptor.0);
        free(all_packages.0);
        added.map_err(|error| Error::new(HRESULT(error.code().0), error.message()))
    }
}
