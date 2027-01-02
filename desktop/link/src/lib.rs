mod clipboard;
mod desktop;
mod direct;
mod files;
mod pairing;
mod phone;
mod photos;
mod screen;
mod socket;
#[cfg(windows)]
mod vault;
mod video;

pub use clipboard::{ClipboardCommand, ClipboardUpdate};
pub use desktop::{
    Extras, FindCommand, ReplyCommand, Status, Timing, Update, run, run_direct, run_service,
    run_with_extras, run_with_notification_refresh,
};
pub use direct::DirectPairing;
pub use files::{FileAccess, FileCommand, FileUpdate, safe_file_name};
pub use pairing::Pairing;
pub use phone::TestPhone;
pub use photos::{PhotoCommand, PhotoUpdate};
pub use screen::{FRAME_EXPIRY, ScreenCommand, ScreenFrame};
#[cfg(windows)]
pub use vault::Vault;
pub use video::{REFRESH_AFTER, ScreenVideo};

use tether_core::Refusal;

#[derive(Debug, thiserror::Error)]
pub enum LinkError {
    #[error("could not reach the relay: {0}")]
    Network(String),
    #[error("the relay refused: {}", describe(.0))]
    Refused(Refusal),
    #[error("{0}")]
    Core(#[from] tether_core::Error),
    #[error("the relay or the other device broke the protocol")]
    Protocol,
}

pub fn describe(reason: &Refusal) -> &'static str {
    match reason {
        Refusal::BadRequest => "the request was not understood",
        Refusal::Version => "the relay runs a different version of Tether",
        Refusal::Refused => "the key or token was not accepted",
        Refusal::Replaced => "another copy connected in this one's place",
        Refusal::RateLimited => "too many messages were sent at once",
        Refusal::TooSlow => "this connection fell too far behind",
        Refusal::Full => "the relay is full",
    }
}
