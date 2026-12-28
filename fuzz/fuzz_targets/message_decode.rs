#![no_main]

use libfuzzer_sys::fuzz_target;
use tether_core::Message;

fuzz_target!(|data: &[u8]| {
    if let Ok(Message::AppIcon { png, .. }) = Message::decode(data) {
        let _ = Message::icon_bytes(&png);
    }
});
