#![cfg(windows)]

use tether_core::{ChannelId, PublicKey, Secret};
use tether_link::{Pairing, Vault};

#[test]
fn a_pairing_survives_windows_credential_manager() {
    let vault = Vault::new("Tether automated test");
    vault.forget().unwrap();
    assert_eq!(vault.load().unwrap(), None);

    let mut pairing = Pairing {
        relay: format!("wss://{}.example.com/", "a".repeat(200)),
        relay_key: Some(Secret::generate().unwrap()),
        channel: ChannelId::generate().unwrap(),
        token: Secret::generate().unwrap(),
        private_key: Secret::generate().unwrap(),
        public_key: PublicKey::from_bytes([1; 32]),
        psk: Secret::generate().unwrap(),
        phone: None,
    };
    vault.save(&pairing).unwrap();
    pairing.phone = Some(PublicKey::from_bytes([2; 32]));
    vault.save(&pairing).unwrap();
    assert_eq!(vault.load().unwrap(), Some(pairing));

    vault.forget().unwrap();
    assert_eq!(vault.load().unwrap(), None);
}
