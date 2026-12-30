//! What a window tells screen readers and other programs that work it for someone, through Windows' UI Automation. A window
//! says what's on it, and hears what should be done. Nothing is loaded or made before a program asks.
//!
//! They ask from other threads, so what they see is a copy that's put here whenever something changed.

// Windows' own names, which are matched against.
#![allow(non_upper_case_globals)]

use quartz_core::flyout::{Role, Slide, Spot};
use std::{
    cell::RefCell,
    collections::HashMap,
    ffi::c_void,
    sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError},
};
use windows::Win32::{
    Foundation::{E_FAIL, E_INVALIDARG, HWND, LPARAM, LRESULT, WPARAM},
    System::{
        Com::SAFEARRAY,
        LibraryLoader::{GetProcAddress, LoadLibraryW},
        Ole::{SafeArrayCreateVector, SafeArrayPutElement},
        Variant::{VARIANT, VT_I4},
    },
    UI::{
        Accessibility::*,
        WindowsAndMessaging::{
            SPI_GETSCREENREADER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
        },
    },
};
use windows_core::{
    BOOL, BSTR, ComObject, Error, HRESULT, IUnknown, IUnknownImpl, Interface, PCWSTR, Result,
    implement, s, w,
};

/// Something on a window, with its place on the screen: left, top, width and height.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub id: String,
    pub name: String,
    pub role: Role,
    pub place: [f64; 4],
    /// It's there, but can't be used now.
    pub off: bool,
}

/// All that's on one, in the order it's read.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Page {
    pub title: String,
    pub place: [f64; 4],
    pub nodes: Vec<Node>,
    /// What the keyboard is on, while the window has it.
    pub focus: Option<String>,
}

/// What someone wants done to a part.
#[derive(Clone, Debug, PartialEq)]
pub enum Wish {
    Press,
    Set(f32),
    /// This in place of what's in a field.
    Write(String),
    Focus,
}

/// The functions this takes, from a library that's only loaded once someone asks. Linked to, it would be in every start.
struct Library {
    answer: unsafe extern "system" fn(HWND, WPARAM, LPARAM, *mut c_void) -> LRESULT,
    host: unsafe extern "system" fn(HWND, *mut *mut c_void) -> HRESULT,
    event: unsafe extern "system" fn(*mut c_void, UIA_EVENT_ID) -> HRESULT,
    changed: unsafe extern "system" fn(*mut c_void, UIA_PROPERTY_ID, VARIANT, VARIANT) -> HRESULT,
    structure:
        unsafe extern "system" fn(*mut c_void, StructureChangeType, *mut i32, i32) -> HRESULT,
    say: unsafe extern "system" fn(
        *mut c_void,
        NotificationKind,
        NotificationProcessing,
        *mut c_void,
        *mut c_void,
    ) -> HRESULT,
}

impl Library {
    fn get() -> Option<&'static Self> {
        static LOADED: OnceLock<Option<Library>> = OnceLock::new();
        let load = || unsafe {
            let library = LoadLibraryW(w!("uiautomationcore.dll")).ok()?;
            let find = |name| GetProcAddress(library, name);
            // These are the signatures Windows documents for them.
            Some(Self {
                answer: std::mem::transmute::<_, _>(find(s!("UiaReturnRawElementProvider"))?),
                host: std::mem::transmute::<_, _>(find(s!("UiaHostProviderFromHwnd"))?),
                event: std::mem::transmute::<_, _>(find(s!("UiaRaiseAutomationEvent"))?),
                changed: std::mem::transmute::<_, _>(find(s!(
                    "UiaRaiseAutomationPropertyChangedEvent"
                ))?),
                structure: std::mem::transmute::<_, _>(find(s!("UiaRaiseStructureChangedEvent"))?),
                say: std::mem::transmute::<_, _>(find(s!("UiaRaiseNotificationEvent"))?),
            })
        };
        LOADED.get_or_init(load).as_ref()
    }
}

struct Shared {
    window: isize,
    /// None once the window is gone, though programs may hold on to what was on it.
    page: Mutex<Option<Page>>,
    /// The numbers parts are known by, which stay the same.
    numbers: Mutex<HashMap<String, i32>>,
    wish: Box<dyn Fn(String, Wish) + Send + Sync>,
}

