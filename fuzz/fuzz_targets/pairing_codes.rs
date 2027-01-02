#![no_main]

use libfuzzer_sys::fuzz_target;
use tether_core::{DirectCode, PairingCode, SetupKey, read_pairing_code};

fuzz_target!(|data: &[u8]| {
    if let Ok(text) = std::str::from_utf8(data) {
        let _ = SetupKey::parse(text);
        let _ = PairingCode::parse(text);
        let _ = DirectCode::parse(text);
        let _ = read_pairing_code(text.to_owned());
    }
});
