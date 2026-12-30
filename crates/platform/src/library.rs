//! A widget's DLL: reading what it says of itself without running any of it, and, in the sandbox, loading it.

use std::{ffi::c_void, path::Path};
use windows::Win32::{Foundation::*, System::LibraryLoader::*};
use windows_core::{Error, HSTRING, PCSTR, Result, w};

/// The `widget.json` inside it, a resource of its own. It's loaded as data only, so none of its code runs.
pub fn manifest(path: &Path) -> Result<String> {
    unsafe {
        let module = LoadLibraryExW(
            &HSTRING::from(path.as_os_str()),
            None,
            LOAD_LIBRARY_AS_DATAFILE_EXCLUSIVE | LOAD_LIBRARY_AS_IMAGE_RESOURCE,
        )?;
        let text = (|| {
            // 10 is the kind for any bytes.
            let resource = FindResourceW(
                Some(module),
                w!("QUARTZ_WIDGET"),
                windows_core::PCWSTR(10 as _),
            );
            if resource.is_invalid() {
                return Err(Error::from_thread());
            }
            let size = SizeofResource(Some(module), resource) as usize;
            let loaded = LoadResource(Some(module), resource)?;
            let start = LockResource(loaded).cast::<u8>();
            if start.is_null() || size > 64 * 1024 {
                return Err(Error::from_hresult(E_FAIL));
            }
            let bytes = std::slice::from_raw_parts(start, size);
            Ok(String::from_utf8_lossy(bytes)
                .trim_start_matches('\u{feff}')
                .to_owned())
        })();
        _ = FreeLibrary(module);
        text
    }
}

/// One whose code is loaded. It stays for as long as the process does.
#[derive(Clone, Copy)]
pub struct Library(HMODULE);

impl Library {
    /// What it needs besides is only looked for among Windows' own.
    pub fn load(path: &Path) -> Result<Self> {
        let module = unsafe {
            LoadLibraryExW(
                &HSTRING::from(path.as_os_str()),
                None,
                LOAD_LIBRARY_SEARCH_SYSTEM32,
            )?
        };
        Ok(Self(module))
    }

    /// The address of a function of its, by a name ending in a zero.
    pub fn function(self, name: &str) -> Option<*const c_void> {
        let address = unsafe { GetProcAddress(self.0, PCSTR(name.as_ptr())) }?;
        Some(address as *const c_void)
    }

    /// Where it's loaded, to tell whose code an address is in.
    pub fn base(self) -> usize {
        self.0.0 as usize
    }
}

/// In the sandboxed host: hands over the two pipes it talks through, and leaves nothing for anything it loads to write
/// to by chance.
pub fn take_pipes() -> Option<(std::fs::File, std::fs::File)> {
    use std::os::windows::io::FromRawHandle;
    use windows::Win32::System::Console::*;
    unsafe {
        let from = GetStdHandle(STD_INPUT_HANDLE).ok()?;
        let to = GetStdHandle(STD_OUTPUT_HANDLE).ok()?;
        for which in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
            SetStdHandle(which, HANDLE::default()).ok()?;
        }
        Some((
            std::fs::File::from_raw_handle(from.0),
            std::fs::File::from_raw_handle(to.0),
        ))
    }
}

/// Calls `tell` with the start of the DLL a fault was in, before the process ends for it.
pub fn on_fault(tell: fn(usize)) {
    use std::sync::OnceLock;
    use windows::Win32::System::Diagnostics::Debug::*;
    static TELL: OnceLock<fn(usize)> = OnceLock::new();
    unsafe extern "system" fn filter(info: *const EXCEPTION_POINTERS) -> i32 {
        unsafe {
            let at = (*(*info).ExceptionRecord).ExceptionAddress;
            let mut module = HMODULE::default();
            let flags = GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS
                | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
            if GetModuleHandleExW(flags, windows_core::PCWSTR(at.cast()), &mut module).is_ok()
                && let Some(tell) = TELL.get()
            {
                tell(module.0 as usize);
            }
        }
        // On to whatever would have happened.
        0
    }
    if TELL.set(tell).is_ok() {
        unsafe { SetUnhandledExceptionFilter(Some(filter)) };
    }
}
