#[cfg(windows)]
use std::{mem::size_of, ptr::null_mut};

#[cfg(windows)]
use windows_sys::Win32::{
    Foundation::GlobalFree,
    System::{
        DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData},
        Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock},
        Ole::CF_UNICODETEXT,
    },
};

const COPY_FAILED: &str = "Could not copy that. Try again.";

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
