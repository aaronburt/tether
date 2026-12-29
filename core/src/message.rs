use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};

use crate::{Error, MAX_PLAINTEXT, Role};

pub(crate) const MAX_KEY: usize = 512;
const MAX_APP: usize = 256;
const MAX_TITLE: usize = 1024;
const MAX_TEXT: usize = 8192;
const MAX_NUMBER: usize = 64;
const MAX_NAME: usize = 128;
const MAX_FEATURES: usize = 16;
const MAX_FEATURE: usize = 32;
pub const MAX_ICON: usize = 32 * 1024;
pub const MAX_CALLS: usize = 50;
pub const MAX_NOTIFICATIONS: usize = 200;
pub const NOTIFICATION_PULL: &str = "notification-pull";
pub const MAX_COLORS: usize = 3;
const MAX_RGB: u32 = 0x00ff_ffff;
pub const ICONS: &str = "icons";
pub const DISMISS: &str = "dismiss";
pub const MAX_DISMISS: usize = 16;
pub const CALLS: &str = "calls";
pub const COLORS: &str = "colors";
pub const RING: &str = "ring";
pub const LOCATION: &str = "location";
pub const DND: &str = "dnd";
const MAX_LATITUDE_E7: u32 = 900_000_000;
const MAX_LONGITUDE_E7: u32 = 1_800_000_000;
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

fn png_of(encoded: &str) -> Option<Vec<u8>> {
    let bytes = STANDARD.decode(encoded).ok()?;
    (bytes.len() <= MAX_ICON && bytes.starts_with(PNG)).then_some(bytes)
}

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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(deny_unknown_fields)]
pub struct Notification {
    pub key: String,
    pub app: String,
    pub title: String,
    pub text: String,
    pub time: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "snake_case")]
