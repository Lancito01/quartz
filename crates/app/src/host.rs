//! `quartz widget-host`: the process that widgets of others run in, inside the sandbox. It loads them and passes bytes
//! between them and Quartz, and knows nothing else.

use quartz_core::{
    remote::{Down, Event, Up, read_frame, write_frame},
    widget::ABI,
};
use quartz_platform::library::{self, Library};
use quartz_widget::dll::QwHost;
use std::{
    collections::HashMap,
    ffi::c_void,
    fs::File,
    path::Path,
    sync::{Arc, Mutex, OnceLock, PoisonError, mpsc},
};

type New = unsafe extern "C" fn(*const QwHost, *const u8, usize) -> *mut c_void;
type Give = unsafe extern "C" fn(*mut c_void, *const u8, usize);
type End = unsafe extern "C" fn(*mut c_void);

#[derive(Clone, Copy)]
struct Loaded {
    it: *mut c_void,
    event: Give,
    end: End,
    base: usize,
}

// The interface says that replies can come on another thread.
unsafe impl Send for Loaded {}

impl Loaded {
    fn give(&self, bytes: &[u8]) {
        unsafe { (self.event)(self.it, bytes.as_ptr(), bytes.len()) };
    }
}

/// What a widget sends with: which one it is, and the pipe.
struct Context {
    id: u32,
    to: Arc<Mutex<File>>,
    wake: mpsc::Sender<Vec<u8>>,
}

static LOADED: OnceLock<Mutex<HashMap<u32, Loaded>>> = OnceLock::new();
static TO: OnceLock<Arc<Mutex<File>>> = OnceLock::new();

fn loaded() -> std::sync::MutexGuard<'static, HashMap<u32, Loaded>> {
    let all = LOADED.get_or_init(Mutex::default);
    all.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `message` as it is, with the number of the widget beside it.
fn tell(to: &Mutex<File>, id: u32, message: &[u8]) {
    let mut all = format!("{{\"from\":{id},\"msg\":").into_bytes();
    all.extend_from_slice(message);
    all.push(b'}');
    let mut to = to.lock().unwrap_or_else(PoisonError::into_inner);
    // With Quartz gone there's nothing left to do.
    if write_frame(&mut *to, &all).is_err() && all.len() <= quartz_core::remote::MESSAGE {
        std::process::exit(0);
    }
}

unsafe extern "C" fn send(context: *mut c_void, bytes: *const u8, length: usize) {
    let context = unsafe { &*context.cast::<Context>() };
    let message = unsafe { std::slice::from_raw_parts(bytes, length) };
    // A wake is between the widget and us.
    if message == b"\"wake\"" {
        let wake = Down::Event {
            id: context.id,
            n: 0,
            event: Event::Wake,
        };
        if let Ok(wake) = serde_json::to_vec(&wake) {
            _ = context.wake.send(wake);
        }
    } else {
        tell(&context.to, context.id, message);
    }
}

fn say(id: u32, message: &Up) {
    if let (Some(to), Ok(message)) = (TO.get(), serde_json::to_vec(message)) {
        tell(to, id, &message);
    }
}

fn load(id: u32, path: &str, bytes: &[u8], wake: &mpsc::Sender<Vec<u8>>) -> Result<Loaded, String> {
    let library = Library::load(Path::new(path))
        .map_err(|error| format!("it can't be loaded: {}", error.message()))?;
    let find = |name| {
        library
            .function(name)
            .ok_or("it isn't a widget: a function is missing")
    };
    let (abi, new, event, end) = unsafe {
        let abi: unsafe extern "C" fn() -> u32 = std::mem::transmute(find("qw_abi\0")?);
        let new: New = std::mem::transmute(find("qw_new\0")?);
        let event: Give = std::mem::transmute(find("qw_event\0")?);
        let end: End = std::mem::transmute(find("qw_drop\0")?);
        (abi(), new, event, end)
    };
    if abi != ABI {
        return Err("it isn't made for this Quartz".into());
    }
    let to = TO.get().ok_or("there's no pipe")?.clone();
    // Its threads keep it for as long as they run.
    let context = Box::leak(Box::new(Context {
        id,
        to,
        wake: wake.clone(),
    }));
    let host = Box::leak(Box::new(QwHost {
        context: std::ptr::from_mut(context).cast(),
        send,
    }));
    let it = unsafe { new(host, bytes.as_ptr(), bytes.len()) };
    if it.is_null() {
        return Err("it couldn't start".into());
    }
    Ok(Loaded {
        it,
        event,
        end,
        base: library.base(),
    })
}

/// Says whose code a fault was in.
fn faulted(base: usize) {
    // Not waited for: a fault while it's held would hang here.
    let all = LOADED.get().and_then(|all| all.try_lock().ok());
    let id = all.and_then(|all| all.iter().find(|one| one.1.base == base).map(|one| *one.0));
    if let Some(id) = id {
        say(id, &Up::Crash("a fault in its code".into()));
    }
}

pub fn run() {
    let Some((mut from, to)) = library::take_pipes() else {
        return;
    };
    _ = TO.set(Arc::new(Mutex::new(to)));
    library::on_fault(faulted);
    let (work, todo) = mpsc::channel::<Vec<u8>>();
    let wake = work.clone();
    std::thread::spawn(move || {
        while let Some(bytes) = read_frame(&mut from) {
            match serde_json::from_slice::<Down>(&bytes) {
                // Past the queue, as the widget may be waiting for it.
                Ok(Down::Reply { id, .. }) => {
                    let found = loaded().get(&id).copied();
                    if let Some(one) = found {
                        one.give(&bytes);
                    }
                }
                _ => _ = work.send(bytes),
            }
        }
        std::process::exit(0);
    });
    for bytes in todo {
        match serde_json::from_slice::<Down>(&bytes) {
            Ok(Down::Load { id, path, .. }) => match load(id, &path, &bytes, &wake) {
                Ok(one) => _ = loaded().insert(id, one),
                Err(why) => say(id, &Up::Crash(why)),
            },
            Ok(Down::Event { id, .. }) => {
                let found = loaded().get(&id).copied();
                if let Some(one) = found {
                    one.give(&bytes);
                }
            }
            Ok(Down::Drop { id }) => {
                let found = loaded().remove(&id);
                if let Some(one) = found {
                    unsafe { (one.end)(one.it) };
                }
            }
            _ => {}
        }
    }
}
