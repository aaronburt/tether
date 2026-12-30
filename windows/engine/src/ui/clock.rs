#[cfg(windows)]
pub fn when(milliseconds: i64, now: i64) -> String {
    let Some(moment) = local(milliseconds) else {
        return String::new();
    };
    let time = time(&moment);
    let today = local(now).is_some_and(|now| {
        (now.wYear, now.wMonth, now.wDay) == (moment.wYear, moment.wMonth, moment.wDay)
    });
    if today {
        time
    } else {
        format!("{}, {time}", date(&moment, "d MMM"))
    }
}

#[cfg(windows)]
pub fn full(milliseconds: i64) -> String {
    local(milliseconds).map_or_else(String::new, |moment| {
        format!("{}, {}", date(&moment, "d MMMM yyyy"), time(&moment))
    })
}

#[cfg(windows)]
use windows_sys::Win32::{
    Foundation::{FILETIME, SYSTEMTIME},
    Globalization::{GetDateFormatEx, GetTimeFormatEx, TIME_NOSECONDS},
    System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime},
};

#[cfg(windows)]
fn local(milliseconds: i64) -> Option<SYSTEMTIME> {
    let ticks = u64::try_from(milliseconds.checked_mul(10_000)?.checked_add(EPOCH)?).ok()?;
    let file = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let mut world = SYSTEMTIME::default();
    let mut local = SYSTEMTIME::default();
    let converted = unsafe {
        FileTimeToSystemTime(&file, &mut world) != 0
            && SystemTimeToTzSpecificLocalTime(std::ptr::null(), &world, &mut local) != 0
    };
    converted.then_some(local)
}

#[cfg(windows)]
const EPOCH: i64 = 116_444_736_000_000_000;

#[cfg(windows)]
fn time(moment: &SYSTEMTIME) -> String {
    let mut text = [0u16; 64];
    let length = unsafe {
        GetTimeFormatEx(
            std::ptr::null(),
            TIME_NOSECONDS,
            moment,
            std::ptr::null(),
            text.as_mut_ptr(),
            text.len() as i32,
        )
    };
    finish(&text, length)
}

#[cfg(windows)]
fn date(moment: &SYSTEMTIME, picture: &str) -> String {
    let picture: Vec<u16> = picture.encode_utf16().chain([0]).collect();
    let mut text = [0u16; 64];
    let length = unsafe {
        GetDateFormatEx(
            std::ptr::null(),
            0,
            moment,
            picture.as_ptr(),
            text.as_mut_ptr(),
            text.len() as i32,
            std::ptr::null(),
        )
    };
    finish(&text, length)
}

#[cfg(windows)]
fn finish(text: &[u16], length: i32) -> String {
    String::from_utf16_lossy(&text[..usize::try_from(length - 1).unwrap_or(0)])
}

#[cfg(not(windows))]
pub fn when(milliseconds: i64, _: i64) -> String {
    let minutes = milliseconds.div_euclid(60_000).rem_euclid(1440);
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

#[cfg(not(windows))]
pub fn full(milliseconds: i64) -> String {
    when(milliseconds, 0)
}

pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as i64)
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn only_another_day_shows_its_date() {
        let moment = 1_767_096_000_000;
        let today = when(moment, moment);
        assert!(!today.is_empty());
        let earlier = when(moment, moment + 3 * 86_400_000);
        assert!(earlier.ends_with(&today) && earlier.len() > today.len());
        assert!(full(moment).contains("2025"));
        assert_eq!(when(i64::MAX, 0), "");
    }
}