impl Shared {
    fn page(&self) -> MutexGuard<'_, Option<Page>> {
        self.page.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn read<T>(&self, get: impl FnOnce(&Page) -> Option<T>) -> Result<T> {
        let page = self.page();
        page.as_ref().and_then(get).ok_or_else(gone)
    }

    fn number(&self, id: &str) -> i32 {
        let mut numbers = self.numbers.lock().unwrap_or_else(PoisonError::into_inner);
        let next = numbers.len() as i32 + 1;
        *numbers.entry(id.into()).or_insert(next)
    }
}

fn gone() -> Error {
    HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32).into()
}

/// Not an error: there's none.
fn none() -> Error {
    HRESULT(0).into()
}

fn numbers(all: &[i32]) -> Result<*mut SAFEARRAY> {
    unsafe {
        let array = SafeArrayCreateVector(VT_I4, 0, all.len() as u32);
        if array.is_null() {
            return Err(E_FAIL.into());
        }
        for (index, number) in all.iter().enumerate() {
            SafeArrayPutElement(array, &(index as i32), (&raw const *number).cast())?;
        }
        Ok(array)
    }
}

fn rect([left, top, width, height]: [f64; 4]) -> UiaRect {
    UiaRect {
        left,
        top,
        width,
        height,
    }
}

/// The window itself.
#[implement(
    IRawElementProviderSimple,
    IRawElementProviderFragment,
    IRawElementProviderFragmentRoot
)]
struct Root(Arc<Shared>);

/// Something on it.
#[implement(
    IRawElementProviderSimple,
    IRawElementProviderFragment,
    IInvokeProvider,
    IToggleProvider,
    IRangeValueProvider,
    IValueProvider,
    ISelectionItemProvider
)]
struct Item(Arc<Shared>, String);

fn item(shared: &Arc<Shared>, id: &str) -> IRawElementProviderFragment {
    Item(shared.clone(), id.into()).into()
}

impl IRawElementProviderSimple_Impl for Root_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider)
    }
    fn GetPatternProvider(&self, _: UIA_PATTERN_ID) -> Result<IUnknown> {
        Err(none())
    }
    fn GetPropertyValue(&self, property: UIA_PROPERTY_ID) -> Result<VARIANT> {
        self.0.read(|page| {
            Some(match property {
                UIA_NamePropertyId => BSTR::from(&page.title).into(),
                UIA_ControlTypePropertyId => UIA_WindowControlTypeId.0.into(),
                UIA_IsDialogPropertyId => true.into(),
                _ => VARIANT::default(),
            })
        })
    }
    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        let library = Library::get().ok_or_else(gone)?;
        let mut host = std::ptr::null_mut();
        unsafe {
            (library.host)(HWND(self.0.window as *mut _), &mut host).ok()?;
            Ok(IRawElementProviderSimple::from_raw(host))
        }
    }
}

impl IRawElementProviderFragment_Impl for Root_Impl {
    fn Navigate(&self, direction: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let id = self.0.read(|page| {
            let node = match direction {
                NavigateDirection_FirstChild => page.nodes.first(),
                NavigateDirection_LastChild => page.nodes.last(),
                _ => None,
            };
            Some(node.map(|node| node.id.clone()))
        })?;
        id.map(|id| item(&self.0, &id)).ok_or_else(none)
    }
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        // Windows gives it the window's.
        Err(none())
    }
    fn BoundingRectangle(&self) -> Result<UiaRect> {
        self.0.read(|page| Some(rect(page.place)))
    }
    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Err(none())
    }
    fn SetFocus(&self) -> Result<()> {
        Ok(())
    }
    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(self.to_interface())
    }
}

impl IRawElementProviderFragmentRoot_Impl for Root_Impl {
    fn ElementProviderFromPoint(&self, x: f64, y: f64) -> Result<IRawElementProviderFragment> {
        let id = self.0.read(|page| {
            let inside = |[left, top, width, height]: [f64; 4]| {
                (left..left + width).contains(&x) && (top..top + height).contains(&y)
            };
            // What can be used comes before a text that's on it.
            let hits = || page.nodes.iter().filter(|node| inside(node.place));
            let used = hits().find(|node| node.role != Role::Text);
            Some(used.or(hits().next()).map(|node| node.id.clone()))
        })?;
        Ok(id.map_or_else(|| self.to_interface(), |id| item(&self.0, &id)))
    }
    fn GetFocus(&self) -> Result<IRawElementProviderFragment> {
        let focus = self.0.read(|page| Some(page.focus.clone()))?;
        focus.map(|id| item(&self.0, &id)).ok_or_else(none)
    }
}

