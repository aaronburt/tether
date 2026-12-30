use std::{mem::size_of, ptr::null_mut};

use windows::Win32::{
    Foundation::HWND as ShellWindow,
    System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
    UI::Shell::{ITaskbarList2, TaskbarList},
};
use windows_sys::{
    Win32::{
        Foundation::{GlobalFree, HWND, RECT},
        Graphics::Gdi::{
            GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
        },
        System::{
            DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData},
            Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock},
            Ole::CF_UNICODETEXT,
        },
        UI::WindowsAndMessaging::{
            GWL_STYLE, GetWindowLongPtrW, GetWindowPlacement, HWND_NOTOPMOST, HWND_TOPMOST,
            RemovePropW, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER,
            SWP_NOSIZE, SWP_NOZORDER, SetPropW, SetWindowLongPtrW, SetWindowPlacement,
            SetWindowPos, WINDOWPLACEMENT, WS_OVERLAPPEDWINDOW,
        },
    },
    w,
};

const KEEP_TASKBAR: *const u16 = w!("NonRudeHWND");
const COPY_FAILED: &str = "Could not copy that. Try again.";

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

pub fn pin(window: usize, pinned: bool) -> Result<(), String> {
    let place = if pinned { HWND_TOPMOST } else { HWND_NOTOPMOST };
    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
    match unsafe { SetWindowPos(window as HWND, place, 0, 0, 0, 0, flags) } {
        0 => Err("Could not keep the window on top.".into()),
        _ => Ok(()),
    }
}

fn cover_taskbar(window: usize, covered: bool) -> windows::core::Result<()> {
    unsafe {
        let taskbar: ITaskbarList2 = CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER)?;
        taskbar.HrInit()?;
        taskbar.MarkFullscreenWindow(ShellWindow(window as _), covered)
    }
}

pub struct FullScreen {
    window: usize,
    style: isize,
    placement: WINDOWPLACEMENT,
    keeps_taskbar: usize,
}

impl FullScreen {
    pub fn enter(window: usize) -> Result<Self, String> {
        const FAILED: &str = "Could not switch to full screen.";
        let handle = window as HWND;
        unsafe {
            let mut placement = WINDOWPLACEMENT {
                length: size_of::<WINDOWPLACEMENT>() as u32,
                ..WINDOWPLACEMENT::default()
            };
            let mut monitor = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..MONITORINFO::default()
            };
            let screen = MonitorFromWindow(handle, MONITOR_DEFAULTTONEAREST);
            if GetWindowPlacement(handle, &mut placement) == 0
                || GetMonitorInfoW(screen, &mut monitor) == 0
            {
                return Err(FAILED.into());
            }
            let style = GetWindowLongPtrW(handle, GWL_STYLE);
            SetWindowLongPtrW(handle, GWL_STYLE, style & !(WS_OVERLAPPEDWINDOW as isize));
            let RECT {
                left,
                top,
                right,
                bottom,
            } = monitor.rcMonitor;
            SetWindowPos(
                handle,
                null_mut(),
                left,
                top,
                right - left,
                bottom - top,
                SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_FRAMECHANGED,
            );
            let entered = Self {
                window,
                style,
                placement,
                keeps_taskbar: RemovePropW(handle, KEEP_TASKBAR) as usize,
            };
            cover_taskbar(window, true).map_err(|_| FAILED)?;
            Ok(entered)
        }
    }
}

impl Drop for FullScreen {
    fn drop(&mut self) {
        let handle = self.window as HWND;
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_FRAMECHANGED;
        let _ = cover_taskbar(self.window, false);
        unsafe {
            SetWindowLongPtrW(handle, GWL_STYLE, self.style);
            SetWindowPlacement(handle, &self.placement);
            SetWindowPos(handle, null_mut(), 0, 0, 0, 0, flags);
            if self.keeps_taskbar != 0 {
                SetPropW(handle, KEEP_TASKBAR, self.keeps_taskbar as _);
            }
        }
    }
}
