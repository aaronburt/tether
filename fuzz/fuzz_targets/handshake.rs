#![no_main]

use std::sync::OnceLock;

use libfuzzer_sys::fuzz_target;
use tether_core::{ChannelId, Initiator, KeyPair, PublicKey, Responder, Secret};

struct Fixture {
    desktop: KeyPair,
    phone: KeyPair,
    other_phone: PublicKey,
    psk: Secret,
    channel: ChannelId,
}

fn fixture() -> &'static Fixture {
    static FIXTURE: OnceLock<Fixture> = OnceLock::new();
    FIXTURE.get_or_init(|| Fixture {
        desktop: KeyPair::generate().expect("desktop keypair"),
        phone: KeyPair::generate().expect("phone keypair"),
        other_phone: PublicKey::from_bytes([7; 32]),
        psk: Secret::from_bytes([5; 32]),
        channel: ChannelId::from_bytes([6; 16]),
    })
}

fuzz_target!(|data: &[u8]| {
    let f = fixture();
    let Some((&mode, rest)) = data.split_first() else {
        let _ = Responder::accept(&f.desktop, &f.psk, &f.channel, None, data);
        return;
    };

    match mode % 3 {
        0 => {
            let (first, second) = rest.split_at(rest.len() / 2);
            if let Ok((pending, _)) = Responder::accept(&f.desktop, &f.psk, &f.channel, None, first)
            {
                let _ = pending.confirm(second);
            }
            if let Ok((pending, _)) =
                Responder::accept(&f.desktop, &f.psk, &f.channel, Some(&f.other_phone), first)
            {
                let _ = pending.confirm(second);
            }
            if let Ok((initiator, _)) =
                Initiator::start(&f.phone, f.desktop.public(), &f.psk, &f.channel)
            {
                let _ = initiator.finish(first);
            }
        }
        1 => {
            let Ok((_, first)) = Initiator::start(&f.phone, f.desktop.public(), &f.psk, &f.channel)
            else {
                return;
            };
            if let Ok((pending, _)) = Responder::accept(
                &f.desktop,
                &f.psk,
                &f.channel,
                Some(f.phone.public()),
                &first,
            ) {
                let _ = pending.confirm(rest);
            }
        }
        _ => {
            let Ok((initiator, first)) =
                Initiator::start(&f.phone, f.desktop.public(), &f.psk, &f.channel)
            else {
                return;
            };
            if Responder::accept(&f.desktop, &f.psk, &f.channel, None, &first).is_ok() {
                let _ = initiator.finish(rest);
            }
        }
    }
});