impl Item {
    fn read<T>(&self, get: impl FnOnce(&Node) -> Option<T>) -> Result<T> {
        self.0.read(|page| {
            let node = page.nodes.iter().find(|node| node.id == self.1);
            node.and_then(get)
        })
    }

    fn slide(&self) -> Result<Slide> {
        self.read(|node| match &node.role {
            Role::Slider(slide) => Some(slide.clone()),
            _ => None,
        })
    }

    fn wish(&self, wish: Wish) -> Result<()> {
        self.read(|_| Some(()))?;
        (self.0.wish)(self.1.clone(), wish);
        Ok(())
    }
}

impl IRawElementProviderSimple_Impl for Item_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider)
    }
    fn GetPatternProvider(&self, pattern: UIA_PATTERN_ID) -> Result<IUnknown> {
        let role = self.read(|node| Some(node.role.clone()))?;
        Ok(match (role, pattern) {
            (Role::Button, UIA_InvokePatternId) => self.to_interface::<IInvokeProvider>().into(),
            (Role::Toggle(_), UIA_TogglePatternId) => self.to_interface::<IToggleProvider>().into(),
            (Role::Choice(_), UIA_SelectionItemPatternId) => {
                self.to_interface::<ISelectionItemProvider>().into()
            }
            (Role::Slider(_), UIA_RangeValuePatternId) => {
                self.to_interface::<IRangeValueProvider>().into()
            }
            (Role::Slider(_) | Role::Disc(_) | Role::Edit(_), UIA_ValuePatternId) => {
                self.to_interface::<IValueProvider>().into()
            }
            _ => return Err(none()),
        })
    }
    fn GetPropertyValue(&self, property: UIA_PROPERTY_ID) -> Result<VARIANT> {
        let focus = self.0.read(|page| Some(page.focus.clone()))?;
        self.read(|node| {
            let used = !matches!(node.role, Role::Text | Role::None);
            Some(match property {
                UIA_NamePropertyId => BSTR::from(&node.name).into(),
                UIA_AutomationIdPropertyId => BSTR::from(&node.id).into(),
                UIA_ControlTypePropertyId => match node.role {
                    Role::None | Role::Text => UIA_TextControlTypeId,
                    Role::Button | Role::Toggle(_) => UIA_ButtonControlTypeId,
                    Role::Choice(_) => UIA_RadioButtonControlTypeId,
                    Role::Slider(_) | Role::Disc(_) => UIA_SliderControlTypeId,
                    Role::Edit(_) => UIA_EditControlTypeId,
                }
                .0
                .into(),
                UIA_IsKeyboardFocusablePropertyId => used.into(),
                UIA_IsEnabledPropertyId => (!node.off).into(),
                UIA_HasKeyboardFocusPropertyId => (focus.as_ref() == Some(&node.id)).into(),
                UIA_IsControlElementPropertyId | UIA_IsContentElementPropertyId => true.into(),
                _ => VARIANT::default(),
            })
        })
    }
    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        Err(none())
    }
}

impl IRawElementProviderFragment_Impl for Item_Impl {
    fn Navigate(&self, direction: NavigateDirection) -> Result<IRawElementProviderFragment> {
        if direction == NavigateDirection_Parent {
            return Ok(Root(self.0.clone()).into());
        }
        let id = self.0.read(|page| {
            let at = page.nodes.iter().position(|node| node.id == self.1)?;
            let to = match direction {
                NavigateDirection_NextSibling => at.checked_add(1),
                NavigateDirection_PreviousSibling => at.checked_sub(1),
                _ => None,
            };
            Some(to.and_then(|to| page.nodes.get(to)).map(|n| n.id.clone()))
        })?;
        id.map(|id| item(&self.0, &id)).ok_or_else(none)
    }
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        numbers(&[UiaAppendRuntimeId as i32, self.0.number(&self.1)])
    }
    fn BoundingRectangle(&self) -> Result<UiaRect> {
        self.read(|node| Some(rect(node.place)))
    }
    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Err(none())
    }
    fn SetFocus(&self) -> Result<()> {
        self.wish(Wish::Focus)
    }
    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(Root(self.0.clone()).into())
    }
}

impl IInvokeProvider_Impl for Item_Impl {
    fn Invoke(&self) -> Result<()> {
        self.wish(Wish::Press)
    }
}

