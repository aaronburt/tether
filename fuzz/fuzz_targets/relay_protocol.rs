#![no_main]

use std::sync::OnceLock;

use libfuzzer_sys::fuzz_target;
use tether_core::{
    ChannelId, ClientRequest, PairingCode, PhoneChannel, PublicKey, RelayEvent, Secret,
};

fn pairing_code() -> &'static str {
    static CODE: OnceLock<String> = OnceLock::new();
    CODE.get_or_init(|| {
        PairingCode {
            relay: "wss://relay.example.com".into(),
            channel: ChannelId::from_bytes([1; 16]),
            token: Secret::from_bytes([2; 32]),
            desktop_key: PublicKey::from_bytes([3; 32]),
            psk: Secret::from_bytes([4; 32]),
        }
        .encode()
    })
}

fuzz_target!(|data: &[u8]| {
    let _ = serde_json::from_slice::<ClientRequest>(data);
    let _ = serde_json::from_slice::<RelayEvent>(data);

    let Ok(phone) = PhoneChannel::new(pairing_code().to_string(), vec![5; 32], vec![6; 32]) else {
        return;
    };
    if let Ok(text) = std::str::from_utf8(data) {
        let _ = phone.received_text(text.to_string());
    }
    let _ = phone.received_frame(data.to_vec());
    let _ = phone.received_text(r#"{"type":"joined","peer_present":true}"#.to_string());
    let _ = phone.received_frame(data.to_vec());
});
