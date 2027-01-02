use tether_core::MAX_CLIPBOARD_TEXT;

const COPY_FAILED: &str = "Could not copy that. Try again.";
const PASTE_FAILED: &str = "There is no text to paste.";
const LONGEST_SYNCED: usize = 2 * MAX_CLIPBOARD_TEXT;

pub fn copy(text: &str) -> Result<(), String> {
    system::place(text, false, 1)
        .then_some(())
        .ok_or(COPY_FAILED.into())
}

pub fn paste() -> Result<String, String> {
    system::text().ok_or(PASTE_FAILED.into())
}

pub fn place_from_phone(text: &str) -> bool {
    system::place(&with_windows_lines(text), true, system::TRIES)
}

pub fn text_to_sync() -> Option<String> {
    system::text_to_sync().map(|text| text.replace("\r\n", "\n"))
}

fn with_windows_lines(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\n', "\r\n")
}

fn first_text(units: &[u16], longest: usize) -> Option<String> {
    let end = units.iter().take(longest + 1).position(|unit| *unit == 0);
    let end = end.or((units.len() <= longest).then_some(units.len()))?;
    (end > 0).then(|| String::from_utf16_lossy(&units[..end]))
}

#[cfg(windows)]
mod system {
    use std::{
        mem::{forget, size_of_val},
        ptr::null_mut,
        thread::sleep,
        time::Duration,
    };

    use windows_sys::{
        Win32::{
            Foundation::{GlobalFree, HGLOBAL},
            System::{
                DataExchange::{
                    CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable,
                    OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
                },
                Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock},
                Ole::CF_UNICODETEXT,
            },
        },
        core::PCWSTR,
        w,
    };

    use super::{LONGEST_SYNCED, first_text};

    pub const TRIES: u32 = 10;
    const BETWEEN_TRIES: Duration = Duration::from_millis(50);
    const FROM_TETHER: PCWSTR = w!("Tether Clipboard");
    const IN_CLOUD: PCWSTR = w!("CanUploadToCloudClipboard");
    const IN_HISTORY: PCWSTR = w!("CanIncludeInClipboardHistory");
    const NOT_FOR_MONITORS: PCWSTR = w!("ExcludeClipboardContentFromMonitorProcessing");
    const NOT_FOR_VIEWERS: PCWSTR = w!("Clipboard Viewer Ignore");

    struct Clipboard;

    impl Clipboard {
        fn open(tries: u32) -> Option<Self> {
            for attempt in 0..tries {
                if attempt > 0 {
                    sleep(BETWEEN_TRIES);
                }
                if unsafe { OpenClipboard(null_mut()) } != 0 {
                    return Some(Self);
                }
            }
            None
        }

        fn has(&self, name: PCWSTR) -> bool {
            unsafe { IsClipboardFormatAvailable(RegisterClipboardFormatW(name)) != 0 }
        }

        fn read<T: Copy, R>(&self, format: u32, work: impl FnOnce(&[T]) -> R) -> Option<R> {
            unsafe {
                let memory = GetClipboardData(format);
                if memory.is_null() {
                    return None;
                }
                let source = GlobalLock(memory).cast::<T>();
                if source.is_null() {
                    return None;
                }
                let count = GlobalSize(memory) / size_of::<T>();
                let result = work(std::slice::from_raw_parts(source, count));
                GlobalUnlock(memory);
                Some(result)
            }
        }

        fn forbids(&self, name: PCWSTR) -> bool {
            let format = unsafe { RegisterClipboardFormatW(name) };
            self.read(format, |answer: &[u32]| answer.first() == Some(&0))
                .unwrap_or(false)
        }

        fn is_private(&self) -> bool {
            self.has(NOT_FOR_MONITORS)
                || self.has(NOT_FOR_VIEWERS)
                || self.forbids(IN_HISTORY)
                || self.forbids(IN_CLOUD)
        }

        fn text(&self, longest: usize) -> Option<String> {
            self.read(CF_UNICODETEXT.into(), |units| first_text(units, longest))
                .flatten()
        }
    }

    impl Drop for Clipboard {
        fn drop(&mut self) {
            unsafe { CloseClipboard() };
        }
    }

    struct Memory(HGLOBAL);

    impl Memory {
        fn holding<T: Copy>(data: &[T]) -> Option<Self> {
            unsafe {
                let memory = GlobalAlloc(GMEM_MOVEABLE, size_of_val(data));
                if memory.is_null() {
                    return None;
                }
                let memory = Self(memory);
                let target = GlobalLock(memory.0).cast::<T>();
                if target.is_null() {
                    return None;
                }
                target.copy_from_nonoverlapping(data.as_ptr(), data.len());
                GlobalUnlock(memory.0);
                Some(memory)
            }
        }

        fn give(self, format: u32) -> bool {
            let given = unsafe { !SetClipboardData(format, self.0).is_null() };
            if given {
                forget(self);
            }
            given
        }
    }

    impl Drop for Memory {
        fn drop(&mut self) {
            unsafe { GlobalFree(self.0) };
        }
    }

    pub fn place(text: &str, from_phone: bool, tries: u32) -> bool {
        let units: Vec<u16> = text.encode_utf16().chain([0]).collect();
        let marks: &[(PCWSTR, u32)] = if from_phone {
            &[(FROM_TETHER, 1), (IN_CLOUD, 0)]
        } else {
            &[]
        };
        let Some(words) = Memory::holding(&units) else {
            return false;
        };
        let Some(_clipboard) = Clipboard::open(tries) else {
            return false;
        };
        unsafe { EmptyClipboard() };
        for (name, value) in marks {
            let format = unsafe { RegisterClipboardFormatW(*name) };
            let marked = Memory::holding(&[*value]).is_some_and(|memory| memory.give(format));
            if !marked {
                return false;
            }
        }
        words.give(CF_UNICODETEXT.into())
    }

    pub fn text() -> Option<String> {
        Clipboard::open(1)?.text(usize::MAX - 1)
    }

    pub fn text_to_sync() -> Option<String> {
        let clipboard = Clipboard::open(TRIES)?;
        if clipboard.has(FROM_TETHER) || clipboard.is_private() {
            return None;
        }
        clipboard.text(LONGEST_SYNCED)
    }

    #[cfg(test)]
    pub fn place_as(name: &str, value: u32, text: &str) {
        let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
        let units: Vec<u16> = text.encode_utf16().chain([0]).collect();
        let _clipboard = Clipboard::open(TRIES).unwrap();
        unsafe { EmptyClipboard() };
        let format = unsafe { RegisterClipboardFormatW(name.as_ptr()) };
        assert!(Memory::holding(&[value]).unwrap().give(format));
        assert!(Memory::holding(&units).unwrap().give(CF_UNICODETEXT.into()));
    }
}

