#![forbid(unsafe_op_in_unsafe_fn)]

mod error;
mod files;
mod handshake;
mod keys;
mod media;
mod message;
mod pairing;
mod phone;
mod phone_clipboard;
mod phone_files;
mod photo;
mod relay;

pub use error::Error;
pub use files::{
    FILE_CHUNK, FILE_WINDOW, FILES, Incoming, MAX_FILE_BYTES, MAX_FILE_CHUNKS, MAX_FILE_NAME,
    Outgoing, Received, Span, file_name_fits, plain_file_name,
};
pub use handshake::{Initiator, MAX_FRAME, MAX_PLAINTEXT, PendingPeer, Responder, Role, Session};
pub use keys::{ChannelId, KeyPair, PublicKey, Secret};
pub use media::{MAX_MEDIA_COVER, MAX_MEDIA_RATE, MAX_MEDIA_TIME, MEDIA_PLAYER, MediaProgress};
pub use message::{
    CALL_CONTROL, CALLS, CLIPBOARD, COLORS, CallAction, CallEntry, CallKind, CallState,
    ClipboardState, DISMISS, DND, DndState, FileResult, FindState, ICONS, IncomingCall, LOCATION,
    LocationFix, MAX_ANNOUNCED_NAME, MAX_CALLS, MAX_CLIPBOARD_TEXT, MAX_COLORS, MAX_DISMISS,
    MAX_ICON, MAX_KEY_PRESSES, MAX_MEDIA_VOLUME, MAX_NOTIFICATIONS, MAX_REPLY, MAX_SCREEN_CHUNK,
    MAX_SCREEN_CHUNKS, MAX_SCREEN_DIMENSION, MAX_SCREEN_FRAME_BYTES, MAX_SCREEN_SWIPE_MS,
    MAX_SHARED_TEXT, MAX_SOUND_PACKET, MAX_SOUND_PACKETS, MAX_TYPED_TEXT, MEDIA, MEDIA_VOLUME,
    MediaAction, MediaState, MediaVolume, Message, MessageId, NAME_PREFIX, NOTIFICATION_PULL,
    Notification, NotificationRef, PHONE_SOUND, PHONE_STATUS, PhoneNetwork, PhoneStatus,
    PowerState, REPLY, RING, ReplyResult, SCREEN, SCREEN_CONTROL, SCREEN_SOUND, SCREEN_TYPING,
    SCREEN_VIDEO, SHARE_TEXT, ScreenControl, ScreenFrameChunk, ScreenKey, ScreenState,
    ScreenStatus, ScreenVideoChunk, copyable, shareable, typeable,
};
pub use pairing::{PairingCode, SetupKey};
pub use phone::{
    DesktopSummary, LinkState, PhoneChannel, PhoneKeys, Step, generate_phone_keys,
    read_pairing_code,
};
pub use photo::{
    MAX_PHOTO_BYTES, MAX_PHOTO_CHUNKS, MAX_PHOTOS, MAX_THUMBNAIL, PHOTO_CHUNK, PHOTO_WINDOW,
    PHOTOS, Photo,
};
pub use relay::{ClientRequest, Refusal, RelayEvent};

pub const PROTOCOL_VERSION: u8 = 1;

uniffi::setup_scaffolding!();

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
