use std::{
    cell::RefCell,
    ffi::OsString,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::PathBuf,
    ptr::{null, null_mut},
    sync::{Arc, Mutex, OnceLock},
    time::Duration,
};

use tether_native_engine::{Event, ui::video::VideoPicture};
use windows_sys::{
    Win32::{
        Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, WPARAM},
        System::{
            DataExchange::{AddClipboardFormatListener, COPYDATASTRUCT},
            LibraryLoader::GetModuleHandleW,
            Threading::{CreateMutexW, GetCurrentProcessId},
        },
        UI::{
            Accessibility::{HWINEVENTHOOK, SetWinEventHook},
            WindowsAndMessaging::{
                ASFW_ANY, AllowSetForegroundWindow, CreateWindowExW, DefWindowProcW,
                EVENT_SYSTEM_FOREGROUND, FindWindowExW, HWND_MESSAGE, MB_ICONWARNING, MessageBoxW,
                PostMessageW, RegisterClassW, SMTO_NORMAL, SendMessageTimeoutW,
                WINEVENT_OUTOFCONTEXT, WM_APP, WM_CLIPBOARDUPDATE, WM_COPYDATA, WNDCLASSW,
            },
        },
    },
    w,
};

const WAKE: u32 = WM_APP + 1;
const SHOW: u32 = WM_APP + 2;
const QUIT: u32 = WM_APP + 3;
const FILES: u32 = WM_APP + 4;
const CLASS: *const u16 = w!("TetherNativeEvents");
const ANSWER_WITHIN_MS: u32 = 10_000;
const TRIES: u32 = 30;
const BETWEEN_TRIES: Duration = Duration::from_millis(100);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opening {
    First,
    HandedOver,
    NotTaken,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Signal {
    Engine(Event),
    Video(Arc<VideoPicture>),
    Files,
    Focused,
    Clipboard,
}

#[derive(Default)]
struct Waiting {
    events: Vec<Event>,
    frame: Option<Signal>,
    posted: bool,
}

type Listener = Box<dyn Fn(Signal)>;

static WAITING: Mutex<Waiting> = Mutex::new(Waiting {
    events: Vec::new(),
    frame: None,
    posted: false,
});
static TARGET: OnceLock<usize> = OnceLock::new();
static TO_SEND: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

thread_local! {
    static LISTENER: RefCell<Option<Listener>> = const { RefCell::new(None) };
}

pub fn deliver(event: Event) {
    wake(|waiting| match event {
        Event::ScreenFrame(_) => waiting.frame = Some(Signal::Engine(event)),
        event if waiting.events.contains(&event) => {}
        event => waiting.events.push(event),
    });
}

pub fn show(picture: Arc<VideoPicture>) {
    wake(|waiting| waiting.frame = Some(Signal::Video(picture)));
}

fn wake(add: impl FnOnce(&mut Waiting)) {
    let Some(target) = TARGET.get() else {
        return;
    };
    let mut waiting = WAITING.lock().expect("event lock");
    add(&mut waiting);
    if !waiting.posted {
        waiting.posted = unsafe { PostMessageW(*target as HWND, WAKE, 0, 0) } != 0;
    }
}

pub fn has_files() -> bool {
    !TO_SEND.lock().expect("file lock").is_empty()
}

pub fn take_files() -> Vec<PathBuf> {
    std::mem::take(&mut *TO_SEND.lock().expect("file lock"))
}

fn pack(files: &[PathBuf]) -> Vec<u8> {
    files
        .iter()
        .flat_map(|file| file.as_os_str().encode_wide().chain([0]))
        .flat_map(u16::to_ne_bytes)
        .collect()
}

fn unpack(bytes: &[u8]) -> Vec<PathBuf> {
    let (pairs, _) = bytes.as_chunks::<2>();
    let words: Vec<u16> = pairs.iter().copied().map(u16::from_ne_bytes).collect();
    words
        .split(|word| *word == 0)
        .filter(|name| !name.is_empty())
        .map(|name| OsString::from_wide(name).into())
        .collect()
}

fn accept(window: HWND, data: &COPYDATASTRUCT) -> bool {
    if data.dwData != FILES as usize || data.lpData.is_null() {
        return false;
    }
    let bytes =
        unsafe { std::slice::from_raw_parts(data.lpData.cast::<u8>(), data.cbData as usize) };
    let files = unpack(bytes);
    if files.is_empty() {
        return false;
    }
    TO_SEND.lock().expect("file lock").extend(files);
    unsafe { PostMessageW(window, FILES, 0, 0) != 0 }
}

fn hand_over(name: *const u16, files: &[PathBuf]) -> bool {
    let bytes = pack(files);
    let data = COPYDATASTRUCT {
        dwData: FILES as usize,
        cbData: bytes.len() as u32,
        lpData: bytes.as_ptr().cast_mut().cast(),
    };
    for _ in 0..TRIES {
        let first = unsafe { FindWindowExW(HWND_MESSAGE, null_mut(), CLASS, name) };
        if first.is_null() {
            std::thread::sleep(BETWEEN_TRIES);
            continue;
        }
        let mut taken = 0;
        return unsafe {
            AllowSetForegroundWindow(ASFW_ANY);
            SendMessageTimeoutW(
                first,
                WM_COPYDATA,
                0,
                &raw const data as LPARAM,
                SMTO_NORMAL,
                ANSWER_WITHIN_MS,
                &mut taken,
            ) != 0
                && taken != 0
        };
    }
    false
}

pub fn explain(title: &str, problem: &str) {
    let wide = |text: &str| -> Vec<u16> { text.encode_utf16().chain([0]).collect() };
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(problem).as_ptr(),
            wide(title).as_ptr(),
            MB_ICONWARNING,
        );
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
    if message == WM_CLIPBOARDUPDATE {
        tell(Signal::Clipboard);
        return 0;
    }
    if message == WM_COPYDATA {
        let data = unsafe { (l as *const COPYDATASTRUCT).as_ref() };
        return data.is_some_and(|data| accept(window, data)).into();
    }
    if message == FILES {
        tell(Signal::Files);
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
    for signal in events.into_iter().map(Signal::Engine).chain(frame) {
        tell(signal);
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

pub fn open(name: &str, files: Vec<PathBuf>) -> Opening {
    let title: Vec<u16> = name.encode_utf16().chain([0]).collect();
    unsafe {
        let mutex = CreateMutexW(null(), 0, title.as_ptr());
        if mutex.is_null() || GetLastError() == ERROR_ALREADY_EXISTS {
            if !files.is_empty() {
                return if hand_over(title.as_ptr(), &files) {
                    Opening::HandedOver
                } else {
                    Opening::NotTaken
                };
            }
            let first = FindWindowExW(HWND_MESSAGE, null_mut(), CLASS, title.as_ptr());
            if !first.is_null() {
                AllowSetForegroundWindow(ASFW_ANY);
                PostMessageW(first, SHOW, 0, 0);
            }
            return Opening::HandedOver;
        }
    }
    TO_SEND.lock().expect("file lock").extend(files);
    let window = unsafe {
        let instance = GetModuleHandleW(null());
        let description = WNDCLASSW {
            lpfnWndProc: Some(receive),
            hInstance: instance,
            lpszClassName: CLASS,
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
            CLASS,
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
    unsafe { AddClipboardFormatListener(window) };
    let _ = TARGET.set(window as usize);
    Opening::First
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_reach_the_first_copy_as_they_are() {
        let odd = OsString::from_wide(&[0x43, 0x3a, 0x5c, 0xd800, 0x2e, 0x61]);
        let files = vec![
            PathBuf::from(r"C:\My files\a & b (1).txt"),
            PathBuf::from(r"\\server\share\Café 🌻.jpg"),
            PathBuf::from(odd),
        ];
        assert_eq!(unpack(&pack(&files)), files);
    }

    #[test]
    fn a_broken_message_holds_no_files() {
        assert!(unpack(&[]).is_empty());
        assert!(unpack(&[0, 0, 0, 0]).is_empty());
        assert!(unpack(b"C").is_empty());
    }

    #[test]
    fn only_a_message_meant_for_files_is_taken() {
        let bytes = pack(&[PathBuf::from(r"C:\a.txt")]);
        let mut data = COPYDATASTRUCT {
            dwData: 1,
            cbData: bytes.len() as u32,
            lpData: bytes.as_ptr().cast_mut().cast(),
        };
        assert!(!accept(null_mut(), &data));
        data.dwData = FILES as usize;
        data.cbData = 0;
        assert!(!accept(null_mut(), &data));
        data.lpData = null_mut();
        assert!(!accept(null_mut(), &data));
        assert!(!has_files());
    }
}