pub enum CallKind {
    Incoming,
    Outgoing,
    Missed,
    Rejected,
    Blocked,
    Voicemail,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct CallEntry {
    pub key: String,
    pub number: String,
    pub name: String,
    pub kind: CallKind,
    pub time: i64,
    pub duration: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(deny_unknown_fields)]
pub struct NotificationRef {
    pub key: String,
    pub time: i64,
}

impl NotificationRef {
    pub fn matches(&self, notification: &Notification) -> bool {
        self.key == notification.key && self.time == notification.time
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(deny_unknown_fields)]
pub struct LocationFix {
    pub latitude_e7: i32,
    pub longitude_e7: i32,
    pub accuracy: u32,
    pub time: i64,
}

impl LocationFix {
    pub fn is_valid(&self) -> bool {
        self.latitude_e7.unsigned_abs() <= MAX_LATITUDE_E7
            && self.longitude_e7.unsigned_abs() <= MAX_LONGITUDE_E7
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct FindState {
    pub ring: bool,
    pub ringing: bool,
    pub location: bool,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct DndState {
    pub available: bool,
    pub on: bool,
    pub can_turn_off: bool,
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
    #[serde(rename = "notification.dismiss")]
    NotificationDismiss {
        id: MessageId,
        items: Vec<NotificationRef>,
    },
    #[serde(rename = "notifications.pull")]
    NotificationsPull { id: MessageId },
    #[serde(rename = "notifications.item")]
    NotificationsItem {
        id: MessageId,
        of: MessageId,
        notification: Notification,
    },
    #[serde(rename = "notifications.complete")]
    NotificationsComplete {
        id: MessageId,
        of: MessageId,
        available: bool,
    },
    #[serde(rename = "ack")]
    Ack { id: MessageId, of: MessageId },
    #[serde(rename = "welcome")]
    Welcome {
        id: MessageId,
        features: Vec<String>,
    },
    #[serde(rename = "app.icon")]
    AppIcon {
        id: MessageId,
        app: String,
        png: String,
    },
    #[serde(rename = "call.logged")]
    CallLogged {
        id: MessageId,
        key: String,
        number: String,
        name: String,
        kind: CallKind,
        time: i64,
        duration: u64,
    },
    #[serde(rename = "phone.colors")]
    PhoneColors { id: MessageId, colors: Vec<u32> },
    #[serde(rename = "phone.ring")]
    PhoneRing { id: MessageId, ring: bool },
    #[serde(rename = "phone.locate")]
    PhoneLocate { id: MessageId },
    #[serde(rename = "phone.location")]
    PhoneLocation {
        id: MessageId,
        of: MessageId,
        fix: Option<LocationFix>,
    },
    #[serde(rename = "phone.find")]
    PhoneFind {
        id: MessageId,
        ring: bool,
        ringing: bool,
        location: bool,
    },
    #[serde(rename = "dnd.set")]
    DndSet { id: MessageId, on: bool },
    #[serde(rename = "dnd.state")]
    DndState {
        id: MessageId,
        available: bool,
        on: bool,
        can_turn_off: bool,
    },
}

fn cut(mut text: String, max: usize) -> String {
    let mut end = text.len().min(max);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
    text
}

impl Notification {
    fn fit(mut self) -> Self {
        self.app = cut(self.app, MAX_APP);
        self.title = cut(self.title, MAX_TITLE);
        self.text = cut(self.text, MAX_TEXT);
        self
    }
}

fn notification_fits(key: &str, app: &str, title: &str, text: &str) -> bool {
    key.len() <= MAX_KEY
        && app.len() <= MAX_APP
        && title.len() <= MAX_TITLE
        && text.len() <= MAX_TEXT
}

impl Message {
    pub fn hello(features: Vec<String>) -> Result<Self, Error> {
        Ok(Self::Hello {
            id: MessageId::generate()?,
            features,
        })
    }

    pub fn notification_posted(notification: Notification) -> Result<Self, Error> {
        let Notification {
            key,
            app,
            title,
            text,
            time,
        } = notification.fit();
        Ok(Self::NotificationPosted {
            id: MessageId::generate()?,
            key,
            app,
            title,
            text,
            time,
        })
    }

    pub fn notifications_pull() -> Result<Self, Error> {
        Ok(Self::NotificationsPull {
            id: MessageId::generate()?,
        })
    }

    pub fn notifications_item(of: MessageId, notification: Notification) -> Result<Self, Error> {
        Ok(Self::NotificationsItem {
            id: MessageId::generate()?,
            of,
            notification: notification.fit(),
        })
    }

    pub fn notifications_complete(of: MessageId, available: bool) -> Result<Self, Error> {
        Ok(Self::NotificationsComplete {
            id: MessageId::generate()?,
            of,
            available,
        })
    }

    pub fn notification_removed(key: String) -> Result<Self, Error> {
        Ok(Self::NotificationRemoved {
            id: MessageId::generate()?,
            key,
        })
    }

    pub fn dismiss(items: Vec<NotificationRef>) -> Result<Self, Error> {
        let message = Self::NotificationDismiss {
            id: MessageId::generate()?,
            items,
        };
        message.validate()?;
        Ok(message)
    }

    pub fn ack(of: MessageId) -> Result<Self, Error> {
        Ok(Self::Ack {
            id: MessageId::generate()?,
            of,
        })
    }

    pub fn welcome(features: Vec<String>) -> Result<Self, Error> {
        Ok(Self::Welcome {
            id: MessageId::generate()?,
            features,
        })
    }

    pub fn app_icon(app: String, png: &[u8]) -> Result<Self, Error> {
        Ok(Self::AppIcon {
            id: MessageId::generate()?,
            app: cut(app, MAX_APP),
            png: STANDARD.encode(png),
        })
    }

    pub fn call_logged(entry: CallEntry) -> Result<Self, Error> {
        Ok(Self::CallLogged {
            id: MessageId::generate()?,
            key: entry.key,
            number: cut(entry.number, MAX_NUMBER),
            name: cut(entry.name, MAX_NAME),
            kind: entry.kind,
            time: entry.time,
            duration: entry.duration,
        })
    }

    pub fn phone_colors(colors: Vec<u32>) -> Result<Self, Error> {
        Ok(Self::PhoneColors {
            id: MessageId::generate()?,
            colors,
        })
    }

    pub fn phone_ring(ring: bool) -> Result<Self, Error> {
        Ok(Self::PhoneRing {
            id: MessageId::generate()?,
            ring,
        })
    }

    pub fn phone_locate() -> Result<Self, Error> {
        Ok(Self::PhoneLocate {
            id: MessageId::generate()?,
        })
    }

    pub fn phone_location(of: MessageId, fix: Option<LocationFix>) -> Result<Self, Error> {
        Ok(Self::PhoneLocation {
            id: MessageId::generate()?,
            of,
            fix,
        })
    }

    pub fn phone_find(state: FindState) -> Result<Self, Error> {
        Ok(Self::PhoneFind {
            id: MessageId::generate()?,
            ring: state.ring,
            ringing: state.ringing,
            location: state.location,
        })
    }

    pub fn dnd_set(on: bool) -> Result<Self, Error> {
        Ok(Self::DndSet {
            id: MessageId::generate()?,
            on,
        })
    }

    pub fn dnd_state(state: DndState) -> Result<Self, Error> {
        Ok(Self::DndState {
            id: MessageId::generate()?,
            available: state.available,
            on: state.on,
            can_turn_off: state.can_turn_off,
        })
    }

    pub fn icon_bytes(png: &str) -> Option<Vec<u8>> {
        png_of(png)
    }

    pub(crate) fn app_name(app: String) -> String {
        cut(app, MAX_APP)
    }

    pub fn id(&self) -> &MessageId {
        match self {
            Self::Hello { id, .. }
            | Self::NotificationPosted { id, .. }
            | Self::NotificationRemoved { id, .. }
            | Self::NotificationDismiss { id, .. }
            | Self::NotificationsPull { id, .. }
            | Self::NotificationsItem { id, .. }
            | Self::NotificationsComplete { id, .. }
            | Self::Ack { id, .. }
            | Self::Welcome { id, .. }
            | Self::AppIcon { id, .. }
            | Self::CallLogged { id, .. }
            | Self::PhoneColors { id, .. }
            | Self::PhoneRing { id, .. }
            | Self::PhoneLocate { id, .. }
            | Self::PhoneLocation { id, .. }
            | Self::PhoneFind { id, .. }
            | Self::DndSet { id, .. }
            | Self::DndState { id, .. } => id,
        }
    }

    pub fn sender(&self) -> Role {
        match self {
            Self::Ack { .. }
            | Self::Welcome { .. }
            | Self::NotificationDismiss { .. }
            | Self::NotificationsPull { .. }
            | Self::PhoneRing { .. }
            | Self::PhoneLocate { .. }
            | Self::DndSet { .. } => Role::Desktop,
            _ => Role::Phone,
        }
    }

    fn validate(&self) -> Result<(), Error> {
        let fits = match self {
            Self::Hello { features, .. } | Self::Welcome { features, .. } => {
                features.len() <= MAX_FEATURES && features.iter().all(|f| f.len() <= MAX_FEATURE)
            }
            Self::NotificationPosted {
                key,
                app,
                title,
                text,
                ..
            } => notification_fits(key, app, title, text),
            Self::NotificationsPull { .. } => true,
            Self::NotificationsItem {
                of, notification, ..
            } => {
                let Notification {
                    key,
                    app,
                    title,
                    text,
                    ..
                } = notification;
                of.is_valid() && notification_fits(key, app, title, text)
            }
            Self::NotificationsComplete { of, .. } => of.is_valid(),
            Self::NotificationRemoved { key, .. } => key.len() <= MAX_KEY,
            Self::NotificationDismiss { items, .. } => {
                (1..=MAX_DISMISS).contains(&items.len())
                    && items
                        .iter()
                        .all(|item| !item.key.is_empty() && item.key.len() <= MAX_KEY)
            }
            Self::Ack { of, .. } => of.is_valid(),
            Self::AppIcon { app, png, .. } => app.len() <= MAX_APP && png_of(png).is_some(),
            Self::CallLogged {
                key, number, name, ..
            } => key.len() <= MAX_KEY && number.len() <= MAX_NUMBER && name.len() <= MAX_NAME,
            Self::PhoneColors { colors, .. } => {
                colors.len() <= MAX_COLORS && colors.iter().all(|color| *color <= MAX_RGB)
            }
            Self::PhoneRing { .. }
            | Self::PhoneLocate { .. }
            | Self::PhoneFind { .. }
            | Self::DndSet { .. }
            | Self::DndState { .. } => true,
            Self::PhoneLocation { of, fix, .. } => {
                of.is_valid() && fix.is_none_or(|fix| fix.is_valid())
            }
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

    pub fn decode(bytes: &[u8]) -> Result<Self, Error> {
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
    fn dismissal_batches_are_bounded_and_fit_one_frame() {
        let item = NotificationRef {
            key: "\0".repeat(MAX_KEY),
            time: i64::MIN,
        };
        assert!(Message::dismiss(vec![]).is_err());
        assert!(Message::dismiss(vec![item.clone(); MAX_DISMISS + 1]).is_err());
        assert!(
            Message::dismiss(vec![NotificationRef {
                key: "x".repeat(MAX_KEY + 1),
                time: 0
            }])
            .is_err()
        );
        let batch = Message::dismiss(vec![item; MAX_DISMISS]).unwrap();
        assert_eq!(Message::decode(&batch.encode().unwrap()).unwrap(), batch);
    }

    #[test]
    fn a_snapshot_item_fits_even_with_worst_case_escaping() {
        let pull = Message::notifications_pull().unwrap();
        let notification = Notification {
            key: "\u{1}".repeat(MAX_KEY),
            app: "\u{1}".repeat(MAX_APP),
            title: "\u{1}".repeat(MAX_TITLE),
            text: "\u{1}".repeat(MAX_TEXT),
            time: i64::MIN,
        };
        let item = Message::notifications_item(pull.id().clone(), notification).unwrap();
        assert_eq!(Message::decode(&item.encode().unwrap()).unwrap(), item);
        let invalid = br#"{ "type": "notifications.complete", "id": "0123456789abcdef0123456789abcdef", "of": "invalid", "available": true }"#;
        assert_eq!(Message::decode(invalid), Err(Error::InvalidMessage));
    }

    #[test]
    fn worst_case_escaping_still_fits_one_frame() {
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

    #[test]
    fn call_logged_worst_case_escaping_still_fits_one_frame() {
        let long = "\u{1}".repeat(2_000);
        let message = Message::call_logged(CallEntry {
            key: "\u{1}".repeat(MAX_KEY),
            number: long.clone(),
            name: long,
            kind: CallKind::Voicemail,
            time: i64::MIN,
            duration: u64::MAX,
        })
        .unwrap();
        let bytes = message.encode().unwrap();
        assert_eq!(Message::decode(&bytes).unwrap(), message);
    }

    #[test]
    fn call_logged_round_trips_every_kind_and_rejects_bad_input() {
        for (kind, wire) in [
            (CallKind::Incoming, "incoming"),
            (CallKind::Outgoing, "outgoing"),
            (CallKind::Missed, "missed"),
            (CallKind::Rejected, "rejected"),
            (CallKind::Blocked, "blocked"),
            (CallKind::Voicemail, "voicemail"),
            (CallKind::Other, "other"),
        ] {
            let message = Message::call_logged(CallEntry {
                key: "1".into(),
                number: "555-0199".into(),
                name: "Example Caller".into(),
                kind,
                time: 1_700_000_000_000,
                duration: 42,
            })
            .unwrap();
            let bytes = message.encode().unwrap();
            let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(json["type"], "call.logged");
            assert_eq!(json["kind"], wire);
            assert_eq!(Message::decode(&bytes).unwrap(), message);
        }

        let id = "0".repeat(32);
        let over_key = "k".repeat(MAX_KEY + 1);
        let over_number = "5".repeat(MAX_NUMBER + 1);
        let over_name = "a".repeat(MAX_NAME + 1);
        for bad in [
            format!(
                r#"{{"type":"call.logged","id":"{id}","key":"1","number":"555-0199","name":"","kind":"unknown","time":0,"duration":0}}"#
            ),
            format!(
                r#"{{"type":"call.logged","id":"{id}","key":"1","number":"555-0199","name":"","kind":"missed","time":0,"duration":0,"extra":1}}"#
            ),
            format!(
                r#"{{"type":"call.logged","id":"{id}","key":"{over_key}","number":"555-0199","name":"","kind":"missed","time":0,"duration":0}}"#
            ),
            format!(
                r#"{{"type":"call.logged","id":"{id}","key":"1","number":"{over_number}","name":"","kind":"missed","time":0,"duration":0}}"#
            ),
            format!(
                r#"{{"type":"call.logged","id":"{id}","key":"1","number":"555-0199","name":"{over_name}","kind":"missed","time":0,"duration":0}}"#
            ),
        ] {
            assert_eq!(
                Message::decode(bad.as_bytes()),
                Err(Error::InvalidMessage),
                "{bad}"
            );
        }
    }

    #[test]
    fn phone_colors_round_trip_and_reject_bad_input() {
        for colors in [vec![], vec![0], vec![0x00ff_ffff, 0x0012_3456, 1]] {
            let message = Message::phone_colors(colors).unwrap();
            let bytes = message.encode().unwrap();
            let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(json["type"], "phone.colors");
            assert_eq!(message.sender(), Role::Phone);
            assert_eq!(Message::decode(&bytes).unwrap(), message);
        }

        let id = "0".repeat(32);
        for bad in [
            r#""colors":[1,2,3,4]"#,
            r#""colors":[16777216]"#,
            r#""colors":[-1]"#,
            r##""colors":["#ffffff"]"##,
            r#""colors":[1],"extra":1"#,
        ] {
            let json = format!(r#"{{"type":"phone.colors","id":"{id}",{bad}}}"#);
            assert_eq!(
                Message::decode(json.as_bytes()),
                Err(Error::InvalidMessage),
                "{bad}"
            );
        }
    }

    #[test]
    fn find_messages_round_trip_with_the_right_sender() {
        let fix = LocationFix {
            latitude_e7: -900_000_000,
            longitude_e7: 1_800_000_000,
            accuracy: u32::MAX,
            time: i64::MIN,
        };
        let locate = Message::phone_locate().unwrap();
        let state = FindState {
            ring: true,
            ringing: false,
            location: true,
        };
        for (message, wire, sender) in [
            (
                Message::phone_ring(true).unwrap(),
                "phone.ring",
                Role::Desktop,
            ),
            (locate.clone(), "phone.locate", Role::Desktop),
            (
                Message::phone_location(locate.id().clone(), Some(fix)).unwrap(),
                "phone.location",
                Role::Phone,
            ),
            (
                Message::phone_location(locate.id().clone(), None).unwrap(),
                "phone.location",
                Role::Phone,
            ),
            (
                Message::phone_find(state).unwrap(),
                "phone.find",
                Role::Phone,
            ),
        ] {
            let bytes = message.encode().unwrap();
            let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(json["type"], wire);
            assert_eq!(message.sender(), sender);
            assert_eq!(Message::decode(&bytes).unwrap(), message);
        }
    }

    #[test]
    fn find_messages_reject_bad_input() {
        let id = "0".repeat(32);
        let location = |fix: &str| {
            format!(r#"{{"type":"phone.location","id":"{id}","of":"{id}","fix":{fix}}}"#)
        };
        for bad in [
            location(r#"{"latitude_e7":900000001,"longitude_e7":0,"accuracy":1,"time":0}"#),
            location(r#"{"latitude_e7":0,"longitude_e7":-1800000001,"accuracy":1,"time":0}"#),
            location(r#"{"latitude_e7":-2147483648,"longitude_e7":0,"accuracy":1,"time":0}"#),
            location(r#"{"latitude_e7":51.5,"longitude_e7":0,"accuracy":1,"time":0}"#),
            location(r#"{"latitude_e7":0,"longitude_e7":0,"accuracy":-1,"time":0}"#),
            location(r#"{"latitude_e7":0,"longitude_e7":0,"accuracy":1,"time":0,"extra":1}"#),
            format!(r#"{{"type":"phone.location","id":"{id}","of":"short","fix":null}}"#),
            format!(r#"{{"type":"phone.ring","id":"{id}"}}"#),
            format!(r#"{{"type":"phone.ring","id":"{id}","ring":1}}"#),
            format!(r#"{{"type":"phone.locate","id":"{id}","extra":1}}"#),
            format!(r#"{{"type":"phone.find","id":"{id}","ring":true,"location":true}}"#),
        ] {
            assert_eq!(
                Message::decode(bad.as_bytes()),
                Err(Error::InvalidMessage),
                "{bad}"
            );
        }
    }

    #[test]
    fn dnd_messages_round_trip_with_the_right_sender() {
        for (message, wire, sender) in [
            (Message::dnd_set(true).unwrap(), "dnd.set", Role::Desktop),
            (Message::dnd_set(false).unwrap(), "dnd.set", Role::Desktop),
            (
                Message::dnd_state(DndState {
                    available: true,
                    on: true,
                    can_turn_off: false,
                })
                .unwrap(),
                "dnd.state",
                Role::Phone,
            ),
            (
                Message::dnd_state(DndState::default()).unwrap(),
                "dnd.state",
                Role::Phone,
            ),
        ] {
            let bytes = message.encode().unwrap();
            let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(json["type"], wire);
            assert_eq!(message.sender(), sender);
            assert_eq!(Message::decode(&bytes).unwrap(), message);
        }
    }

    #[test]
    fn dnd_messages_reject_bad_input() {
        let id = "0".repeat(32);
        for bad in [
            format!(r#"{{"type":"dnd.set","id":"{id}"}}"#),
            format!(r#"{{"type":"dnd.set","id":"{id}","on":1}}"#),
            format!(r#"{{"type":"dnd.set","id":"{id}","on":true,"extra":1}}"#),
            r#"{"type":"dnd.set","id":"short","on":true}"#.to_string(),
            format!(r#"{{"type":"dnd.state","id":"{id}","available":true,"on":false}}"#),
            format!(
                r#"{{"type":"dnd.state","id":"{id}","available":true,"on":true,"can_turn_off":"yes"}}"#
            ),
            format!(
                r#"{{"type":"dnd.state","id":"{id}","available":true,"on":true,"can_turn_off":true,"extra":1}}"#
            ),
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
