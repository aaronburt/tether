#[cfg(windows)]
use windows_registry::CURRENT_USER;

use crate::host::Identity;

#[cfg(windows)]
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

#[cfg(windows)]
pub fn enabled(identity: &Identity) -> bool {
    CURRENT_USER
        .open(RUN)
        .and_then(|key| key.get_string(&identity.entry))
        .is_ok()
}

#[cfg(windows)]
pub fn set(identity: &Identity, enabled: bool) -> Result<(), String> {
    let key = CURRENT_USER
        .create(RUN)
        .map_err(|error| error.to_string())?;
    if enabled {
        let program = std::env::current_exe().map_err(|error| error.to_string())?;
        key.set_string(
            &identity.entry,
            format!("\"{}\" --minimized", program.display()),
        )
        .map_err(|error| error.to_string())
    } else if self::enabled(identity) {
        key.remove_value(&identity.entry)
            .map_err(|error| error.to_string())
    } else {
        Ok(())
    }
}

#[cfg(not(windows))]
pub fn enabled(_: &Identity) -> bool {
    false
}

#[cfg(not(windows))]
pub fn set(_: &Identity, _: bool) -> Result<(), String> {
    Err("only Windows can start Tether".into())
}
