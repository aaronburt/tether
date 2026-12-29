#![no_main]

use libfuzzer_sys::fuzz_target;
use tether_core::{AgentCode, PairingCode, SetupString};

fuzz_target!(|data: &[u8]| {
    if let Ok(text) = std::str::from_utf8(data) {
        let _ = SetupString::parse(text);
        let _ = PairingCode::parse(text);
        let _ = AgentCode::parse(text);
    }
});