impl IToggleProvider_Impl for Item_Impl {
    fn Toggle(&self) -> Result<()> {
        self.wish(Wish::Press)
    }
    fn ToggleState(&self) -> Result<ToggleState> {
        self.read(|node| {
            Some(match node.role {
                Role::Toggle(true) => ToggleState_On,
                _ => ToggleState_Off,
            })
        })
    }
}

impl IRangeValueProvider_Impl for Item_Impl {
    fn SetValue(&self, value: f64) -> Result<()> {
        let end = f64::from(self.slide()?.end);
        if !(0.0..=end).contains(&value) {
            return Err(E_INVALIDARG.into());
        }
        self.wish(Wish::Set(value as f32))
    }
    fn Value(&self) -> Result<f64> {
        self.slide().map(|slide| slide.value.into())
    }
    fn IsReadOnly(&self) -> Result<BOOL> {
        Ok(false.into())
    }
    fn Maximum(&self) -> Result<f64> {
        self.slide().map(|slide| slide.end.into())
    }
    fn Minimum(&self) -> Result<f64> {
        Ok(0.0)
    }
    fn LargeChange(&self) -> Result<f64> {
        self.slide().map(|slide| slide.page.into())
    }
    fn SmallChange(&self) -> Result<f64> {
        self.slide().map(|slide| slide.step.into())
    }
}

/// What's in a field, or the value of a slider in words. Setting that is what the numbers are for.
impl IValueProvider_Impl for Item_Impl {
    fn SetValue(&self, value: &PCWSTR) -> Result<()> {
        if self.read(|node| Some(matches!(node.role, Role::Edit(_))))? {
            // Nobody else has to be believed that there is a text.
            let text = if value.is_null() {
                String::new()
            } else {
                unsafe { String::from_utf16_lossy(value.as_wide()) }
            };
            return self.wish(Wish::Write(text));
        }
        Err(E_INVALIDARG.into())
    }
    fn Value(&self) -> Result<BSTR> {
        self.read(|node| match &node.role {
            Role::Slider(slide) => Some(slide.said.clone().into()),
            Role::Disc(spot) => Some(spot.said.clone().into()),
            Role::Edit(text) => Some(text.into()),
            _ => None,
        })
    }
    fn IsReadOnly(&self) -> Result<BOOL> {
        self.read(|node| Some((!matches!(node.role, Role::Edit(_))).into()))
    }
}

impl ISelectionItemProvider_Impl for Item_Impl {
    fn Select(&self) -> Result<()> {
        self.wish(Wish::Press)
    }
    fn AddToSelection(&self) -> Result<()> {
        self.wish(Wish::Press)
    }
    fn RemoveFromSelection(&self) -> Result<()> {
        Err(E_INVALIDARG.into())
    }
    fn IsSelected(&self) -> Result<BOOL> {
        self.read(|node| Some((node.role == Role::Choice(true)).into()))
    }
    fn SelectionContainer(&self) -> Result<IRawElementProviderSimple> {
        Err(none())
    }
}

