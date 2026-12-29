//! With classes of its own, a tray and a program that are made here, and nothing of Windows' or anybody else's.

use super::*;
use std::sync::{
    Mutex,
    atomic::{AtomicIsize, AtomicU32, Ordering},
};

/// What the tray that's stood in for has got, and the messages the program has.
#[derive(Default)]
struct Got {
    icons: Vec<Said>,
    others: Vec<(u32, usize)>,
    clicks: Vec<(usize, isize)>,
}

static GOT: Mutex<Vec<(isize, Got)>> = Mutex::new(Vec::new());

fn got<T>(window: HWND, act: impl FnOnce(&mut Got) -> T) -> T {
    let mut all = GOT.lock().unwrap();
    let key = window.0 as isize;
    if all.iter().all(|(other, _)| *other != key) {
        all.push((key, Got::default()));
    }
    act(&mut all.iter_mut().find(|(other, _)| *other == key).unwrap().1)
}

const CALLBACK: u32 = WM_APP + 9;

/// A tray that behaves as Explorer's does, as far as programs see.
unsafe extern "system" fn tray(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        WM_COPYDATA => {
            let copy = unsafe { *(l.0 as *const COPYDATASTRUCT) };
            let bytes = unsafe {
                std::slice::from_raw_parts(copy.lpData.cast::<u8>(), copy.cbData as usize)
            };
            if copy.dwData == wire::APP_BAR {
                let shared = usize::from_le_bytes(bytes[0x30..0x38].try_into().unwrap());
                let pid = u32::from_le_bytes(bytes[0x38..0x3c].try_into().unwrap());
                unsafe {
                    let data = SHLockShared(HANDLE(shared as *mut c_void), pid).cast::<u8>();
                    let before = *data.add(0x10);
                    *data.add(0x10) = before + 1;
                    _ = SHUnlockShared(data.cast_const().cast());
                }
                return LRESULT(77);
            }
            let Some(said) = Said::read(bytes) else {
                return LRESULT(5);
            };
            got(window, |got| {
                let at = got
                    .icons
                    .iter()
                    .position(|icon| icon.owner() == said.owner());
                let is_fine = match (said.does, at) {
                    (Does::Add, None) => {
                        got.icons.push(said);
                        true
                    }
                    (Does::Remove, Some(at)) => {
                        got.icons.remove(at);
                        true
                    }
                    (does, there) => there.is_some() && does != Does::Add,
                };
                LRESULT(is_fine.into())
            })
        }
        WM_USER.. => {
            got(window, |got| got.others.push((message, w.0)));
            LRESULT(42)
        }
        _ => unsafe { DefWindowProcW(window, message, w, l) },
    }
}

unsafe extern "system" fn app(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if message == CALLBACK {
        got(window, |got| got.clicks.push((w.0, l.0)));
    }
    unsafe { DefWindowProcW(window, message, w, l) }
}

/// A hidden window on a thread of its own, until `quit`.
fn window(class: &str, procedure: WNDPROC) -> HWND {
    let class = HSTRING::from(class);
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || unsafe {
        // Of another module than the one that stands in, for a class of the same name.
        let module = GetModuleHandleW(w!("kernel32.dll")).unwrap().into();
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: procedure,
            hInstance: module,
            lpszClassName: PCWSTR(class.as_ptr()),
            ..Default::default()
        });
        let none = PCWSTR::null();
        let window = CreateWindowExW(
            // From the start, as the taskbar is. Windows doesn't get before others with the call that makes them so.
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
            &class,
            none,
            WS_POPUP,
            10,
            20,
            300,
            40,
            None,
            None,
            Some(module),
            None,
        );
        _ = tx.send(window.unwrap().0 as isize);
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            DispatchMessageW(&message);
        }
    });
    handle(rx.recv().unwrap())
}

fn raise(window: HWND) {
    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
    unsafe { SetWindowPos(window, Some(HWND_TOPMOST), 0, 0, 0, 0, flags).unwrap() };
}

