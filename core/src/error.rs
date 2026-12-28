/// Errors are deliberately coarse and never carry key material or message text.
#[derive(Debug, thiserror::Error, uniffi::Error, PartialEq, Eq)]
#[uniffi(flat_error)]
pub enum Error {
    #[error("the handshake failed")]
    Handshake,
    #[error("this desktop is paired with a different phone")]
    UnknownPeer,
    #[error("a frame could not be decrypted")]
    Decrypt,
    #[error("the session is closed; start a new handshake")]
    SessionClosed,
    #[error("the message is not valid")]
    InvalidMessage,
    #[error("the message is too large")]
    TooLarge,
    #[error("the pairing or setup string is not valid")]
    InvalidCode,
    #[error("secure random numbers are not available")]
    Random,
    #[error("the self test failed")]
    SelfTest,
}