thread_local! {
    static WINDOWS: RefCell<HashMap<isize, Arc<Shared>>> = RefCell::default();
    /// Whether anyone ever asked. Until then nobody has to be told of changes.
    static ASKED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The part of a window that can be asked, as long as the window's there.
pub struct Access(Arc<Shared>);

impl Access {
    /// `wish` can be called on any thread.
    pub fn new(window: HWND, wish: impl Fn(String, Wish) + Send + Sync + 'static) -> Self {
        let shared = Arc::new(Shared {
            window: window.0 as isize,
            page: Mutex::new(Some(Page::default())),
            numbers: Mutex::default(),
            wish: Box::new(wish),
        });
        WINDOWS.with_borrow_mut(|all| all.insert(shared.window, shared.clone()));
        Self(shared)
    }

    /// Takes over what's on the window now, and tells who listens what's different.
    pub fn show(&self, page: Page) {
        let before = {
            let mut now = self.0.page();
            if now.as_ref() == Some(&page) {
                return;
            }
            now.replace(page.clone()).unwrap_or_default()
        };
        let Some(library) = Library::get_if_asked() else {
            return;
        };
        let ids = |page: &Page| page.nodes.iter().map(|n| n.id.clone()).collect::<Vec<_>>();
        let element =
            |id: &str| -> Option<IRawElementProviderSimple> { item(&self.0, id).cast().ok() };
        unsafe {
            if ids(&before) != ids(&page) {
                let root: IRawElementProviderSimple = Root(self.0.clone()).into();
                let kind = StructureChangeType_ChildrenInvalidated;
                _ = (library.structure)(root.as_raw(), kind, std::ptr::null_mut(), 0);
            }
            for node in &page.nodes {
                let old = before.nodes.iter().find(|old| old.id == node.id);
                let Some(old) = old.filter(|old| old.role != node.role) else {
                    continue;
                };
                let Some(element) = element(&node.id) else {
                    continue;
                };
                let tell = |property, from: VARIANT, to: VARIANT| {
                    _ = (library.changed)(element.as_raw(), property, from, to);
                };
                match (&old.role, &node.role) {
                    (Role::Toggle(from), Role::Toggle(to)) => {
                        let state = |on: bool| VARIANT::from(i32::from(on));
                        tell(UIA_ToggleToggleStatePropertyId, state(*from), state(*to));
                    }
                    (Role::Slider(from), Role::Slider(to)) => {
                        let value = |slide: &Slide| VARIANT::from(f64::from(slide.value));
                        tell(UIA_RangeValueValuePropertyId, value(from), value(to));
                    }
                    (Role::Disc(from), Role::Disc(to)) => {
                        let value = |spot: &Spot| VARIANT::from(BSTR::from(&spot.said));
                        tell(UIA_ValueValuePropertyId, value(from), value(to));
                    }
                    (Role::Edit(from), Role::Edit(to)) => {
                        let value = |text: &str| VARIANT::from(BSTR::from(text));
                        tell(UIA_ValueValuePropertyId, value(from), value(to));
                    }
                    (Role::Choice(false), Role::Choice(true)) => {
                        let id = UIA_SelectionItem_ElementSelectedEventId;
                        _ = (library.event)(element.as_raw(), id);
                    }
                    _ => {}
                }
            }
            if before.focus != page.focus
                && let Some(element) = page.focus.as_deref().and_then(element)
            {
                _ = (library.event)(element.as_raw(), UIA_AutomationFocusChangedEventId);
            }
        }
    }
}

/// Has a screen reader say this, whatever it's on. Without one nothing is loaded.
pub fn say(window: HWND, text: &str) {
    let mut reads = BOOL::default();
    let there = unsafe {
        SystemParametersInfoW(
            SPI_GETSCREENREADER,
            0,
            Some((&raw mut reads).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    if !ASKED.get() && !(there.is_ok() && reads.as_bool()) {
        return;
    }
    let Some(library) = Library::get() else {
        return;
    };
    let page = Page {
        title: "Quartz".into(),
        ..Page::default()
    };
    let shared = Arc::new(Shared {
        window: window.0 as isize,
        page: Mutex::new(Some(page)),
        numbers: Mutex::default(),
        wish: Box::new(|_, _| {}),
    });
    let root: IRawElementProviderSimple = Root(shared).into();
    let (text, about) = (BSTR::from(text), BSTR::from("Quartz"));
    unsafe {
        _ = (library.say)(
            root.as_raw(),
            NotificationKind_Other,
            NotificationProcessing_ImportantAll,
            text.as_ptr() as *mut _,
            about.as_ptr() as *mut _,
        )
    };
}

impl Library {
    fn get_if_asked() -> Option<&'static Self> {
        ASKED.get().then(Self::get).flatten()
    }
}

impl Drop for Access {
    fn drop(&mut self) {
        self.0.page().take();
        WINDOWS.with_borrow_mut(|all| all.remove(&self.0.window));
        if let Some(library) = Library::get_if_asked() {
            // Says that nothing more comes from this window.
            let window = HWND(self.0.window as *mut _);
            unsafe { (library.answer)(window, WPARAM(0), LPARAM(0), std::ptr::null_mut()) };
        }
    }
}

/// For a window procedure: the answer to `WM_GETOBJECT`, if it's this that's asked for.
pub fn answer(window: HWND, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
    // Only the lower half says what it's about.
    if lparam.0 as i32 != UiaRootObjectId {
        return None;
    }
    let shared = WINDOWS.with_borrow(|all| all.get(&(window.0 as isize)).cloned())?;
    let library = Library::get()?;
    ASKED.set(true);
    let root: IRawElementProviderSimple = ComObject::new(Root(shared)).to_interface();
    Some(unsafe { (library.answer)(window, wparam, lparam, root.as_raw()) })
}