fn close(window: HWND) {
    unsafe { _ = PostMessageW(Some(window), WM_QUIT, WPARAM(0), LPARAM(0)) };
}

struct Stage {
    class: String,
    real: HWND,
    stand: Option<Stand>,
    told: Receiver<Told>,
    nudges: Receiver<()>,
    other: Arc<AtomicIsize>,
}

impl Stage {
    fn new(before: impl FnOnce(&Stage)) -> Self {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let count = COUNT.fetch_add(1, Ordering::Relaxed);
        let class = format!("QuartzTestTray{}-{count}", std::process::id());
        let real = window(&class, Some(tray));
        let other = Arc::new(AtomicIsize::new(0));
        let (send, told) = mpsc::channel();
        let (nudge, nudges) = mpsc::channel();
        let mut stage = Self {
            class: class.clone(),
            real,
            stand: None,
            told,
            nudges,
            other: other.clone(),
        };
        before(&stage);
        let there = real.0 as isize;
        let scene = move || Scene {
            class: HSTRING::from(class),
            find: Box::new(move || Ok(handle(there))),
            is_other: Box::new(move |window| window.0 as isize == other.load(Ordering::Relaxed)),
            created: WM_APP + 77,
            nudge: Box::new(move |_| _ = nudge.send(())),
        };
        stage.stand = Some(Stand::with(scene, move |told| _ = send.send(told)));
        stage
    }

    fn ours(&self) -> HWND {
        unsafe { FindWindowW(&HSTRING::from(&self.class), PCWSTR::null()) }.unwrap_or_default()
    }

    /// The last thing that's told, once it's like this.
    fn until(&self, is: impl Fn(&Told) -> bool) -> Told {
        let end = Instant::now() + Duration::from_secs(4);
        loop {
            let left = end.saturating_duration_since(Instant::now());
            let told = self.told.recv_timeout(left).expect("it's told in time");
            if is(&told) {
                return told;
            }
        }
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        self.stand = None;
        close(self.real);
    }
}

/// As `Shell_NotifyIconW` does it.
fn send(to: HWND, what: usize, bytes: &[u8]) -> isize {
    let copy = COPYDATASTRUCT {
        dwData: what,
        cbData: bytes.len() as u32,
        lpData: bytes.as_ptr() as *mut c_void,
    };
    let from = Some(WPARAM(0));
    unsafe {
        SendMessageW(
            to,
            WM_COPYDATA,
            from,
            Some(LPARAM(&raw const copy as isize)),
        )
        .0
    }
}

fn said(does: Does, window: HWND, tip: &str) -> Said {
    Said {
        does,
        window: window.0 as usize as u32,
        id: 7,
        named: None,
        callback: Some(CALLBACK),
        picture: None,
        tip: Some(tip.into()),
        hidden: None,
        version: 4,
    }
}

/// A square of one colour.
fn icon(size: i32) -> HICON {
    let count = (size * size) as usize;
    let mask = vec![0xff; count];
    let colours = [10, 20, 200, 255].repeat(count);
    unsafe { CreateIcon(None, size, size, 1, 32, mask.as_ptr(), colours.as_ptr()) }.unwrap()
}

