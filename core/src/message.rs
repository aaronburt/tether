//! The JSON carried inside encrypted frames, one message per frame.

use serde::{Deserialize, Serialize};

use crate::{Error, MAX_PLAINTEXT, Role};

const MAX_KEY: usize = 512;
const MAX_APP: usize = 256;
const MAX_TITLE: usize = 1024;
const MAX_TEXT: usize = 8192;
const MAX_FEATURES: usize = 16;
const MAX_FEATURE: usize = 32;

/// 16 random bytes, written as 32 lowercase hex digits.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct MessageId(String);

impl MessageId {
    pub fn generate() -> Result<Self, Error> {
        let mut bytes = [0u8; 16];
        getrandom::fill(&mut bytes).map_err(|_| Error::Random)?;
        Ok(Self(bytes.iter().map(|b| format!("{b:02x}")).collect()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    fn is_valid(&self) -> bool {
        self.0.len() == 32
            && self
                .0
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notification {
    /// Android's key for the notification, used to remove it later.
    pub key: String,
    pub app: String,
    pub title: String,
    pub text: String,
    /// Milliseconds since the Unix epoch.
    pub time: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", deny_unknown_fields)]
pub enum Message {
    #[serde(rename = "hello")]
    Hello {
        id: MessageId,
        features: Vec<String>,
    },
    #[serde(rename = "notification.posted")]
    NotificationPosted {
        id: MessageId,
        key: String,
        app: String,
        title: String,
        text: String,
        time: i64,
    },
    #[serde(rename = "notification.removed")]
    NotificationRemoved { id: MessageId, key: String },
    #[serde(rename = "ack")]
    Ack { id: MessageId, of: MessageId },
}

/// Cuts `text` to at most `max` bytes without splitting a character.
fn cut(mut text: String, max: usize) -> String {
    let mut end = text.len().min(max);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
    text
}

impl Message {
    pub fn hello(features: Vec<String>) -> Result<Self, Error> {
        Ok(Self::Hello {
            id: MessageId::generate()?,
            features,
        })
    }

    /// Long fields are cut to fit. A key is never cut, as that would change it.
    pub fn notification_posted(n: Notification) -> Result<Self, Error> {
        Ok(Self::NotificationPosted {
            id: MessageId::generate()?,
            key: n.key,
            app: cut(n.app, MAX_APP),
            title: cut(n.title, MAX_TITLE),
            text: cut(n.text, MAX_TEXT),
            time: n.time,
        })
    }

    pub fn notification_removed(key: String) -> Result<Self, Error> {
        Ok(Self::NotificationRemoved {
            id: MessageId::generate()?,
            key,
        })
    }

    pub fn ack(of: MessageId) -> Result<Self, Error> {
        Ok(Self::Ack {
            id: MessageId::generate()?,
            of,
        })
    }

    pub fn id(&self) -> &MessageId {
        match self {
            Self::Hello { id, .. }
            | Self::NotificationPosted { id, .. }
            | Self::NotificationRemoved { id, .. }
            | Self::Ack { id, .. } => id,
        }
    }

    /// Which side is allowed to send this message.
    pub fn sender(&self) -> Role {
        match self {
            Self::Ack { .. } => Role::Desktop,
            _ => Role::Phone,
        }
    }

    fn validate(&self) -> Result<(), Error> {
        let fits = match self {
            Self::Hello { features, .. } => {
                features.len() <= MAX_FEATURES && features.iter().all(|f| f.len() <= MAX_FEATURE)
            }
            Self::NotificationPosted {
                key,
                app,
                title,
                text,
                ..
            } => {
                key.len() <= MAX_KEY
                    && app.len() <= MAX_APP
                    && title.len() <= MAX_TITLE
                    && text.len() <= MAX_TEXT
            }
            Self::NotificationRemoved { key, .. } => key.len() <= MAX_KEY,
            Self::Ack { of, .. } => of.is_valid(),
        };
        if fits && self.id().is_valid() {
            Ok(())
        } else {
            Err(Error::InvalidMessage)
        }
    }

    pub(crate) fn encode(&self) -> Result<Vec<u8>, Error> {
        self.validate()?;
        let bytes = serde_json::to_vec(self).map_err(|_| Error::InvalidMessage)?;
        if bytes.len() > MAX_PLAINTEXT {
            return Err(Error::TooLarge);
        }
        Ok(bytes)
    }

    pub(crate) fn decode(bytes: &[u8]) -> Result<Self, Error> {
        if bytes.len() > MAX_PLAINTEXT {
            return Err(Error::TooLarge);
        }
        let message: Self = serde_json::from_slice(bytes).map_err(|_| Error::InvalidMessage)?;
        message.validate()?;
        Ok(message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn worst_case_escaping_still_fits_one_frame() {
        // Control characters take six bytes each in JSON.
        let long = "\u{1}".repeat(20_000);
        let message = Message::notification_posted(Notification {
            key: "\u{1}".repeat(MAX_KEY),
            app: long.clone(),
            title: long.clone(),
            text: long,
            time: i64::MIN,
        })
        .unwrap();
        let bytes = message.encode().unwrap();
        assert_eq!(Message::decode(&bytes).unwrap(), message);
    }

    #[test]
    fn long_text_is_cut_on_a_character_boundary() {
        let cut_text = cut("é🙂".repeat(10), 9);
        assert_eq!(cut_text, "é🙂é");
    }

    #[test]
    fn unknown_types_and_fields_are_rejected() {
        let id = "0".repeat(32);
        for bad in [
            format!(r#"{{"type":"sms","id":"{id}"}}"#),
            format!(r#"{{"type":"hello","id":"{id}","features":[],"extra":1}}"#),
            r#"{"type":"hello","id":"short","features":[]}"#.to_string(),
        ] {
            assert_eq!(
                Message::decode(bad.as_bytes()),
                Err(Error::InvalidMessage),
                "{bad}"
            );
        }
    }

    proptest! {
        #[test]
        fn random_bytes_never_panic(bytes in proptest::collection::vec(any::<u8>(), 0..4096)) {
            let _ = Message::decode(&bytes);
        }
    }
}