#[cfg(not(windows))]
mod system {
    use super::{LONGEST_SYNCED, first_text};

    pub const TRIES: u32 = 1;

    pub fn place(_: &str, _: bool, _: u32) -> bool {
        false
    }

    pub fn text() -> Option<String> {
        None
    }

    pub fn text_to_sync() -> Option<String> {
        first_text(&[], LONGEST_SYNCED)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_ends_at_the_first_zero_and_has_a_limit() {
        let units = |text: &str| text.encode_utf16().collect::<Vec<u16>>();
        assert_eq!(first_text(&units("abc\0def"), 10).as_deref(), Some("abc"));
        assert_eq!(first_text(&units("abc"), 3).as_deref(), Some("abc"));
        assert_eq!(first_text(&units("abc\0"), 3).as_deref(), Some("abc"));
        assert_eq!(first_text(&units("abcd\0"), 3), None);
        assert_eq!(first_text(&units("abcd"), 3), None);
        assert_eq!(first_text(&units("\0abc"), 3), None);
        assert_eq!(first_text(&[], 3), None);
        assert_eq!(first_text(&units("é🙂\0"), 3).as_deref(), Some("é🙂"));
    }

    #[test]
    fn lines_from_the_phone_end_the_way_windows_expects() {
        assert_eq!(with_windows_lines("a\nb\r\nc\n"), "a\r\nb\r\nc\r\n");
    }

    #[cfg(windows)]
    #[test]
    fn only_text_that_may_be_shared_is_read_for_the_phone() {
        copy("one\r\ntwo 🙂").unwrap();
        assert_eq!(paste().as_deref(), Ok("one\r\ntwo 🙂"));
        assert_eq!(text_to_sync().as_deref(), Some("one\ntwo 🙂"));

        assert!(place_from_phone("from\nthe phone"));
        assert_eq!(paste().as_deref(), Ok("from\r\nthe phone"));
        assert_eq!(text_to_sync(), None);

        for (name, value) in [
            ("ExcludeClipboardContentFromMonitorProcessing", 1),
            ("Clipboard Viewer Ignore", 1),
            ("CanIncludeInClipboardHistory", 0),
            ("CanUploadToCloudClipboard", 0),
        ] {
            system::place_as(name, value, "a password");
            assert_eq!(paste().as_deref(), Ok("a password"));
            assert_eq!(text_to_sync(), None, "{name}");
        }
        system::place_as("CanUploadToCloudClipboard", 1, "not a password");
        assert_eq!(text_to_sync().as_deref(), Some("not a password"));

        copy(&"x".repeat(LONGEST_SYNCED + 1)).unwrap();
        assert_eq!(text_to_sync(), None);
        assert_eq!(paste().unwrap().len(), LONGEST_SYNCED + 1);
    }
}