#[test]
fn icons_are_read_along_and_the_real_tray_has_them_all() {
    let program = window("QuartzTestApp", Some(app));
    let old = said(Does::Add, program, "old");
    // One from before, which only the real one knows until its program says it again.
    let stage = Stage::new(|stage| {
        assert_eq!(send(stage.real, wire::ICON, &old.write()), 1);
    });
    stage.nudges.recv_timeout(Duration::from_secs(4)).unwrap();
    assert!(stage.until(|_| true).icons.is_empty());
    let ours = stage.ours();
    assert!(!ours.is_invalid() && ours != stage.real);
    assert!(!unsafe { IsWindowVisible(ours) }.as_bool());
    let place = |window| {
        let mut rect = RECT::default();
        unsafe { GetWindowRect(window, &mut rect).unwrap() };
        rect
    };
    assert_eq!(place(ours), place(stage.real));

    assert_eq!(
        send(ours, wire::ICON, &old.write()),
        1,
        "it's as if it were new"
    );
    assert_eq!(
        stage.until(|told| told.icons.len() == 1).icons[0].tip,
        "old"
    );
    assert_eq!(
        send(ours, wire::ICON, &old.write()),
        0,
        "a second time it isn't"
    );

    let picture = icon(20);
    let new = Said {
        id: 8,
        picture: Some(picture.0 as usize as u32),
        ..said(Does::Add, program, "new")
    };
    assert_eq!(send(ours, wire::ICON, &new.write()), 1);
    // Gone at once, as programs do it.
    unsafe { DestroyIcon(picture).unwrap() };
    let told = stage.until(|told| told.icons.len() == 2);
    let picture = told.icons[1].picture.as_ref().unwrap();
    assert_eq!(
        (picture.width, &picture.pixels[..4]),
        (20, &[10, 20, 200, 255][..])
    );
    assert_eq!(got(stage.real, |got| got.icons.len()), 2);

    // Clicks go to the program, and it's told where the icon is that was clicked.
    let version = Said {
        id: 8,
        ..said(Does::Version, program, "")
    };
    assert_eq!(send(ours, wire::ICON, &version.write()), 1);
    let rect = RECT {
        left: -900,
        top: 700,
        right: -880,
        bottom: 720,
    };
    let stand = stage.stand.as_ref().unwrap();
    stand.click(new.owner(), Click::Right, (-890, 710), rect);
    let end = Instant::now() + Duration::from_secs(4);
    while got(program, |got| got.clicks.len()) < 3 {
        assert!(Instant::now() < end, "the clicks don't come");
        thread::sleep(Duration::from_millis(5));
    }
    let wanted = Click::Right.posts(4, 8, (-890, 710));
    assert_eq!(got(program, |got| got.clicks.clone()), wanted);
    let mut ask = vec![0; 0x28];
    for (at, value) in [(0, 0x3475_3423), (4, 1), (0x10, new.window), (0x14, 8)] {
        ask[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
    let at = send(ours, wire::PLACE, &ask);
    assert_eq!((at as u16 as i16, (at >> 16) as i16), (-900, 700));
    ask[0x14] = 7;
    assert_eq!(
        send(ours, wire::PLACE, &ask),
        5,
        "the real one says where others are"
    );

    // When its window goes, so does the icon.
    close(program);
    let end = Instant::now() + Duration::from_secs(4);
    while unsafe { IsWindow(Some(program)) }.as_bool() {
        assert!(Instant::now() < end);
        thread::sleep(Duration::from_millis(5));
    }
    stand.look();
    assert!(stage.until(|told| told.icons.is_empty()).trouble.is_none());
}

#[test]
fn everything_else_is_passed_on_and_nothing_stays_behind() {
    let mut stage = Stage::new(|_| {});
    stage.until(|_| true);
    let ours = stage.ours();
    let sent = unsafe { SendMessageW(ours, WM_USER + 5, Some(WPARAM(9)), None) };
    assert_eq!(sent.0, 42);
    unsafe { PostMessageW(Some(ours), WM_USER + 6, WPARAM(1), LPARAM(0)).unwrap() };
    let end = Instant::now() + Duration::from_secs(4);
    while got(stage.real, |got| got.others.len()) < 2 {
        assert!(Instant::now() < end, "it isn't passed on");
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(
        got(stage.real, |got| got.others.clone()),
        [(WM_USER + 5, 9), (WM_USER + 6, 1)]
    );

    // The answer for app bars comes back in memory that was made for us.
    unsafe {
        let pid = GetCurrentProcessId();
        let data = [4u8; 0x28];
        let shared = SHAllocShared(Some(data.as_ptr().cast()), 0x28, pid);
        let mut bytes = vec![0; 0x40];
        bytes[0x30..0x38].copy_from_slice(&(shared.0 as usize).to_le_bytes());
        bytes[0x38..0x3c].copy_from_slice(&pid.to_le_bytes());
        assert_eq!(send(ours, wire::APP_BAR, &bytes), 77);
        let filled = SHLockShared(shared, pid).cast::<u8>();
        assert_eq!((*filled, *filled.add(0x10)), (4, 5));
        SHUnlockShared(filled.cast_const().cast()).unwrap();
        SHFreeShared(shared, pid).unwrap();
    }

    // The real one gets before ours, as when it's clicked, and ours comes back.
    raise(stage.real);
    assert_eq!(stage.ours(), stage.real);
    let settings = || unsafe {
        let helper = handle(stage.stand.as_ref().unwrap().helper);
        SendMessageW(helper, WM_SETTINGCHANGE, None, None)
    };
    settings();
    let end = Instant::now() + Duration::from_secs(4);
    while stage.ours() != ours {
        assert!(Instant::now() < end, "it stays behind");
        thread::sleep(Duration::from_millis(5));
    }
    // Another that stands in may stay first, and ours goes.
    let other = window(&stage.class, Some(app));
    stage.other.store(other.0 as isize, Ordering::Relaxed);
    raise(other);
    settings();
    let told = stage.until(|told| told.trouble.is_some());
    assert_eq!(told.trouble, Some(Trouble::Taken));
    assert!(!unsafe { IsWindow(Some(ours)) }.as_bool());
    close(other);
    stage.stand.as_ref().unwrap().look();
    stage.until(|told| told.trouble.is_none());
    let ours = stage.ours();
    assert_ne!(ours, stage.real);

    stage.stand = None;
    let end = Instant::now() + Duration::from_secs(4);
    while unsafe { IsWindow(Some(ours)) }.as_bool() {
        assert!(Instant::now() < end, "it stays");
        thread::sleep(Duration::from_millis(5));
    }
    assert!(unsafe { IsWindow(Some(stage.real)) }.as_bool());
}

#[test]
fn it_says_why_it_cannot_and_tries_again() {
    let real = window("QuartzTestLate", Some(tray));
    let there = real.0 as isize;
    let (send, told) = mpsc::channel();
    let tries = Arc::new(AtomicU32::new(0));
    let count = tries.clone();
    let class = format!("QuartzTestNone{}", std::process::id());
    let name = class.clone();
    let scene = move || Scene {
        class: HSTRING::from(name),
        find: Box::new(move || match count.fetch_add(1, Ordering::Relaxed) {
            0 => Err(Trouble::Taken),
            _ => Ok(handle(there)),
        }),
        is_other: Box::new(|_| false),
        created: WM_APP + 77,
        nudge: Box::new(|_| {}),
    };
    let stand = Stand::with(scene, move |one: Told| _ = send.send(one));
    let next = || told.recv_timeout(Duration::from_secs(4)).unwrap();
    assert_eq!(next().trouble, Some(Trouble::Taken));
    let find = || unsafe { FindWindowW(&HSTRING::from(&class), PCWSTR::null()) };
    assert!(find().is_err());
    stand.look();
    assert_eq!(next().trouble, None);
    assert!(find().is_ok());
    drop(stand);
    close(real);
}

#[test]
fn an_inverted_picture_stays_as_clear() {
    unsafe { _ = CoInitializeEx(None, COINIT_MULTITHREADED) };
    let picture = Picture {
        width: 2,
        height: 1,
        pixels: vec![0, 0, 0, 255, 100, 50, 0, 100],
        original: (2, 1),
    };
    assert_eq!(
        picture.inverted().pixels,
        [255, 255, 255, 255, 0, 50, 100, 100]
    );
    let bigger = picture.sized(8).unwrap();
    assert_eq!((bigger.width, bigger.height), (8, 8));
}
