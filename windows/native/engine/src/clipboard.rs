#[cfg(windows)]
use std::{mem::size_of, ptr::null_mut};

#[cfg(windows)]
use windows_sys::Win32::{
    Foundation::GlobalFree,
    System::{
        DataExchange::{
            CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
        },
        Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock},
        Ole::CF_UNICODETEXT,
    },
};

const COPY_FAILED: &str = "Could not copy that. Try again.";
const PASTE_FAILED: &str = "There is no text to paste.";

#[cfg(windows)]
pub fn copy(text: &str) -> Result<(), String> {
    let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
    unsafe {
        let memory = GlobalAlloc(GMEM_MOVEABLE, wide.len() * size_of::<u16>());
        if memory.is_null() {
            return Err(COPY_FAILED.into());
        }
        let target = GlobalLock(memory).cast::<u16>();
        if target.is_null() {
            GlobalFree(memory);
            return Err(COPY_FAILED.into());
        }
        target.copy_from_nonoverlapping(wide.as_ptr(), wide.len());
        GlobalUnlock(memory);
        if OpenClipboard(null_mut()) == 0 {
            GlobalFree(memory);
            return Err(COPY_FAILED.into());
        }
        EmptyClipboard();
        let kept = SetClipboardData(CF_UNICODETEXT.into(), memory);
        CloseClipboard();
        if kept.is_null() {
            GlobalFree(memory);
            return Err(COPY_FAILED.into());
        }
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn copy(_: &str) -> Result<(), String> {
    Err(COPY_FAILED.into())
}

#[cfg(windows)]
pub fn paste() -> Result<String, String> {
    unsafe {
        if OpenClipboard(null_mut()) == 0 {
            return Err(PASTE_FAILED.into());
        }
        let memory = GetClipboardData(CF_UNICODETEXT.into());
        let source = if memory.is_null() {
            null_mut()
        } else {
            GlobalLock(memory).cast::<u16>()
        };
        let text = (!source.is_null()).then(|| {
            let room = GlobalSize(memory) / size_of::<u16>();
            let units = std::slice::from_raw_parts(source, room);
            let text =
                String::from_utf16_lossy(units.split(|unit| *unit == 0).next().unwrap_or_default());
            GlobalUnlock(memory);
            text
        });
        CloseClipboard();
        text.filter(|text| !text.is_empty())
            .ok_or(PASTE_FAILED.into())
    }
}

#[cfg(not(windows))]
pub fn paste() -> Result<String, String> {
    Err(PASTE_FAILED.into())
}
