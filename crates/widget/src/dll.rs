//! A widget as a DLL of its own: four functions, and one of Quartz's to send with. All bytes are JSON, as `net` has it.
//!
//! `qw_abi()`, `qw_new(host, load)`, `qw_event(it, message)` and `qw_drop(it)`. All are called from one thread, but for
//! `qw_event` with a `reply`, which can come on another at any time. `host.send` can be called from any thread. Each
//! `event` with a number is answered with `done` and that number, or Quartz takes it that the widget hangs.

use crate::net::{Datagram, Down, Event, Net, Op, Reply, Request, Response, Socket, State, Up};
use crate::{Done, Host, Input, Item, News, Outside, Widget};
use std::{
    collections::HashMap,
    ffi::c_void,
    sync::{
        Arc, Mutex, OnceLock, PoisonError,
        atomic::{AtomicU32, Ordering},
        mpsc,
    },
    time::Duration,
};

pub use quartz_core::widget::ABI;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct QwHost {
    pub context: *mut c_void,
    pub send: unsafe extern "C" fn(context: *mut c_void, bytes: *const u8, length: usize),
}

// The host promises that it can be sent with from any thread.
unsafe impl Send for QwHost {}
unsafe impl Sync for QwHost {}

fn lock<T>(of: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The widget's end of the line, which its threads share.
struct Line {
    host: QwHost,
    news: Mutex<Vec<News>>,
    calls: Mutex<HashMap<u32, mpsc::Sender<Result<Reply, String>>>>,
    next: AtomicU32,
    kept: Mutex<Option<String>>,
}

impl Line {
    fn send(&self, message: &Up) {
        let Ok(bytes) = serde_json::to_vec(message) else {
            return;
        };
        unsafe { (self.host.send)(self.host.context, bytes.as_ptr(), bytes.len()) };
    }

    /// Asks Quartz to do something, and waits for it.
    fn call(&self, op: Op, patience: Duration) -> Result<Reply, String> {
        let call = self.next.fetch_add(1, Ordering::Relaxed);
        let (answer, answered) = mpsc::channel();
        lock(&self.calls).insert(call, answer);
        self.send(&Up::Call { call, op });
        let reply = answered.recv_timeout(patience + Duration::from_secs(30));
        lock(&self.calls).remove(&call);
        reply.map_err(|_| "Quartz didn't answer".to_owned())?
    }
}

struct Away(Arc<Line>);

impl Outside for Away {
    fn post(&self, news: News) {
        lock(&self.0.news).push(news);
        self.0.send(&Up::Wake);
    }

    fn log(&self, text: &str) {
        self.0.send(&Up::Log(text.to_owned()));
    }

    fn kept(&self) -> Option<String> {
        lock(&self.0.kept).clone()
    }

    fn keep(&self, text: Option<&str>) -> Result<(), String> {
        *lock(&self.0.kept) = text.map(str::to_owned);
        self.0.send(&Up::Keep(text.map(str::to_owned)));
        Ok(())
    }

    fn net(&self) -> Arc<dyn Net> {
        Arc::new(Away(self.0.clone()))
    }
}

/// One that Quartz holds open for us.
struct Open {
    line: Arc<Line>,
    handle: u32,
}

const SOON: Duration = Duration::from_secs(10);

impl Open {
    fn receive(
        &self,
        into: &mut [u8],
        patience: Duration,
    ) -> Result<Option<(usize, Option<String>)>, String> {
        let ms = patience.as_millis() as u64;
        match self.line.call(
            Op::Recv {
                handle: self.handle,
                ms,
            },
            patience,
        )? {
            Reply::Data { data, from } => {
                let length = data.len().min(into.len());
                into[..length].copy_from_slice(&data[..length]);
                Ok(Some((length, from)))
            }
            Reply::Done => Ok(None),
            _ => Err("not an answer to that".into()),
        }
    }

    fn deliver(&self, data: &[u8], to: Option<&str>) -> Result<(), String> {
        let op = Op::Send {
            handle: self.handle,
            data: data.to_vec(),
            to: to.map(str::to_owned),
        };
        self.line.call(op, SOON).map(drop)
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        // Nobody waits for that.
        let call = self.line.next.fetch_add(1, Ordering::Relaxed);
        self.line.send(&Up::Call {
            call,
            op: Op::Close(self.handle),
        });
    }
}

impl Socket for Open {
    fn send(&self, data: &[u8]) -> Result<(), String> {
        self.deliver(data, None)
    }

    fn recv(&self, into: &mut [u8], patience: Duration) -> Result<usize, String> {
        let got = self.receive(into, patience)?;
        got.map(|one| one.0)
            .ok_or_else(|| "nothing came in time".into())
    }
}

impl Datagram for Open {
    fn send_to(&self, data: &[u8], to: &str) -> Result<(), String> {
        self.deliver(data, Some(to))
    }

    fn recv_from(
        &self,
        into: &mut [u8],
        patience: Duration,
    ) -> Result<Option<(usize, String)>, String> {
        let got = self.receive(into, patience)?;
        Ok(got.map(|(length, from)| (length, from.unwrap_or_default())))
    }
}

impl Away {
    fn open_with(&self, op: Op, patience: Duration) -> Result<(u32, Open), String> {
        match self.0.call(op, patience)? {
            Reply::Opened(handle, status) => Ok((
                status,
                Open {
                    line: self.0.clone(),
                    handle,
                },
            )),
            _ => Err("not an answer to that".into()),
        }
    }
}

impl Net for Away {
    fn http(&self, request: &Request) -> Result<Response, String> {
        match self.0.call(Op::Http(request.clone()), SOON)? {
            Reply::Http(response) => Ok(response),
            _ => Err("not an answer to that".into()),
        }
    }

    fn open(
        &self,
        request: &Request,
        patience: Duration,
    ) -> Result<(u32, Box<dyn Socket>), String> {
        let op = Op::Open(request.clone(), patience.as_millis() as u64);
        let (status, open) = self.open_with(op, SOON)?;
        Ok((status, Box::new(open)))
    }

    fn websocket(&self, request: &Request, patience: Duration) -> Result<Box<dyn Socket>, String> {
        let op = Op::WebSocket(request.clone(), patience.as_millis() as u64);
        Ok(Box::new(self.open_with(op, SOON)?.1))
    }

    fn tcp(&self, host: &str, port: u16) -> Result<Box<dyn Socket>, String> {
        Ok(Box::new(
            self.open_with(Op::Tcp(host.into(), port), SOON)?.1,
        ))
    }

    fn udp(&self) -> Result<Box<dyn Datagram>, String> {
        Ok(Box::new(self.open_with(Op::Udp, SOON)?.1))
    }

    fn mdns(&self, service: &str, patience: Duration) -> Result<Vec<String>, String> {
        let op = Op::Mdns(service.into(), patience.as_millis() as u64);
        match self.0.call(op, patience)? {
            Reply::Found(all) => Ok(all),
            _ => Err("not an answer to that".into()),
        }
    }
}

struct Shown {
    widget: Box<dyn Widget>,
    on_bar: bool,
    open: bool,
    rem: f32,
    buttons: Vec<String>,
    last: State,
}

impl Shown {
    /// All that Quartz shows of it, if that's not what it was told last.
    fn changes(&mut self) -> Option<Box<State>> {
        let widget = &self.widget;
        let state = State {
            face: widget.face(),
            idle: widget.idle().into(),
            ready: widget.ready(),
            // Made before the flyout opens, so that it opens with its rows.
            sheet: (self.on_bar || self.open).then(|| widget.sheet(self.rem)),
            notes: widget
                .notes()
                .into_iter()
                .map(|(key, said, wrong)| (key.into(), said, wrong))
                .collect(),
            buttons: self
                .buttons
                .iter()
                .filter_map(|id| Some((id.clone(), widget.button(id)?.to_owned())))
                .collect(),
            status: widget.status(),
        };
        (state != self.last).then(|| {
            self.last = state.clone();
            Box::new(state)
        })
    }

    /// Hands it an event, and then says again whether it's wanted, as Quartz does with a built-in one after each.
    fn take(&mut self, event: Event, news: &Mutex<Vec<News>>) -> Done {
        let done = self.hand(event, news);
        self.widget.wanted(self.on_bar, self.open);
        done
    }

    fn hand(&mut self, event: Event, news: &Mutex<Vec<News>>) -> Done {
        let widget = &mut self.widget;
        match event {
            Event::Options(options) => widget.options(&options),
            Event::Wanted { on_bar, open, rem } => {
                (self.on_bar, self.open, self.rem) = (on_bar, open, rem)
            }
            Event::Middle => return widget.input(Input::Middle),
            Event::Wheel(steps) => return widget.input(Input::Wheel(steps)),
            Event::Control(which) => return widget.input(Input::Control(which)),
            Event::Tab(key) => return widget.input(Input::Tab(&key)),
            Event::Key(does) => return widget.input(Input::Key(&does)),
            Event::Act { does, middle } => {
                return widget.input(Input::Act {
                    does: &does,
                    middle,
                });
            }
            Event::Slide { does, value, done } => {
                return widget.input(Input::Slide {
                    does: &does,
                    value,
                    done,
                });
            }
            Event::Point { does, x, y, done } => {
                return widget.input(Input::Point {
                    does: &does,
                    x,
                    y,
                    done,
                });
            }
            Event::Button(id) => return widget.input(Input::Button(&id)),
            Event::Woke => return widget.input(Input::Woke),
            Event::TimeChanged => return widget.input(Input::TimeChanged),
            Event::Settings => return widget.input(Input::Settings),
            Event::Wake => {
                let all = std::mem::take(&mut *lock(news));
                all.into_iter().for_each(|news| widget.told(news));
            }
        }
        Done::Nothing
    }
}

/// A widget that's loaded. Replies go past the widget, which may be waiting for one.
struct Loaded {
    line: Arc<Line>,
    shown: Mutex<Shown>,
}

fn down(bytes: *const u8, length: usize) -> Option<Down> {
    let bytes = unsafe { std::slice::from_raw_parts(bytes, length) };
    serde_json::from_slice(bytes).ok()
}

/// What `export!` calls for `qw_new`.
///
/// # Safety
/// `host` and `bytes` have to be what Quartz's host passes.
pub unsafe fn new<W: Widget + 'static>(
    host: *const QwHost,
    bytes: *const u8,
    length: usize,
    buttons: &[&str],
    make: fn(Host) -> W,
) -> *mut c_void {
    let Some(Down::Load {
        name, real, kept, ..
    }) = down(bytes, length)
    else {
        return std::ptr::null_mut();
    };
    let line = Arc::new(Line {
        host: unsafe { *host },
        news: Mutex::default(),
        calls: Mutex::default(),
        next: AtomicU32::new(1),
        kept: Mutex::new(kept),
    });
    // A panic on any of its threads is a crash, and said.
    static SAYS: OnceLock<Arc<Line>> = OnceLock::new();
    if SAYS.set(line.clone()).is_ok() {
        std::panic::set_hook(Box::new(|info| {
            if let Some(line) = SAYS.get() {
                line.send(&Up::Crash(info.to_string()));
            }
        }));
    }
    let item = Item::remembered(&name).unwrap_or_default();
    let outside = Arc::new(Away(line.clone()));
    let made = std::panic::catch_unwind(move || make(Host::new(item, real, outside)));
    let Ok(widget) = made else {
        return std::ptr::null_mut();
    };
    let shown = Shown {
        widget: Box::new(widget),
        on_bar: false,
        open: false,
        rem: 14.0,
        buttons: buttons.iter().map(|id| (*id).to_owned()).collect(),
        last: State::default(),
    };
    Box::into_raw(Box::new(Loaded {
        line,
        shown: Mutex::new(shown),
    }))
    .cast()
}

