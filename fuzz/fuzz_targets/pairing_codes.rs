#![no_main]

use libfuzzer_sys::fuzz_target;
use tether_core::{SetupKey, PairingCode};

fuzz_target!(|data: &[u8]| {
    if let Ok(text) = std::str::from_utf8(data) {
        let _ = SetupKey::parse(text);
        let _ = PairingCode::parse(text);
    }
});
