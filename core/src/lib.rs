//! Keys, handshake, encryption and message formats shared by every Tether app.
//!
//! Nothing here does any networking: callers hand in bytes and send out bytes.

#![forbid(unsafe_op_in_unsafe_fn)]

mod error;
mod handshake;
mod keys;
mod message;
mod pairing;

pub use error::Error;
pub use handshake::{Initiator, MAX_FRAME, MAX_PLAINTEXT, PendingPeer, Responder, Role, Session};
pub use keys::{ChannelId, KeyPair, PublicKey, Secret};
pub use message::{Message, MessageId, Notification};
pub use pairing::{PairingCode, SetupString};

/// Version of the wire protocol. Bound into every handshake.
pub const PROTOCOL_VERSION: u8 = 1;

uniffi::setup_scaffolding!();

/// Runs a whole pairing and one encrypted message in memory.
///
/// The Android check app calls this to prove that the Rust library loads and
/// that its cryptography works on the phone.
#[uniffi::export]
pub fn core_self_test() -> Result<String, Error> {
    let desktop = KeyPair::generate()?;
    let phone = KeyPair::generate()?;
    let psk = Secret::generate()?;
    let channel = ChannelId::generate()?;

    let (initiator, first) = Initiator::start(&phone, desktop.public(), &psk, &channel)?;
    let (pending, reply) = Responder::accept(&desktop, &psk, &channel, None, &first)?;
    let mut phone_session = initiator.finish(&reply)?;

    let hello = Message::hello(vec!["notifications".into()])?;
    let frame = phone_session.send(&hello)?;
    let (_session, seen_phone, received) = pending.confirm(&frame)?;

    if seen_phone != *phone.public() || received != hello {
        return Err(Error::SelfTest);
    }
    Ok(format!(
        "Tether core {}: encrypted round trip OK",
        env!("CARGO_PKG_VERSION")
    ))
}