/// What `export!` calls for `qw_event`.
///
/// # Safety
/// `it` has to be from `new` and not dropped.
pub unsafe fn event(it: *mut c_void, bytes: *const u8, length: usize) {
    let loaded = unsafe { &*it.cast::<Loaded>() };
    match down(bytes, length) {
        Some(Down::Reply { call, result, .. }) => {
            if let Some(waits) = lock(&loaded.line.calls).remove(&call) {
                _ = waits.send(result);
            }
        }
        Some(Down::Event { n, event, .. }) => {
            let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let mut shown = lock(&loaded.shown);
                let done = shown.take(event, &loaded.line.news);
                (done, shown.changes())
            }));
            // The hook has said what went wrong.
            let Ok((done, state)) = done else {
                return;
            };
            let to_top = done == Done::ToTop;
            let (set, trouble) = match done {
                Done::Set(key, value) => (Some((key, value)), None),
                Done::Trouble(why) => (None, Some(why)),
                _ => (None, None),
            };
            match state {
                state if n != 0 => loaded.line.send(&Up::Done {
                    n,
                    state,
                    to_top,
                    set,
                    trouble,
                }),
                Some(state) => loaded.line.send(&Up::State(state)),
                None => {}
            }
        }
        _ => {}
    }
}

/// What `export!` calls for `qw_drop`.
///
/// # Safety
/// `it` has to be from `new`, and isn't used after this.
pub unsafe fn drop_it(it: *mut c_void) {
    drop(unsafe { Box::from_raw(it.cast::<Loaded>()) });
}

/// Makes a crate of type `cdylib` a widget: `export!(make)` with `fn make(host: Host) -> impl Widget`, and after it the
/// ids of the buttons in its `widget.json`, if it has any.
#[macro_export]
macro_rules! export {
    ($make:path $(, $button:literal)*) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn qw_abi() -> u32 {
            $crate::dll::ABI
        }

        /// # Safety
        /// Only for Quartz's host.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn qw_new(
            host: *const $crate::dll::QwHost,
            bytes: *const u8,
            length: usize,
        ) -> *mut core::ffi::c_void {
            unsafe { $crate::dll::new(host, bytes, length, &[$($button),*], $make) }
        }

        /// # Safety
        /// Only for Quartz's host.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn qw_event(it: *mut core::ffi::c_void, bytes: *const u8, length: usize) {
            unsafe { $crate::dll::event(it, bytes, length) }
        }

        /// # Safety
        /// Only for Quartz's host.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn qw_drop(it: *mut core::ffi::c_void) {
            unsafe { $crate::dll::drop_it(it) }
        }
    };
}
