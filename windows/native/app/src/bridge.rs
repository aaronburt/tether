use std::{
    cell::RefCell,
    ptr::{null, null_mut},
    sync::{Mutex, OnceLock},
};

use tether_native_engine::{Event, ScreenFrameEvent};
use windows_sys::{
    Win32::{
        Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, WPARAM},
        System::{
            LibraryLoader::GetModuleHandleW,
            Threading::{CreateMutexW, GetCurrentProcessId},
        },
        UI::{
            Accessibility::{HWINEVENTHOOK, SetWinEventHook},
            WindowsAndMessaging::{
                ASFW_ANY, AllowSetForegroundWindow, CreateWindowExW, DefWindowProcW,
                EVENT_SYSTEM_FOREGROUND, FindWindowExW, HWND_MESSAGE, PostMessageW, RegisterClassW,
                WINEVENT_OUTOFCONTEXT, WM_APP, WNDCLASSW,
            },
        },
    },
    w,
};

const WAKE: u32 = WM_APP + 1;
const SHOW: u32 = WM_APP + 2;
const QUIT: u32 = WM_APP + 3;

#[derive(Debug, Clone, PartialEq)]
pub enum Signal {
    Engine(Event),
    Focused,
}

#[derive(Default)]
struct Waiting {
    events: Vec<Event>,
    frame: Option<ScreenFrameEvent>,
    posted: bool,
}

type Listener = Box<dyn Fn(Signal)>;

static WAITING: Mutex<Waiting> = Mutex::new(Waiting {
    events: Vec::new(),
    frame: None,
    posted: false,
});
static TARGET: OnceLock<usize> = OnceLock::new();

thread_local! {
    static LISTENER: RefCell<Option<Listener>> = const { RefCell::new(None) };
}

pub fn deliver(event: Event) {
    let Some(target) = TARGET.get() else {
        return;
    };
    let mut waiting = WAITING.lock().expect("event lock");
    match event {
        Event::ScreenFrame(frame) => waiting.frame = Some(frame),
        event if waiting.events.contains(&event) => {}
        event => waiting.events.push(event),
    }
    if !waiting.posted {
        waiting.posted = unsafe { PostMessageW(*target as HWND, WAKE, 0, 0) } != 0;
    }
}

pub fn listen(listener: impl Fn(Signal) + 'static) {
    LISTENER.with(|slot| *slot.borrow_mut() = Some(Box::new(listener)));
}

fn tell(signal: Signal) {
    LISTENER.with(|slot| {
        if let Some(listener) = slot.borrow().as_ref() {
            listener(signal);
        }
    });
}

unsafe extern "system" fn receive(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if message == SHOW {
        tell(Signal::Engine(Event::Show));
        return 0;
    }
    if message == QUIT {
        tell(Signal::Engine(Event::Quit));
        return 0;
    }
    if message != WAKE {
        return unsafe { DefWindowProcW(window, message, w, l) };
    }
    let (events, frame) = {
        let mut waiting = WAITING.lock().expect("event lock");
        waiting.posted = false;
        (std::mem::take(&mut waiting.events), waiting.frame.take())
    };
    for event in events.into_iter().chain(frame.map(Event::ScreenFrame)) {
        tell(Signal::Engine(event));
    }
    0
}

unsafe extern "system" fn focused(
    _: HWINEVENTHOOK,
    _: u32,
    _: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    tell(Signal::Focused);
}

pub fn open(name: &str) -> bool {
    let class = w!("TetherNativeEvents");
    let title: Vec<u16> = name.encode_utf16().chain([0]).collect();
    unsafe {
        let mutex = CreateMutexW(null(), 0, title.as_ptr());
        if mutex.is_null() || GetLastError() == ERROR_ALREADY_EXISTS {
            let first = FindWindowExW(HWND_MESSAGE, null_mut(), class, title.as_ptr());
            if !first.is_null() {
                AllowSetForegroundWindow(ASFW_ANY);
                PostMessageW(first, SHOW, 0, 0);
            }
            return false;
        }
    }
    let window = unsafe {
        let instance = GetModuleHandleW(null());
        let description = WNDCLASSW {
            lpfnWndProc: Some(receive),
            hInstance: instance,
            lpszClassName: class,
            ..WNDCLASSW::default()
        };
        RegisterClassW(&description);
        SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            null_mut(),
            Some(focused),
            GetCurrentProcessId(),
            0,
            WINEVENT_OUTOFCONTEXT,
        );
        CreateWindowExW(
            0,
            class,
            title.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            null_mut(),
            instance,
            null(),
        )
    };
    assert!(!window.is_null(), "Tether could not listen for events");
    let _ = TARGET.set(window as usize);
    true
}
