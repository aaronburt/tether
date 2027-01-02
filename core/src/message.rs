use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};

use crate::{
    Error, FILE_CHUNK, FILE_WINDOW, MAX_FILE_BYTES, MAX_FILE_CHUNKS, MAX_MEDIA_COVER,
    MAX_MEDIA_TIME, MAX_PHOTO_CHUNKS, MAX_PLAINTEXT, MAX_THUMBNAIL, MediaProgress, PHOTO_CHUNK,
    PHOTO_WINDOW, Photo, Role, file_name_fits,
};

pub(crate) const MAX_KEY: usize = 512;
const MAX_APP: usize = 256;
const MAX_TITLE: usize = 1024;
const MAX_TEXT: usize = 8192;
const MAX_NUMBER: usize = 64;
const MAX_NAME: usize = 128;
pub const MAX_FEATURES: usize = 16;
const MAX_FEATURE: usize = 32;
pub const MAX_ICON: usize = 32 * 1024;
pub const MAX_CALLS: usize = 50;
pub const MAX_NOTIFICATIONS: usize = 200;
pub const NOTIFICATION_PULL: &str = "notification-pull";
pub const MAX_COLORS: usize = 3;
const MAX_RGB: u32 = 0x00ff_ffff;
pub const ICONS: &str = "icons";
pub const DISMISS: &str = "dismiss";
pub const REPLY: &str = "reply";
pub const MAX_REPLY: usize = 4096;
pub const MAX_DISMISS: usize = 16;
pub const SHARE_TEXT: &str = "share-text";
pub const MAX_SHARED_TEXT: usize = 8192;
pub const CALLS: &str = "calls";
pub const COLORS: &str = "colors";
pub const PHONE_STATUS: &str = "phone-status";
pub const RING: &str = "ring";
pub const LOCATION: &str = "location";
pub const MEDIA: &str = "media";
pub const MEDIA_VOLUME: &str = "media-volume";
pub const MAX_MEDIA_VOLUME: u32 = 1_000;
pub const DND: &str = "dnd";
pub const CALL_CONTROL: &str = "call-control";
pub const SCREEN: &str = "screen";
pub const NAME_PREFIX: &str = "name:";
pub const MAX_ANNOUNCED_NAME: usize = MAX_FEATURE - NAME_PREFIX.len();
pub const SCREEN_CONTROL: &str = "screen-control";
pub const SCREEN_TYPING: &str = "screen-typing";
pub const MAX_TYPED_TEXT: usize = 4096;
pub const MAX_KEY_PRESSES: u8 = 32;
pub const SCREEN_VIDEO: &str = "screen-video";
pub const SCREEN_SOUND: &str = "screen-sound";
pub const PHONE_SOUND: &str = "phone-sound";
pub const MAX_SOUND_PACKET: usize = 1536;
pub const MAX_SOUND_PACKETS: usize = 4;
pub const CLIPBOARD: &str = "clipboard";
pub const MAX_CLIPBOARD_TEXT: usize = 45 * 1024;
pub const MAX_SCREEN_CHUNK: usize = 45 * 1024;
pub const MAX_SCREEN_CHUNKS: u16 = 8;
pub const MAX_SCREEN_FRAME_BYTES: usize = MAX_SCREEN_CHUNK * MAX_SCREEN_CHUNKS as usize;
pub const MAX_SCREEN_DIMENSION: u16 = 4096;
pub const MAX_SCREEN_SWIPE_MS: u32 = 2000;
const MAX_LATITUDE_E7: u32 = 900_000_000;
const MAX_LONGITUDE_E7: u32 = 1_800_000_000;
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
pub(crate) const JPEG_SOI: &[u8] = b"\xff\xd8";
const VIDEO_STARTS: [&[u8]; 2] = [b"\x00\x00\x00\x01", b"\x00\x00\x01"];

fn png_of(encoded: &str) -> Option<Vec<u8>> {
    let bytes = STANDARD.decode(encoded).ok()?;
    (bytes.len() <= MAX_ICON && bytes.starts_with(PNG)).then_some(bytes)
}

fn screen_bytes_of(encoded: &str) -> Option<Vec<u8>> {
    let bytes = STANDARD.decode(encoded).ok()?;
    (!bytes.is_empty() && bytes.len() <= MAX_SCREEN_CHUNK).then_some(bytes)
}

fn screen_chunk_of(encoded: &str, chunk: u16) -> Option<Vec<u8>> {
    screen_bytes_of(encoded).filter(|bytes| chunk != 0 || bytes.starts_with(JPEG_SOI))
}

fn video_chunk_of(encoded: &str, chunk: u16) -> Option<Vec<u8>> {
    screen_bytes_of(encoded).filter(|bytes| chunk != 0 || starts_video(bytes))
}

pub(crate) fn starts_video(bytes: &[u8]) -> bool {
    VIDEO_STARTS.iter().any(|start| bytes.starts_with(start))
}

fn sound_packet_of(encoded: &str) -> Option<Vec<u8>> {
    let bytes = STANDARD.decode(encoded).ok()?;
    (!bytes.is_empty() && bytes.len() <= MAX_SOUND_PACKET).then_some(bytes)
}

fn screen_part_fits(chunk: u16, total: u16, width: u16, height: u16) -> bool {
    (1..=MAX_SCREEN_CHUNKS).contains(&total)
        && chunk < total
        && (2..=MAX_SCREEN_DIMENSION).contains(&width)
        && (2..=MAX_SCREEN_DIMENSION).contains(&height)
}

pub(crate) fn is_cover(bytes: &[u8]) -> bool {
    bytes.len() <= MAX_MEDIA_COVER && bytes.starts_with(JPEG_SOI)
}

fn cover_of(encoded: &str) -> Option<Vec<u8>> {
    STANDARD.decode(encoded).ok().filter(|data| is_cover(data))
}

fn thumbnail_of(encoded: &str) -> Option<Vec<u8>> {
    let bytes = STANDARD.decode(encoded).ok()?;
    (bytes.len() <= MAX_THUMBNAIL && bytes.starts_with(JPEG_SOI)).then_some(bytes)
}

fn photo_chunk_of(encoded: &str) -> Option<Vec<u8>> {
    let bytes = STANDARD.decode(encoded).ok()?;
    (!bytes.is_empty() && bytes.len() <= PHOTO_CHUNK).then_some(bytes)
}

fn file_chunk_of(encoded: &str) -> Option<Vec<u8>> {
    let bytes = STANDARD.decode(encoded).ok()?;
    (!bytes.is_empty() && bytes.len() <= FILE_CHUNK).then_some(bytes)
}

fn clipboard_text_of(encoded: &str) -> Option<String> {
    let text = String::from_utf8(STANDARD.decode(encoded).ok()?).ok()?;
    copyable(&text).then_some(text)
}

fn is_sha256(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn unit_coord(value: f64) -> bool {
    value.is_finite() && (0.0..=1.0).contains(&value)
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "snake_case")]
pub enum ReplyResult {
    Sent,
    Gone,
    Off,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "snake_case")]
pub enum FileResult {
    Saved,
    Off,
    NoSpace,
    Failed,
    Cancelled,
}

fn key_fits(key: &str) -> bool {
    !key.is_empty() && key.len() <= MAX_KEY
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "snake_case")]
pub enum PhoneNetwork {
    Wifi,
    Mobile,
    Ethernet,
    Vpn,
    Other,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "snake_case")]
pub enum PowerState {
    Charging,
    Full,
    OnBattery,
    NotCharging,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(deny_unknown_fields)]
pub struct PhoneStatus {
    pub name: String,
    pub battery: Option<u8>,
    pub power: PowerState,
    pub network: PhoneNetwork,
}

impl PhoneStatus {
    pub(crate) fn fit(mut self) -> Self {
        self.name.retain(|c| !c.is_control());
        self.name = cut(self.name.trim().to_owned(), MAX_NAME);
        if self.name.is_empty() {
            self.name = "Android phone".into();
        }
        self
    }

    pub(crate) fn is_valid(&self) -> bool {
        !self.name.trim().is_empty()
            && self.name.len() <= MAX_NAME
            && !self.name.chars().any(char::is_control)
            && self.battery.is_none_or(|level| level <= 100)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "snake_case")]
pub enum MediaAction {
    Play,
    Pause,
    Previous,
    Next,
    VolumeDown,
    VolumeUp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(deny_unknown_fields)]
pub struct MediaState {
    pub session: u32,
    pub title: String,
    pub artist: String,
    pub app: String,
    pub artwork: Option<String>,
    pub playing: bool,
    pub actions: Vec<MediaAction>,
}

impl MediaState {
    pub fn permits(&self, session: u32, action: MediaAction) -> bool {
        self.session == session && self.actions.contains(&action)
    }

    pub fn same_track(&self, other: &Self) -> bool {
        self.session == other.session
            && self.title == other.title
            && self.artist == other.artist
            && self.artwork == other.artwork
    }

    pub(crate) fn fit(mut self) -> Self {
        self.title = cut(self.title, MAX_TITLE);
        self.artist = cut(self.artist, MAX_TITLE);
        self.app = cut(self.app, MAX_APP);
        self.artwork = self.artwork.filter(|data| png_of(data).is_some());
        self
    }

    pub(crate) fn is_valid(&self) -> bool {
        self.session != 0
            && !self.app.trim().is_empty()
            && self.app.len() <= MAX_APP
            && self.title.len() <= MAX_TITLE
            && self.artist.len() <= MAX_TITLE
            && self
                .artwork
                .as_deref()
                .is_none_or(|data| png_of(data).is_some())
            && self.actions.len() <= 6
            && self
                .actions
                .iter()
                .enumerate()
                .all(|(i, action)| !self.actions[..i].contains(action))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(deny_unknown_fields)]
pub struct MediaVolume {
    pub session: u32,
    pub level: u32,
    pub max: u32,
}

impl MediaVolume {
    pub fn permits(&self, session: u32, level: u32) -> bool {
        self.session == session && level <= self.max
    }

    pub(crate) fn is_valid(&self) -> bool {
        self.session != 0 && (1..=MAX_MEDIA_VOLUME).contains(&self.max) && self.level <= self.max
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct DndState {
    pub available: bool,
    pub on: bool,
    pub can_turn_off: bool,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct ClipboardState {
    pub send: bool,
    pub receive: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "snake_case")]
pub enum CallAction {
    Decline,
    Silence,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(deny_unknown_fields)]
pub struct IncomingCall {
    pub call: u32,
    pub number: String,
    pub name: String,
    pub can_decline: bool,
    pub can_silence: bool,
    pub silenced: bool,
}

impl IncomingCall {
    pub fn permits(&self, call: u32, action: CallAction) -> bool {
        self.call == call
            && match action {
                CallAction::Decline => self.can_decline,
                CallAction::Silence => self.can_silence && !self.silenced,
            }
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(deny_unknown_fields)]
pub struct CallState {
    pub available: bool,
    pub incoming: Option<IncomingCall>,
}

impl CallState {
    pub fn permits(&self, call: u32, action: CallAction) -> bool {
        self.available
            && self
                .incoming
                .as_ref()
                .is_some_and(|incoming| incoming.permits(call, action))
    }

    pub(crate) fn fit(mut self) -> Self {
        self.incoming = self
            .incoming
            .filter(|_| self.available)
            .map(|mut incoming| {
                incoming.number = cut(incoming.number, MAX_NUMBER);
                incoming.name = cut(incoming.name, MAX_NAME);
                incoming
            });
        self
    }

    pub(crate) fn is_valid(&self) -> bool {
        self.incoming.as_ref().is_none_or(|incoming| {
            self.available
                && incoming.call != 0
                && incoming.number.len() <= MAX_NUMBER
                && incoming.name.len() <= MAX_NAME
        })
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "snake_case")]
pub enum ScreenStatus {
    #[default]
    Idle,
    WaitingApproval,
    Live,
    Denied,
    Unavailable,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct ScreenState {
    pub allowed: bool,
    pub status: ScreenStatus,
    pub can_control: bool,
    pub width: u16,
    pub height: u16,
}

impl ScreenState {
    pub fn is_valid(&self) -> bool {
        if self.status == ScreenStatus::Live {
            self.allowed
                && (2..=MAX_SCREEN_DIMENSION).contains(&self.width)
                && (2..=MAX_SCREEN_DIMENSION).contains(&self.height)
        } else {
            !self.can_control && self.width == 0 && self.height == 0
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "snake_case")]
pub enum ScreenKey {
    Enter,
    Backspace,
    Delete,
    Tab,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    SelectAll,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Enum)]
#[serde(
    tag = "action",
    rename_all = "snake_case",
    try_from = "ScreenControlFields"
)]
pub enum ScreenControl {
    Tap {
        x: f64,
        y: f64,
    },
    Swipe {
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        duration_ms: u32,
    },
    Back,
    Home,
    Recents,
    Text {
        text: String,
    },
    Key {
        key: ScreenKey,
        count: u8,
    },
}

#[derive(Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct ScreenControlFields {
    action: String,
    x: Option<f64>,
    y: Option<f64>,
    x1: Option<f64>,
    y1: Option<f64>,
    x2: Option<f64>,
    y2: Option<f64>,
    duration_ms: Option<u32>,
    text: Option<String>,
    key: Option<ScreenKey>,
    count: Option<u8>,
}

impl ScreenControlFields {
    fn read(&mut self) -> Option<ScreenControl> {
        Some(match self.action.as_str() {
            "tap" => ScreenControl::Tap {
                x: self.x.take()?,
                y: self.y.take()?,
            },
            "swipe" => ScreenControl::Swipe {
                x1: self.x1.take()?,
                y1: self.y1.take()?,
                x2: self.x2.take()?,
                y2: self.y2.take()?,
                duration_ms: self.duration_ms.take()?,
            },
            "back" => ScreenControl::Back,
            "home" => ScreenControl::Home,
            "recents" => ScreenControl::Recents,
            "text" => ScreenControl::Text {
                text: self.text.take()?,
            },
            "key" => ScreenControl::Key {
                key: self.key.take()?,
                count: self.count.take()?,
            },
            _ => return None,
        })
    }
}

impl TryFrom<ScreenControlFields> for ScreenControl {
    type Error = &'static str;

    fn try_from(mut fields: ScreenControlFields) -> Result<Self, Self::Error> {
        let control = fields.read();
        fields.action.clear();
        let unused = ScreenControlFields::default();
        control
            .filter(|_| fields == unused)
            .ok_or("invalid screen control")
    }
}

pub fn typeable(c: char) -> bool {
    matches!(c, '\n' | '\t') || !c.is_control()
}

impl ScreenControl {
    pub fn types(&self) -> bool {
        matches!(self, Self::Text { .. } | Self::Key { .. })
    }

    pub fn is_valid(&self) -> bool {
        match self {
            Self::Tap { x, y } => unit_coord(*x) && unit_coord(*y),
            Self::Swipe {
                x1,
                y1,
                x2,
                y2,
                duration_ms,
            } => {
                unit_coord(*x1)
                    && unit_coord(*y1)
                    && unit_coord(*x2)
                    && unit_coord(*y2)
                    && (1..=MAX_SCREEN_SWIPE_MS).contains(duration_ms)
            }
            Self::Back | Self::Home | Self::Recents => true,
            Self::Text { text } => {
                (1..=MAX_TYPED_TEXT).contains(&text.len()) && text.chars().all(typeable)
            }
            Self::Key { count, .. } => (1..=MAX_KEY_PRESSES).contains(count),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ScreenFrameChunk {
    pub frame_id: u32,
    pub chunk: u16,
    pub total: u16,
    pub width: u16,
    pub height: u16,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenVideoChunk {
    pub frame_id: u32,
    pub chunk: u16,
    pub total: u16,
    pub width: u16,
    pub height: u16,
    pub key: bool,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
    #[serde(rename = "notification.replyable")]
    NotificationReplyable {
        id: MessageId,
        key: String,
        time: i64,
        replyable: bool,
    },
    #[serde(rename = "notification.reply")]
    NotificationReply {
        id: MessageId,
        key: String,
        time: i64,
        text: String,
    },
    #[serde(rename = "notification.replied")]
    NotificationReplied {
        id: MessageId,
        of: MessageId,
        result: ReplyResult,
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
    #[serde(rename = "phone.status")]
    PhoneStatus { id: MessageId, status: PhoneStatus },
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
    #[serde(rename = "media.state")]
    MediaState {
        id: MessageId,
        state: Option<MediaState>,
    },
    #[serde(rename = "media.control")]
    MediaControl {
        id: MessageId,
        session: u32,
        action: MediaAction,
    },
    #[serde(rename = "media.progress")]
    MediaProgress {
        id: MessageId,
        progress: Option<MediaProgress>,
    },
    #[serde(rename = "media.cover")]
    MediaCover {
        id: MessageId,
        session: u32,
        cover: Option<String>,
    },
    #[serde(rename = "media.seek")]
    MediaSeek {
        id: MessageId,
        session: u32,
        position: u64,
    },
    #[serde(rename = "media.volume")]
    MediaVolume {
        id: MessageId,
        volume: Option<MediaVolume>,
    },
    #[serde(rename = "media.set_volume")]
    MediaSetVolume {
        id: MessageId,
        session: u32,
        level: u32,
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
    #[serde(rename = "text.send")]
    TextSend { id: MessageId, text: String },
    #[serde(rename = "text.shared")]
    TextShared { id: MessageId, text: String },
    #[serde(rename = "text.received")]
    TextReceived {
        id: MessageId,
        of: MessageId,
        accepted: bool,
    },
    #[serde(rename = "text.state")]
    TextState { id: MessageId, receive: bool },
    #[serde(rename = "call.state")]
    CallState { id: MessageId, state: CallState },
    #[serde(rename = "call.control")]
    CallControl {
        id: MessageId,
        call: u32,
        action: CallAction,
    },
    #[serde(rename = "screen.start")]
    ScreenStart { id: MessageId },
    #[serde(rename = "screen.stop")]
    ScreenStop { id: MessageId },
    #[serde(rename = "screen.state")]
    ScreenState {
        id: MessageId,
        allowed: bool,
        status: ScreenStatus,
        can_control: bool,
        width: u16,
        height: u16,
    },
    #[serde(rename = "screen.frame")]
    ScreenFrame {
        id: MessageId,
        frame_id: u32,
        chunk: u16,
        total: u16,
        width: u16,
        height: u16,
        data: String,
    },
    #[serde(rename = "screen.video")]
    ScreenVideo {
        id: MessageId,
        frame_id: u32,
        chunk: u16,
        total: u16,
        width: u16,
        height: u16,
        key: bool,
        data: String,
    },
    #[serde(rename = "screen.seen")]
    ScreenSeen { id: MessageId, frame_id: u32 },
    #[serde(rename = "screen.refresh")]
    ScreenRefresh { id: MessageId },
    #[serde(rename = "sound.state")]
    SoundState { id: MessageId, allowed: bool },
    #[serde(rename = "sound.playing")]
    SoundPlaying { id: MessageId, playing: bool },
    #[serde(rename = "sound.packets")]
    SoundPackets { id: MessageId, packets: Vec<String> },
    #[serde(rename = "screen.control")]
    ScreenControl {
        id: MessageId,
        control: ScreenControl,
    },
    #[serde(rename = "photos.state")]
    PhotosState { id: MessageId, available: bool },
    #[serde(rename = "photos.pull")]
    PhotosPull { id: MessageId },
    #[serde(rename = "photos.item")]
    PhotosItem {
        id: MessageId,
        of: MessageId,
        photo: u64,
        time: i64,
        thumbnail: String,
    },
    #[serde(rename = "photos.complete")]
    PhotosComplete {
        id: MessageId,
        of: MessageId,
        available: bool,
    },
    #[serde(rename = "photos.get")]
    PhotosGet {
        id: MessageId,
        photo: u64,
        from: u16,
        count: u16,
    },
    #[serde(rename = "photos.chunk")]
    PhotosChunk {
        id: MessageId,
        of: MessageId,
        chunk: u16,
        total: u16,
        data: String,
    },
    #[serde(rename = "photos.failed")]
    PhotosFailed { id: MessageId, of: MessageId },
    #[serde(rename = "file.state")]
    FileState { id: MessageId, receive: bool },
    #[serde(rename = "file.offer")]
    FileOffer {
        id: MessageId,
        file: MessageId,
        name: String,
        size: u64,
    },
    #[serde(rename = "file.get")]
    FileGet {
        id: MessageId,
        file: MessageId,
        from: u32,
        count: u16,
    },
    #[serde(rename = "file.chunk")]
    FileChunk {
        id: MessageId,
        file: MessageId,
        chunk: u32,
        data: String,
    },
    #[serde(rename = "file.digest")]
    FileDigest {
        id: MessageId,
        file: MessageId,
        sha256: String,
    },
    #[serde(rename = "file.end")]
    FileEnd {
        id: MessageId,
        file: MessageId,
        result: FileResult,
    },
    #[serde(rename = "clipboard.state")]
    ClipboardState {
        id: MessageId,
        send: bool,
        receive: bool,
    },
    #[serde(rename = "clipboard.text")]
    ClipboardText { id: MessageId, data: String },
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

pub fn shareable(text: &str) -> bool {
    text.len() <= MAX_SHARED_TEXT && !text.trim().is_empty()
}

pub fn copyable(text: &str) -> bool {
    !text.is_empty() && text.len() <= MAX_CLIPBOARD_TEXT && !text.contains('\0')
}

impl Message {
    pub fn hellos(features: &[&str]) -> Result<Vec<Self>, Error> {
        if features.is_empty() {
            return Ok(vec![Self::hello(Vec::new())?]);
        }
        features
            .chunks(MAX_FEATURES)
            .map(|part| Self::hello(part.iter().map(ToString::to_string).collect()))
            .collect()
    }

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

    pub fn notification_replyable(key: String, time: i64, replyable: bool) -> Result<Self, Error> {
        let message = Self::NotificationReplyable {
            id: MessageId::generate()?,
            key,
            time,
            replyable,
        };
        message.validate()?;
        Ok(message)
    }

    pub fn notification_reply(key: String, time: i64, text: String) -> Result<Self, Error> {
        let message = Self::NotificationReply {
            id: MessageId::generate()?,
            key,
            time,
            text,
        };
        message.validate()?;
        Ok(message)
    }

    pub fn notification_replied(of: MessageId, result: ReplyResult) -> Result<Self, Error> {
        Ok(Self::NotificationReplied {
            id: MessageId::generate()?,
            of,
            result,
        })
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

    pub fn phone_status(status: PhoneStatus) -> Result<Self, Error> {
        let message = Self::PhoneStatus {
            id: MessageId::generate()?,
            status,
        };
        message.validate()?;
        Ok(message)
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

    pub fn media_state(state: Option<MediaState>) -> Result<Self, Error> {
        let message = Self::MediaState {
            id: MessageId::generate()?,
            state,
        };
        message.validate()?;
        Ok(message)
    }

    pub fn media_control(session: u32, action: MediaAction) -> Result<Self, Error> {
        let message = Self::MediaControl {
            id: MessageId::generate()?,
            session,
            action,
        };
        message.validate()?;
        Ok(message)
    }

    pub fn media_volume(volume: Option<MediaVolume>) -> Result<Self, Error> {
        let message = Self::MediaVolume {
            id: MessageId::generate()?,
            volume,
        };
        message.validate()?;
        Ok(message)
    }

    pub fn media_set_volume(session: u32, level: u32) -> Result<Self, Error> {
        let message = Self::MediaSetVolume {
            id: MessageId::generate()?,
            session,
            level,
        };
        message.validate()?;
        Ok(message)
    }

    pub fn media_progress(progress: Option<MediaProgress>) -> Result<Self, Error> {
        let message = Self::MediaProgress {
            id: MessageId::generate()?,
            progress,
        };
        message.validate()?;
        Ok(message)
    }

    pub fn media_cover(session: u32, cover: Option<&[u8]>) -> Result<Self, Error> {
        let message = Self::MediaCover {
            id: MessageId::generate()?,
            session,
            cover: cover.map(|data| STANDARD.encode(data)),
        };
        message.validate()?;
        Ok(message)
    }

    pub fn media_cover_data(&self) -> Option<Vec<u8>> {
        match self {
            Self::MediaCover { cover, .. } => cover_of(cover.as_deref()?),
            _ => None,
        }
    }

    pub fn media_seek(session: u32, position: u64) -> Result<Self, Error> {
        let message = Self::MediaSeek {
            id: MessageId::generate()?,
            session,
            position,
        };
        message.validate()?;
        Ok(message)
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

    pub fn text_send(text: String) -> Result<Self, Error> {
        let message = Self::TextSend {
            id: MessageId::generate()?,
            text,
        };
        message.validate()?;
        Ok(message)
    }

    pub fn call_state(state: CallState) -> Result<Self, Error> {
        let message = Self::CallState {
            id: MessageId::generate()?,
            state,
        };
        message.validate()?;
        Ok(message)
    }

    pub fn text_shared(text: String) -> Result<Self, Error> {
        let message = Self::TextShared {
            id: MessageId::generate()?,
            text,
        };
        message.validate()?;
        Ok(message)
    }

    pub fn call_control(call: u32, action: CallAction) -> Result<Self, Error> {
        let message = Self::CallControl {
            id: MessageId::generate()?,
            call,
            action,
        };
        message.validate()?;
        Ok(message)
    }

    pub fn text_received(of: MessageId, accepted: bool) -> Result<Self, Error> {
        Ok(Self::TextReceived {
            id: MessageId::generate()?,
            of,
            accepted,
        })
    }

    pub fn text_state(receive: bool) -> Result<Self, Error> {
        Ok(Self::TextState {
            id: MessageId::generate()?,
            receive,
        })
    }

    pub fn screen_start() -> Result<Self, Error> {
        Ok(Self::ScreenStart {
            id: MessageId::generate()?,
        })
    }

    pub fn screen_stop() -> Result<Self, Error> {
        Ok(Self::ScreenStop {
            id: MessageId::generate()?,
        })
    }

    pub fn screen_state(state: ScreenState) -> Result<Self, Error> {
        let message = Self::ScreenState {
            id: MessageId::generate()?,
            allowed: state.allowed,
            status: state.status,
            can_control: state.can_control,
            width: state.width,
            height: state.height,
        };
        message.validate()?;
        Ok(message)
    }

    pub fn screen_frame(chunk: ScreenFrameChunk) -> Result<Self, Error> {
        let message = Self::ScreenFrame {
            id: MessageId::generate()?,
            frame_id: chunk.frame_id,
            chunk: chunk.chunk,
            total: chunk.total,
            width: chunk.width,
            height: chunk.height,
            data: STANDARD.encode(chunk.data),
        };
        message.validate()?;
        Ok(message)
    }

    pub fn screen_video(chunk: ScreenVideoChunk) -> Result<Self, Error> {
        let message = Self::ScreenVideo {
            id: MessageId::generate()?,
            frame_id: chunk.frame_id,
            chunk: chunk.chunk,
            total: chunk.total,
            width: chunk.width,
            height: chunk.height,
            key: chunk.key,
            data: STANDARD.encode(chunk.data),
        };
        message.validate()?;
        Ok(message)
    }

    pub fn screen_seen(frame_id: u32) -> Result<Self, Error> {
        Ok(Self::ScreenSeen {
            id: MessageId::generate()?,
            frame_id,
        })
    }

    pub fn screen_refresh() -> Result<Self, Error> {
        Ok(Self::ScreenRefresh {
            id: MessageId::generate()?,
        })
    }

    pub fn sound_state(allowed: bool) -> Result<Self, Error> {
        Ok(Self::SoundState {
            id: MessageId::generate()?,
            allowed,
        })
    }

    pub fn sound_playing(playing: bool) -> Result<Self, Error> {
        Ok(Self::SoundPlaying {
            id: MessageId::generate()?,
            playing,
        })
    }

    pub fn sound_packets(packets: &[Vec<u8>]) -> Result<Self, Error> {
        let message = Self::SoundPackets {
            id: MessageId::generate()?,
            packets: packets
                .iter()
                .map(|packet| STANDARD.encode(packet))
                .collect(),
        };
        message.validate()?;
        Ok(message)
    }

    pub fn screen_control(control: ScreenControl) -> Result<Self, Error> {
        let message = Self::ScreenControl {
            id: MessageId::generate()?,
            control,
        };
        message.validate()?;
        Ok(message)
    }

    pub fn photos_state(available: bool) -> Result<Self, Error> {
        Ok(Self::PhotosState {
            id: MessageId::generate()?,
            available,
        })
    }

    pub fn photos_pull() -> Result<Self, Error> {
        Ok(Self::PhotosPull {
            id: MessageId::generate()?,
        })
    }

    pub fn photos_item(of: MessageId, photo: &Photo) -> Result<Self, Error> {
        let message = Self::PhotosItem {
            id: MessageId::generate()?,
            of,
            photo: photo.id,
            time: photo.time,
            thumbnail: STANDARD.encode(&photo.thumbnail),
        };
        message.validate()?;
        Ok(message)
    }

    pub fn photos_complete(of: MessageId, available: bool) -> Result<Self, Error> {
        Ok(Self::PhotosComplete {
            id: MessageId::generate()?,
            of,
            available,
        })
    }

    pub fn photos_get(photo: u64, from: u16, count: u16) -> Result<Self, Error> {
        let message = Self::PhotosGet {
            id: MessageId::generate()?,
            photo,
            from,
            count,
        };
        message.validate()?;
        Ok(message)
    }

    pub fn photos_chunk(of: MessageId, chunk: u16, total: u16, data: &[u8]) -> Result<Self, Error> {
        let message = Self::PhotosChunk {
            id: MessageId::generate()?,
            of,
            chunk,
            total,
            data: STANDARD.encode(data),
        };
        message.validate()?;
        Ok(message)
    }

    pub fn photos_failed(of: MessageId) -> Result<Self, Error> {
        Ok(Self::PhotosFailed {
            id: MessageId::generate()?,
            of,
        })
    }

    pub fn thumbnail_bytes(encoded: &str) -> Option<Vec<u8>> {
        thumbnail_of(encoded)
    }

    pub fn photo_chunk_bytes(encoded: &str) -> Option<Vec<u8>> {
        photo_chunk_of(encoded)
    }

    pub fn screen_chunk_bytes(encoded: &str, chunk: u16) -> Option<Vec<u8>> {
        screen_chunk_of(encoded, chunk)
    }

    pub fn file_state(receive: bool) -> Result<Self, Error> {
        Ok(Self::FileState {
            id: MessageId::generate()?,
            receive,
        })
    }

    pub fn file_offer(file: MessageId, name: String, size: u64) -> Result<Self, Error> {
        let message = Self::FileOffer {
            id: MessageId::generate()?,
            file,
            name,
            size,
        };
        message.validate()?;
        Ok(message)
    }

    pub fn file_get(file: MessageId, from: u32, count: u16) -> Result<Self, Error> {
        let message = Self::FileGet {
            id: MessageId::generate()?,
            file,
            from,
            count,
        };
        message.validate()?;
        Ok(message)
    }

    pub fn file_chunk(file: MessageId, chunk: u32, data: &[u8]) -> Result<Self, Error> {
        Ok(Self::FileChunk {
            id: MessageId::generate()?,
            file,
            chunk,
            data: STANDARD.encode(data),
        })
    }

    pub fn file_digest(file: MessageId, sha256: String) -> Result<Self, Error> {
        Ok(Self::FileDigest {
            id: MessageId::generate()?,
            file,
            sha256,
        })
    }

    pub fn file_end(file: MessageId, result: FileResult) -> Result<Self, Error> {
        Ok(Self::FileEnd {
            id: MessageId::generate()?,
            file,
            result,
        })
    }

    pub fn clipboard_state(state: ClipboardState) -> Result<Self, Error> {
        Ok(Self::ClipboardState {
            id: MessageId::generate()?,
            send: state.send,
            receive: state.receive,
        })
    }

    pub fn clipboard_text(text: &str) -> Result<Self, Error> {
        if !copyable(text) {
            return Err(Error::InvalidMessage);
        }
        Ok(Self::ClipboardText {
            id: MessageId::generate()?,
            data: STANDARD.encode(text),
        })
    }

    pub fn clipboard_text_of(encoded: &str) -> Option<String> {
        clipboard_text_of(encoded)
    }

    pub fn file_chunk_bytes(encoded: &str) -> Option<Vec<u8>> {
        file_chunk_of(encoded)
    }

    pub fn video_chunk_bytes(encoded: &str, chunk: u16) -> Option<Vec<u8>> {
        video_chunk_of(encoded, chunk)
    }

    pub fn sound_packet_bytes(encoded: &str) -> Option<Vec<u8>> {
        sound_packet_of(encoded)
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
            | Self::NotificationReplyable { id, .. }
            | Self::NotificationReply { id, .. }
            | Self::NotificationReplied { id, .. }
            | Self::NotificationsPull { id, .. }
            | Self::NotificationsItem { id, .. }
            | Self::NotificationsComplete { id, .. }
            | Self::Ack { id, .. }
            | Self::Welcome { id, .. }
            | Self::AppIcon { id, .. }
            | Self::CallLogged { id, .. }
            | Self::PhoneColors { id, .. }
            | Self::PhoneStatus { id, .. }
            | Self::PhoneRing { id, .. }
            | Self::PhoneLocate { id, .. }
            | Self::PhoneLocation { id, .. }
            | Self::PhoneFind { id, .. }
            | Self::MediaControl { id, .. }
            | Self::MediaState { id, .. }
            | Self::MediaProgress { id, .. }
            | Self::MediaCover { id, .. }
            | Self::MediaSeek { id, .. }
            | Self::MediaVolume { id, .. }
            | Self::MediaSetVolume { id, .. }
            | Self::DndSet { id, .. }
            | Self::DndState { id, .. }
            | Self::TextSend { id, .. }
            | Self::TextShared { id, .. }
            | Self::TextReceived { id, .. }
            | Self::TextState { id, .. }
            | Self::CallState { id, .. }
            | Self::CallControl { id, .. }
            | Self::ScreenStart { id }
            | Self::ScreenStop { id }
            | Self::ScreenState { id, .. }
            | Self::ScreenFrame { id, .. }
            | Self::ScreenVideo { id, .. }
            | Self::ScreenSeen { id, .. }
            | Self::ScreenRefresh { id }
            | Self::SoundState { id, .. }
            | Self::SoundPlaying { id, .. }
            | Self::SoundPackets { id, .. }
            | Self::ScreenControl { id, .. }
            | Self::PhotosState { id, .. }
            | Self::PhotosPull { id }
            | Self::PhotosItem { id, .. }
            | Self::PhotosComplete { id, .. }
            | Self::PhotosGet { id, .. }
            | Self::PhotosChunk { id, .. }
            | Self::PhotosFailed { id, .. }
            | Self::FileState { id, .. }
            | Self::FileOffer { id, .. }
            | Self::FileGet { id, .. }
            | Self::FileChunk { id, .. }
            | Self::FileDigest { id, .. }
            | Self::FileEnd { id, .. }
            | Self::ClipboardState { id, .. }
            | Self::ClipboardText { id, .. } => id,
        }
    }

    pub fn may_come_from(&self, role: Role) -> bool {
        match self {
            Self::FileOffer { .. }
            | Self::FileGet { .. }
            | Self::FileChunk { .. }
            | Self::FileDigest { .. }
            | Self::FileEnd { .. }
            | Self::ClipboardState { .. }
            | Self::ClipboardText { .. } => true,
            other => other.sender() == role,
        }
    }

    pub fn sender(&self) -> Role {
        match self {
            Self::Ack { .. }
            | Self::Welcome { .. }
            | Self::NotificationDismiss { .. }
            | Self::NotificationReply { .. }
            | Self::NotificationsPull { .. }
            | Self::PhoneRing { .. }
            | Self::PhoneLocate { .. }
            | Self::MediaControl { .. }
            | Self::MediaSeek { .. }
            | Self::MediaSetVolume { .. }
            | Self::DndSet { .. }
            | Self::TextSend { .. }
            | Self::CallControl { .. }
            | Self::ScreenStart { .. }
            | Self::ScreenStop { .. }
            | Self::ScreenControl { .. }
            | Self::ScreenSeen { .. }
            | Self::ScreenRefresh { .. }
            | Self::PhotosPull { .. }
            | Self::PhotosGet { .. } => Role::Desktop,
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
            Self::NotificationReplyable { key, .. } => key_fits(key),
            Self::NotificationReply { key, text, .. } => {
                key_fits(key) && !text.trim().is_empty() && text.len() <= MAX_REPLY
            }
            Self::NotificationReplied { of, .. } => of.is_valid(),
            Self::Ack { of, .. } => of.is_valid(),
            Self::AppIcon { app, png, .. } => app.len() <= MAX_APP && png_of(png).is_some(),
            Self::CallLogged {
                key, number, name, ..
            } => key.len() <= MAX_KEY && number.len() <= MAX_NUMBER && name.len() <= MAX_NAME,
            Self::MediaControl { session, .. } => *session != 0,
            Self::MediaState { state, .. } => state.as_ref().is_none_or(MediaState::is_valid),
            Self::MediaProgress { progress, .. } => {
                progress.as_ref().is_none_or(MediaProgress::is_valid)
            }
            Self::MediaCover { session, cover, .. } => {
                *session != 0 && cover.as_deref().is_none_or(|data| cover_of(data).is_some())
            }
            Self::MediaSeek {
                session, position, ..
            } => *session != 0 && *position <= MAX_MEDIA_TIME,
            Self::MediaVolume { volume, .. } => volume.as_ref().is_none_or(MediaVolume::is_valid),
            Self::MediaSetVolume { session, level, .. } => {
                *session != 0 && *level <= MAX_MEDIA_VOLUME
            }
            Self::PhoneStatus { status, .. } => status.is_valid(),
            Self::PhoneColors { colors, .. } => {
                colors.len() <= MAX_COLORS && colors.iter().all(|color| *color <= MAX_RGB)
            }
            Self::PhoneRing { .. }
            | Self::PhoneLocate { .. }
            | Self::PhoneFind { .. }
            | Self::DndSet { .. }
            | Self::DndState { .. }
            | Self::TextState { .. }
            | Self::ScreenStart { .. }
            | Self::ScreenStop { .. }
            | Self::ScreenSeen { .. }
            | Self::ScreenRefresh { .. }
            | Self::SoundState { .. }
            | Self::SoundPlaying { .. } => true,
            Self::TextSend { text, .. } | Self::TextShared { text, .. } => shareable(text),
            Self::TextReceived { of, .. } => of.is_valid(),
            Self::CallState { state, .. } => state.is_valid(),
            Self::CallControl { call, .. } => *call != 0,
            Self::PhoneLocation { of, fix, .. } => {
                of.is_valid() && fix.is_none_or(|fix| fix.is_valid())
            }
            Self::ScreenState {
                allowed,
                status,
                can_control,
                width,
                height,
                ..
            } => ScreenState {
                allowed: *allowed,
                status: *status,
                can_control: *can_control,
                width: *width,
                height: *height,
            }
            .is_valid(),
            Self::ScreenFrame {
                chunk,
                total,
                width,
                height,
                data,
                ..
            } => {
                screen_part_fits(*chunk, *total, *width, *height)
                    && screen_chunk_of(data, *chunk).is_some()
            }
            Self::ScreenVideo {
                chunk,
                total,
                width,
                height,
                data,
                ..
            } => {
                screen_part_fits(*chunk, *total, *width, *height)
                    && video_chunk_of(data, *chunk).is_some()
            }
            Self::SoundPackets { packets, .. } => {
                (1..=MAX_SOUND_PACKETS).contains(&packets.len())
                    && packets
                        .iter()
                        .all(|packet| sound_packet_of(packet).is_some())
            }
            Self::ScreenControl { control, .. } => control.is_valid(),
            Self::PhotosState { .. } | Self::PhotosPull { .. } => true,
            Self::PhotosItem { of, thumbnail, .. } => {
                of.is_valid() && thumbnail_of(thumbnail).is_some()
            }
            Self::PhotosComplete { of, .. } | Self::PhotosFailed { of, .. } => of.is_valid(),
            Self::PhotosGet { from, count, .. } => {
                *from < MAX_PHOTO_CHUNKS && (1..=PHOTO_WINDOW).contains(count)
            }
            Self::PhotosChunk {
                of,
                chunk,
                total,
                data,
                ..
            } => {
                of.is_valid()
                    && (1..=MAX_PHOTO_CHUNKS).contains(total)
                    && chunk < total
                    && photo_chunk_of(data).is_some()
            }
            Self::FileState { .. } => true,
            Self::FileOffer {
                file, name, size, ..
            } => file.is_valid() && file_name_fits(name) && *size <= MAX_FILE_BYTES,
            Self::FileGet {
                file, from, count, ..
            } => file.is_valid() && *from <= MAX_FILE_CHUNKS && (1..=FILE_WINDOW).contains(count),
            Self::FileChunk {
                file, chunk, data, ..
            } => file.is_valid() && *chunk < MAX_FILE_CHUNKS && file_chunk_of(data).is_some(),
            Self::FileDigest { file, sha256, .. } => file.is_valid() && is_sha256(sha256),
            Self::FileEnd { file, .. } => file.is_valid(),
            Self::ClipboardState { .. } => true,
            Self::ClipboardText { data, .. } => clipboard_text_of(data).is_some(),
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
    fn replies_are_bounded_and_come_from_the_right_side() {
        let key = "\u{1}".repeat(MAX_KEY);
        let text = "\u{1}".repeat(MAX_REPLY - 1) + "a";
        let reply = Message::notification_reply(key.clone(), i64::MIN, text).unwrap();
        assert_eq!(reply.sender(), Role::Desktop);
        assert_eq!(Message::decode(&reply.encode().unwrap()).unwrap(), reply);
        for (key, text) in [
            (String::new(), "hi".to_string()),
            ("x".repeat(MAX_KEY + 1), "hi".to_string()),
            ("k".into(), String::new()),
            ("k".into(), " \n ".into()),
            ("k".into(), "x".repeat(MAX_REPLY + 1)),
        ] {
            assert!(Message::notification_reply(key, 0, text).is_err());
        }
        assert!(Message::notification_replyable(String::new(), 0, true).is_err());
        let offer = Message::notification_replyable(key, 0, true).unwrap();
        assert_eq!(offer.sender(), Role::Phone);
        let answered =
            Message::notification_replied(reply.id().clone(), ReplyResult::Gone).unwrap();
        assert_eq!(answered.sender(), Role::Phone);
        assert_eq!(
            Message::decode(&answered.encode().unwrap()).unwrap(),
            answered
        );
        let id = "0".repeat(32);
        for bad in [
            format!(r#"{{"type":"notification.replied","id":"{id}","of":"no","result":"sent"}}"#),
            format!(
                r#"{{"type":"notification.replied","id":"{id}","of":"{id}","result":"maybe"}}"#
            ),
        ] {
            assert_eq!(Message::decode(bad.as_bytes()), Err(Error::InvalidMessage));
        }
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
    fn shared_text_is_bounded_and_fits_even_with_worst_case_escaping() {
        for blank in ["", " \n\t"] {
            assert!(Message::text_send(blank.into()).is_err());
            assert!(Message::text_shared(blank.into()).is_err());
        }
        let long = "x".repeat(MAX_SHARED_TEXT + 1);
        assert!(Message::text_send(long.clone()).is_err());
        assert!(Message::text_shared(long).is_err());
        let worst = "\u{1}".repeat(MAX_SHARED_TEXT);
        for message in [
            Message::text_send(worst.clone()).unwrap(),
            Message::text_shared(worst).unwrap(),
        ] {
            assert_eq!(
                Message::decode(&message.encode().unwrap()).unwrap(),
                message
            );
        }
        let id = "0".repeat(32);
        for bad in [
            format!(r#"{{"type":"text.send","id":"{id}","text":" "}}"#),
            format!(r#"{{"type":"text.send","id":"{id}","text":"x","open":true}}"#),
            format!(r#"{{"type":"text.received","id":"{id}","of":"short","accepted":true}}"#),
        ] {
            assert_eq!(Message::decode(bad.as_bytes()), Err(Error::InvalidMessage));
        }
    }

    #[test]
    fn file_messages_are_bounded_and_fit_one_frame() {
        let file = MessageId::generate().unwrap();
        let whole = vec![0xff; FILE_CHUNK];
        for message in [
            Message::file_offer(file.clone(), "\"".repeat(255), MAX_FILE_BYTES).unwrap(),
            Message::file_get(file.clone(), MAX_FILE_CHUNKS, FILE_WINDOW).unwrap(),
            Message::file_chunk(file.clone(), MAX_FILE_CHUNKS - 1, &whole).unwrap(),
            Message::file_digest(file.clone(), "a1".repeat(32)).unwrap(),
            Message::file_end(file.clone(), FileResult::NoSpace).unwrap(),
        ] {
            assert_eq!(
                Message::decode(&message.encode().unwrap()).unwrap(),
                message
            );
            assert!(message.may_come_from(Role::Phone) && message.may_come_from(Role::Desktop));
        }
        let state = Message::file_state(true).unwrap();
        assert!(state.may_come_from(Role::Phone) && !state.may_come_from(Role::Desktop));

        for message in [
            Message::file_offer(file.clone(), "a".into(), MAX_FILE_BYTES + 1),
            Message::file_offer(file.clone(), "../a".into(), 1),
            Message::file_get(file.clone(), 0, 0),
            Message::file_get(file.clone(), 0, FILE_WINDOW + 1),
            Message::file_get(file.clone(), MAX_FILE_CHUNKS + 1, 1),
        ] {
            assert_eq!(message, Err(Error::InvalidMessage));
        }
        for message in [
            Message::file_chunk(file.clone(), 0, &[]).unwrap(),
            Message::file_chunk(file.clone(), 0, &vec![0; FILE_CHUNK + 1]).unwrap(),
            Message::file_chunk(file.clone(), MAX_FILE_CHUNKS, &whole).unwrap(),
            Message::file_digest(file, "A1".repeat(32)).unwrap(),
        ] {
            assert_eq!(message.encode(), Err(Error::InvalidMessage));
        }
        let id = "0".repeat(32);
        for bad in [
            format!(r#"{{"type":"file.get","id":"{id}","file":"x","from":0,"count":1}}"#),
            format!(r#"{{"type":"file.get","id":"{id}","file":"{id}","from":-1,"count":1}}"#),
            format!(r#"{{"type":"file.end","id":"{id}","file":"{id}","result":"maybe"}}"#),
            format!(
                r#"{{"type":"file.offer","id":"{id}","file":"{id}","name":"a","size":1,"path":"b"}}"#
            ),
        ] {
            assert_eq!(Message::decode(bad.as_bytes()), Err(Error::InvalidMessage));
        }
    }

    #[test]
    fn clipboard_text_is_bounded_and_fits_one_frame() {
        for text in [
            "\u{1}".repeat(MAX_CLIPBOARD_TEXT),
            "\"".repeat(MAX_CLIPBOARD_TEXT),
            "é".repeat(MAX_CLIPBOARD_TEXT / 2),
            "one\r\n\ttwo 🙂".into(),
            " ".into(),
        ] {
            let message = Message::clipboard_text(&text).unwrap();
            let Message::ClipboardText { data, .. } =
                Message::decode(&message.encode().unwrap()).unwrap()
            else {
                panic!("expected clipboard text");
            };
            assert_eq!(Message::clipboard_text_of(&data), Some(text));
        }
        for text in [
            String::new(),
            "a\0b".into(),
            "x".repeat(MAX_CLIPBOARD_TEXT + 1),
        ] {
            assert_eq!(Message::clipboard_text(&text), Err(Error::InvalidMessage));
        }
        let id = "0".repeat(32);
        for data in [
            String::new(),
            "plain words".into(),
            STANDARD.encode([0xff, 0xfe]),
            STANDARD.encode("a\0b"),
            STANDARD.encode("x".repeat(MAX_CLIPBOARD_TEXT + 1)),
        ] {
            let bad = format!(r#"{{"type":"clipboard.text","id":"{id}","data":"{data}"}}"#);
            assert_eq!(Message::decode(bad.as_bytes()), Err(Error::InvalidMessage));
        }
    }

    #[test]
    fn both_sides_say_how_they_share_the_clipboard() {
        for (send, receive) in [(true, false), (false, true)] {
            let state = Message::clipboard_state(ClipboardState { send, receive }).unwrap();
            assert_eq!(Message::decode(&state.encode().unwrap()).unwrap(), state);
            assert!(state.may_come_from(Role::Phone) && state.may_come_from(Role::Desktop));
        }
        let text = Message::clipboard_text("hello").unwrap();
        assert!(text.may_come_from(Role::Phone) && text.may_come_from(Role::Desktop));
        let id = "0".repeat(32);
        for bad in [
            format!(r#"{{"type":"clipboard.state","id":"{id}","send":true}}"#),
            format!(r#"{{"type":"clipboard.state","id":"{id}","send":1,"receive":true}}"#),
            r#"{"type":"clipboard.state","id":"x","send":true,"receive":true}"#.into(),
            format!(
                r#"{{"type":"clipboard.state","id":"{id}","send":true,"receive":true,"more":1}}"#
            ),
        ] {
            assert_eq!(Message::decode(bad.as_bytes()), Err(Error::InvalidMessage));
        }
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
    fn phone_status_round_trips_and_rejects_invalid_readings() {
        use serde_json::json;

        for battery in [None, Some(0), Some(100)] {
            let message = Message::phone_status(PhoneStatus {
                name: "Example phone".into(),
                battery,
                power: PowerState::OnBattery,
                network: PhoneNetwork::Wifi,
            })
            .unwrap();
            let bytes = message.encode().unwrap();
            let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(json["type"], "phone.status");
            assert_eq!(json["status"]["power"], "on_battery");
            assert_eq!(message.sender(), Role::Phone);
            assert_eq!(Message::decode(&bytes).unwrap(), message);
        }

        let valid = json!({
            "type": "phone.status", "id": "0".repeat(32),
            "status": {"name": "Example phone", "battery": 64, "power": "charging", "network": "wifi"}
        });
        assert!(Message::decode(valid.to_string().as_bytes()).is_ok());
        for (field, value) in [
            ("name", json!("   ")),
            ("name", json!("a\nb")),
            ("name", json!("é".repeat(MAX_NAME / 2 + 1))),
            ("battery", json!(-1)),
            ("battery", json!(101)),
            ("power", json!("plugged")),
            ("network", json!("5g")),
            ("ssid", json!("extra")),
        ] {
            let mut bad = valid.clone();
            bad["status"][field] = value;
            assert_eq!(
                Message::decode(bad.to_string().as_bytes()),
                Err(Error::InvalidMessage)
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
    fn call_control_messages_round_trip_with_the_right_sender() {
        let ringing = CallState {
            available: true,
            incoming: Some(IncomingCall {
                call: 7,
                number: "\u{1}".repeat(MAX_NUMBER),
                name: "\u{1}".repeat(MAX_NAME),
                can_decline: true,
                can_silence: true,
                silenced: false,
            }),
        };
        for (message, wire, sender) in [
            (
                Message::call_state(ringing).unwrap(),
                "call.state",
                Role::Phone,
            ),
            (
                Message::call_state(CallState::default()).unwrap(),
                "call.state",
                Role::Phone,
            ),
            (
                Message::call_control(7, CallAction::Decline).unwrap(),
                "call.control",
                Role::Desktop,
            ),
            (
                Message::call_control(7, CallAction::Silence).unwrap(),
                "call.control",
                Role::Desktop,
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
    fn call_control_messages_reject_bad_input() {
        let id = "0".repeat(32);
        let state = |available: bool, call: u32, number: &str, name: &str, extra: &str| {
            format!(
                r#"{{"type":"call.state","id":"{id}","state":{{"available":{available},"incoming":{{"call":{call},"number":"{number}","name":"{name}","can_decline":true,"can_silence":true,"silenced":false{extra}}}}}}}"#
            )
        };
        assert!(Message::decode(state(true, 1, "1", "A", "").as_bytes()).is_ok());
        for bad in [
            state(false, 1, "1", "A", ""),
            state(true, 0, "1", "A", ""),
            state(true, 1, &"1".repeat(MAX_NUMBER + 1), "A", ""),
            state(true, 1, "1", &"a".repeat(MAX_NAME + 1), ""),
            state(true, 1, "1", "A", r#","extra":1"#),
            format!(r#"{{"type":"call.state","id":"{id}"}}"#),
            format!(r#"{{"type":"call.control","id":"{id}","call":0,"action":"decline"}}"#),
            format!(r#"{{"type":"call.control","id":"{id}","call":1,"action":"answer"}}"#),
            format!(r#"{{"type":"call.control","id":"{id}","call":1}}"#),
            format!(r#"{{"type":"call.control","id":"{id}","action":"silence"}}"#),
            format!(r#"{{"type":"call.control","id":"{id}","call":1,"action":"silence","x":1}}"#),
        ] {
            assert_eq!(
                Message::decode(bad.as_bytes()),
                Err(Error::InvalidMessage),
                "{bad}"
            );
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
    fn media_messages_validate_metadata_actions_and_artwork() {
        use serde_json::json;
        let state = json!({"session":1,"title":"Track","artist":"Artist","app":"Player",
            "playing":true,"actions":["pause","next","volume_up"],"artwork":STANDARD.encode(PNG)});
        let mut valid = json!({"type":"media.state","id":"0".repeat(32),"state":state});
        let message = Message::decode(valid.to_string().as_bytes()).unwrap();
        assert_eq!(message.sender(), Role::Phone);
        assert_eq!(
            Message::decode(&message.encode().unwrap()).unwrap(),
            message
        );
        for (field, value) in [
            ("title", json!("a".repeat(MAX_TITLE + 1))),
            ("artist", json!("☎".repeat(400))),
            ("app", json!(" ")),
            ("session", json!(0)),
            ("artwork", json!(STANDARD.encode(b"not png"))),
            (
                "artwork",
                json!(STANDARD.encode([PNG, &vec![1; MAX_ICON]].concat())),
            ),
            ("actions", json!(["pause", "pause"])),
            ("actions", json!(["seek"])),
            ("extra", json!(false)),
        ] {
            let mut bad = valid.clone();
            bad["state"][field] = value;
            assert_eq!(
                Message::decode(bad.to_string().as_bytes()),
                Err(Error::InvalidMessage)
            );
        }
        valid["state"] = json!(null);
        assert!(matches!(
            Message::decode(valid.to_string().as_bytes()),
            Ok(Message::MediaState { state: None, .. })
        ));
        let command = Message::media_control(1, MediaAction::Previous).unwrap();
        assert_eq!(command.sender(), Role::Desktop);
        assert_eq!(
            Message::decode(&command.encode().unwrap()).unwrap(),
            command
        );
        assert_eq!(
            Message::media_control(0, MediaAction::Next),
            Err(Error::InvalidMessage)
        );
        for action in ["seek", "repeat", ""] {
            let bad =
                json!({"type":"media.control","id":"0".repeat(32),"session":1,"action":action});
            assert_eq!(
                Message::decode(bad.to_string().as_bytes()),
                Err(Error::InvalidMessage)
            );
        }
    }

    #[test]
    fn volume_messages_hold_a_level_within_the_range_of_one_player() {
        use serde_json::json;
        let volume = MediaVolume {
            session: 3,
            level: 6,
            max: 15,
        };
        for (message, wire, sender) in [
            (
                Message::media_volume(Some(volume)).unwrap(),
                "media.volume",
                Role::Phone,
            ),
            (
                Message::media_volume(None).unwrap(),
                "media.volume",
                Role::Phone,
            ),
            (
                Message::media_set_volume(3, 0).unwrap(),
                "media.set_volume",
                Role::Desktop,
            ),
        ] {
            let bytes = message.encode().unwrap();
            let value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(value["type"], wire);
            assert_eq!(message.sender(), sender);
            assert_eq!(Message::decode(&bytes).unwrap(), message);
        }
        let id = "0".repeat(32);
        for volume in [
            json!({"session":0,"level":6,"max":15}),
            json!({"session":3,"level":16,"max":15}),
            json!({"session":3,"level":0,"max":0}),
            json!({"session":3,"level":0,"max":MAX_MEDIA_VOLUME + 1}),
            json!({"session":3,"level":-1,"max":15}),
            json!({"session":3,"level":1.5,"max":15}),
            json!({"session":3,"level":6}),
            json!({"session":3,"level":6,"max":15,"extra":true}),
        ] {
            let bad = json!({"type":"media.volume","id":id,"volume":volume});
            assert_eq!(
                Message::decode(bad.to_string().as_bytes()),
                Err(Error::InvalidMessage),
                "{bad}"
            );
        }
        for (session, level) in [
            (json!(0), json!(1)),
            (json!(3), json!(MAX_MEDIA_VOLUME + 1)),
            (json!(3), json!(-1)),
            (json!(3), json!(null)),
        ] {
            let bad = json!({"type":"media.set_volume","id":id,"session":session,"level":level});
            assert_eq!(
                Message::decode(bad.to_string().as_bytes()),
                Err(Error::InvalidMessage),
                "{bad}"
            );
        }
        assert!(volume.permits(3, 15));
        assert!(!volume.permits(3, 16));
        assert!(!volume.permits(4, 6));
    }

    #[test]
    fn media_progress_is_checked_field_by_field() {
        use serde_json::json;
        let progress = json!({"session":1,"position":84_000,"duration":238_000,
            "live":false,"rate":100,"can_seek":true});
        let mut valid = json!({"type":"media.progress","id":"0".repeat(32),"progress":progress});
        let message = Message::decode(valid.to_string().as_bytes()).unwrap();
        assert_eq!(message.sender(), Role::Phone);
        assert_eq!(
            Message::decode(&message.encode().unwrap()).unwrap(),
            message
        );
        for (field, value) in [
            ("session", json!(0)),
            ("position", json!(238_001)),
            ("position", json!(-1)),
            ("position", json!(1.5)),
            ("duration", json!(0)),
            ("duration", json!(MAX_MEDIA_TIME + 1)),
            ("duration", json!(null)),
            ("live", json!(true)),
            ("rate", json!(1601)),
            ("rate", json!(-100)),
            ("extra", json!(1)),
        ] {
            let mut bad = valid.clone();
            bad["progress"][field] = value;
            assert_eq!(
                Message::decode(bad.to_string().as_bytes()),
                Err(Error::InvalidMessage),
                "{field}"
            );
        }
        valid["progress"] = json!(null);
        assert!(Message::decode(valid.to_string().as_bytes()).is_ok());
    }

    #[test]
    fn media_covers_are_small_jpegs() {
        let mut largest = JPEG_SOI.to_vec();
        largest.resize(MAX_MEDIA_COVER, 0xff);
        let message = Message::media_cover(u32::MAX, Some(&largest)).unwrap();
        assert_eq!(message.sender(), Role::Phone);
        let wire = message.encode().unwrap();
        assert!(wire.len() <= MAX_PLAINTEXT);
        let back = Message::decode(&wire).unwrap();
        assert_eq!(back.media_cover_data(), Some(largest.clone()));
        largest.push(0xff);
        for (session, cover) in [
            (1, Some(largest.as_slice())),
            (1, Some(PNG)),
            (1, Some(b"".as_slice())),
            (0, None),
        ] {
            assert_eq!(
                Message::media_cover(session, cover),
                Err(Error::InvalidMessage)
            );
        }
        assert!(Message::media_cover(1, None).is_ok());
    }

    #[test]
    fn media_seeks_name_a_session_and_a_sane_position() {
        let message = Message::media_seek(1, MAX_MEDIA_TIME).unwrap();
        assert_eq!(message.sender(), Role::Desktop);
        assert_eq!(
            Message::decode(&message.encode().unwrap()).unwrap(),
            message
        );
        assert_eq!(Message::media_seek(0, 1), Err(Error::InvalidMessage));
        assert_eq!(
            Message::media_seek(1, MAX_MEDIA_TIME + 1),
            Err(Error::InvalidMessage)
        );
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

    #[test]
    fn screen_messages_round_trip_and_fit_within_frame_limit() {
        let mut max_chunk = vec![0u8; MAX_SCREEN_CHUNK];
        max_chunk[0] = 0xff;
        max_chunk[1] = 0xd8;
        let live_state = ScreenState {
            allowed: true,
            status: ScreenStatus::Live,
            can_control: true,
            width: 486,
            height: 1080,
        };
        let frame = ScreenFrameChunk {
            frame_id: u32::MAX,
            chunk: 0,
            total: MAX_SCREEN_CHUNKS,
            width: MAX_SCREEN_DIMENSION,
            height: MAX_SCREEN_DIMENSION,
            data: max_chunk.clone(),
        };
        for (message, wire, sender) in [
            (
                Message::screen_start().unwrap(),
                "screen.start",
                Role::Desktop,
            ),
            (
                Message::screen_stop().unwrap(),
                "screen.stop",
                Role::Desktop,
            ),
            (
                Message::screen_state(live_state).unwrap(),
                "screen.state",
                Role::Phone,
            ),
            (
                Message::screen_state(ScreenState::default()).unwrap(),
                "screen.state",
                Role::Phone,
            ),
            (
                Message::screen_frame(frame).unwrap(),
                "screen.frame",
                Role::Phone,
            ),
            (
                Message::screen_control(ScreenControl::Tap { x: 0.0, y: 1.0 }).unwrap(),
                "screen.control",
                Role::Desktop,
            ),
            (
                Message::screen_control(ScreenControl::Swipe {
                    x1: 0.5,
                    y1: 0.8,
                    x2: 0.5,
                    y2: 0.2,
                    duration_ms: MAX_SCREEN_SWIPE_MS,
                })
                .unwrap(),
                "screen.control",
                Role::Desktop,
            ),
            (
                Message::screen_control(ScreenControl::Back).unwrap(),
                "screen.control",
                Role::Desktop,
            ),
            (
                Message::screen_control(ScreenControl::Home).unwrap(),
                "screen.control",
                Role::Desktop,
            ),
            (
                Message::screen_control(ScreenControl::Recents).unwrap(),
                "screen.control",
                Role::Desktop,
            ),
            (
                Message::screen_control(ScreenControl::Text {
                    text: "\"".repeat(MAX_TYPED_TEXT),
                })
                .unwrap(),
                "screen.control",
                Role::Desktop,
            ),
            (
                Message::screen_control(ScreenControl::Text {
                    text: "Grüße, 世界 👋🏽\n\t".into(),
                })
                .unwrap(),
                "screen.control",
                Role::Desktop,
            ),
            (
                Message::screen_control(ScreenControl::Key {
                    key: ScreenKey::SelectAll,
                    count: MAX_KEY_PRESSES,
                })
                .unwrap(),
                "screen.control",
                Role::Desktop,
            ),
        ] {
            let bytes = message.encode().unwrap();
            assert!(bytes.len() <= MAX_PLAINTEXT);
            let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(json["type"], wire);
            assert_eq!(message.sender(), sender);
            assert_eq!(Message::decode(&bytes).unwrap(), message);
        }
        assert_eq!(
            Message::screen_chunk_bytes(&STANDARD.encode(&max_chunk), 0),
            Some(max_chunk)
        );
        let tail = vec![0x11u8; MAX_SCREEN_CHUNK];
        let chunk_1 = Message::screen_frame(ScreenFrameChunk {
            frame_id: 1,
            chunk: 1,
            total: 2,
            width: 320,
            height: 640,
            data: tail.clone(),
        })
        .unwrap();
        let bytes = chunk_1.encode().unwrap();
        assert_eq!(Message::decode(&bytes).unwrap(), chunk_1);
        assert_eq!(
            Message::screen_chunk_bytes(&STANDARD.encode(&tail), 1),
            Some(tail)
        );
    }

    #[test]
    fn typing_has_the_documented_wire_form() {
        for (control, wire) in [
            (
                ScreenControl::Text {
                    text: "hi\n".into(),
                },
                r#"{"action":"text","text":"hi\n"}"#,
            ),
            (
                ScreenControl::Key {
                    key: ScreenKey::Backspace,
                    count: 3,
                },
                r#"{"action":"key","key":"backspace","count":3}"#,
            ),
            (
                ScreenControl::Key {
                    key: ScreenKey::SelectAll,
                    count: 1,
                },
                r#"{"action":"key","key":"select_all","count":1}"#,
            ),
        ] {
            assert_eq!(serde_json::to_string(&control).unwrap(), wire);
            assert_eq!(
                serde_json::from_str::<ScreenControl>(wire).unwrap(),
                control
            );
            assert!(control.types());
        }
        assert!(!ScreenControl::Home.types());
    }

    #[test]
    fn typing_rejects_bad_input() {
        for control in [
            ScreenControl::Text {
                text: String::new(),
            },
            ScreenControl::Text {
                text: "x".repeat(MAX_TYPED_TEXT + 1),
            },
            ScreenControl::Text {
                text: "a\u{8}b".into(),
            },
            ScreenControl::Text {
                text: "\r\n".into(),
            },
            ScreenControl::Text {
                text: "\u{9b}".into(),
            },
            ScreenControl::Key {
                key: ScreenKey::Enter,
                count: 0,
            },
            ScreenControl::Key {
                key: ScreenKey::Enter,
                count: MAX_KEY_PRESSES + 1,
            },
        ] {
            assert_eq!(Message::screen_control(control), Err(Error::InvalidMessage));
        }
        let id = "0".repeat(32);
        for control in [
            r#"{"action":"text"}"#,
            r#"{"action":"text","text":""}"#,
            r#"{"action":"text","text":null}"#,
            r#"{"action":"text","text":"a\u0000"}"#,
            r#"{"action":"text","text":"a","count":1}"#,
            r#"{"action":"text","text":"a","x":0.5}"#,
            r#"{"action":"key","key":"enter"}"#,
            r#"{"action":"key","count":1}"#,
            r#"{"action":"key","key":"enter","count":0}"#,
            r#"{"action":"key","key":"enter","count":33}"#,
            r#"{"action":"key","key":"enter","count":256}"#,
            r#"{"action":"key","key":"power","count":1}"#,
            r#"{"action":"key","key":"enter","count":1,"text":"a"}"#,
            r#"{"action":"key","key":"enter","count":1,"extra":1}"#,
            r#"{"action":"home","key":"enter"}"#,
            r#"{"action":"tap","x":0.5,"y":0.5,"text":"a"}"#,
            r#"{"text":"a"}"#,
        ] {
            let bad = format!(r#"{{"type":"screen.control","id":"{id}","control":{control}}}"#);
            assert_eq!(
                Message::decode(bad.as_bytes()),
                Err(Error::InvalidMessage),
                "{control}"
            );
        }
    }

    #[test]
    fn screen_messages_reject_bad_input() {
        let id = "0".repeat(32);
        let jpeg = STANDARD.encode(b"\xff\xd8\xff\xe0");
        let not_jpeg = STANDARD.encode(b"notjpeg");
        let over_chunk = STANDARD.encode(vec![0xffu8; MAX_SCREEN_CHUNK + 1]);

        assert_eq!(
            Message::screen_control(ScreenControl::Tap {
                x: f64::NAN,
                y: 0.5
            }),
            Err(Error::InvalidMessage)
        );
        assert_eq!(
            Message::screen_control(ScreenControl::Tap {
                x: f64::INFINITY,
                y: 0.5
            }),
            Err(Error::InvalidMessage)
        );
        assert_eq!(
            Message::screen_control(ScreenControl::Swipe {
                x1: 0.1,
                y1: 0.2,
                x2: 0.3,
                y2: 0.4,
                duration_ms: 0
            }),
            Err(Error::InvalidMessage)
        );

        for bad in [
            r#"{"type":"screen.start"}"#.to_string(),
            format!(r#"{{"type":"screen.start","id":"{id}","extra":1}}"#),
            r#"{"type":"screen.stop"}"#.to_string(),
            format!(r#"{{"type":"screen.stop","id":"{id}","extra":1}}"#),
            format!(
                r#"{{"type":"screen.state","id":"{id}","allowed":false,"status":"live","can_control":false,"width":320,"height":640}}"#
            ),
            format!(
                r#"{{"type":"screen.state","id":"{id}","allowed":true,"status":"idle","can_control":true,"width":0,"height":0}}"#
            ),
            format!(
                r#"{{"type":"screen.state","id":"{id}","allowed":false,"status":"idle","can_control":true,"width":0,"height":0}}"#
            ),
            format!(
                r#"{{"type":"screen.state","id":"{id}","allowed":true,"status":"idle","can_control":false,"width":320,"height":640}}"#
            ),
            format!(
                r#"{{"type":"screen.state","id":"{id}","allowed":true,"status":"live","can_control":false,"width":1,"height":640}}"#
            ),
            format!(
                r#"{{"type":"screen.state","id":"{id}","allowed":true,"status":"live","can_control":false,"width":320,"height":4097}}"#
            ),
            format!(
                r#"{{"type":"screen.state","id":"{id}","allowed":true,"status":"unknown","can_control":false,"width":0,"height":0}}"#
            ),
            format!(
                r#"{{"type":"screen.state","id":"{id}","allowed":true,"status":"idle","can_control":false,"width":0,"height":0,"extra":1}}"#
            ),
            format!(
                r#"{{"type":"screen.frame","frame_id":1,"chunk":0,"total":1,"width":320,"height":640,"data":"{jpeg}"}}"#
            ),
            format!(
                r#"{{"type":"screen.frame","id":"{id}","frame_id":1,"chunk":0,"total":0,"width":320,"height":640,"data":"{jpeg}"}}"#
            ),
            format!(
                r#"{{"type":"screen.frame","id":"{id}","frame_id":1,"chunk":0,"total":9,"width":320,"height":640,"data":"{jpeg}"}}"#
            ),
            format!(
                r#"{{"type":"screen.frame","id":"{id}","frame_id":1,"chunk":1,"total":1,"width":320,"height":640,"data":"{jpeg}"}}"#
            ),
            format!(
                r#"{{"type":"screen.frame","id":"{id}","frame_id":1,"chunk":0,"total":1,"width":1,"height":640,"data":"{jpeg}"}}"#
            ),
            format!(
                r#"{{"type":"screen.frame","id":"{id}","frame_id":1,"chunk":0,"total":1,"width":320,"height":4097,"data":"{jpeg}"}}"#
            ),
            format!(
                r#"{{"type":"screen.frame","id":"{id}","frame_id":1,"chunk":0,"total":1,"width":320,"height":640,"data":""}}"#
            ),
            format!(
                r#"{{"type":"screen.frame","id":"{id}","frame_id":1,"chunk":0,"total":1,"width":320,"height":640,"data":"{not_jpeg}"}}"#
            ),
            format!(
                r#"{{"type":"screen.frame","id":"{id}","frame_id":1,"chunk":0,"total":1,"width":320,"height":640,"data":"!!!bad!!!"}}"#
            ),
            format!(
                r#"{{"type":"screen.frame","id":"{id}","frame_id":1,"chunk":0,"total":1,"width":320,"height":640,"data":"{over_chunk}"}}"#
            ),
            format!(
                r#"{{"type":"screen.frame","id":"{id}","frame_id":1,"chunk":0,"total":1,"width":320,"height":640,"data":"{jpeg}","extra":1}}"#
            ),
            format!(
                r#"{{"type":"screen.control","id":"{id}","control":{{"action":"tap","x":NaN,"y":0.5}}}}"#
            ),
            format!(
                r#"{{"type":"screen.control","id":"{id}","control":{{"action":"tap","x":Infinity,"y":0.5}}}}"#
            ),
            format!(
                r#"{{"type":"screen.control","id":"{id}","control":{{"action":"tap","x":-0.01,"y":0.5}}}}"#
            ),
            format!(
                r#"{{"type":"screen.control","id":"{id}","control":{{"action":"tap","x":1.01,"y":0.5}}}}"#
            ),
            format!(
                r#"{{"type":"screen.control","id":"{id}","control":{{"action":"swipe","x1":0.1,"y1":0.2,"x2":0.3,"y2":0.4,"duration_ms":0}}}}"#
            ),
            format!(
                r#"{{"type":"screen.control","id":"{id}","control":{{"action":"swipe","x1":0.1,"y1":0.2,"x2":0.3,"y2":0.4,"duration_ms":2001}}}}"#
            ),
            format!(
                r#"{{"type":"screen.control","id":"{id}","control":{{"action":"swipe","x1":0.1,"y1":0.2,"x2":1.5,"y2":0.4,"duration_ms":200}}}}"#
            ),
            format!(
                r#"{{"type":"screen.control","id":"{id}","control":{{"action":"type","text":"hi"}}}}"#
            ),
            format!(
                r#"{{"type":"screen.control","id":"{id}","control":{{"action":"back","extra":1}}}}"#
            ),
            format!(
                r#"{{"type":"screen.control","id":"{id}","control":{{"action":"back","x":0.5}}}}"#
            ),
            format!(
                r#"{{"type":"screen.control","id":"{id}","control":{{"action":"home"}},"extra":1}}"#
            ),
        ] {
            let result = Message::decode(bad.as_bytes());
            assert!(
                matches!(result, Err(Error::InvalidMessage | Error::TooLarge)),
                "{bad}: {result:?}"
            );
        }
    }

    proptest! {
        #[test]
        fn random_bytes_never_panic(bytes in proptest::collection::vec(any::<u8>(), 0..4096)) {
            let _ = Message::decode(&bytes);
        }
    }

    #[test]
    fn photo_messages_are_bounded_and_fit_one_frame() {
        let of = Message::photos_pull().unwrap().id().clone();
        let chunk = Message::photos_chunk(of.clone(), 0, 1, &[0xab; PHOTO_CHUNK]).unwrap();
        assert_eq!(Message::decode(&chunk.encode().unwrap()).unwrap(), chunk);
        let mut thumbnail = vec![0xff, 0xd8];
        thumbnail.resize(MAX_THUMBNAIL, 0);
        let mut photo = Photo {
            id: u64::MAX,
            time: i64::MIN,
            thumbnail,
        };
        let item = Message::photos_item(of.clone(), &photo).unwrap();
        assert_eq!(Message::decode(&item.encode().unwrap()).unwrap(), item);

        photo.thumbnail.push(0);
        assert!(Message::photos_item(of.clone(), &photo).is_err());
        photo.thumbnail = b"\x89PNG".to_vec();
        assert!(Message::photos_item(of.clone(), &photo).is_err());
        assert!(Message::photos_chunk(of.clone(), 0, 1, &[0; PHOTO_CHUNK + 1]).is_err());
        assert!(Message::photos_chunk(of.clone(), 0, 1, &[]).is_err());
        assert!(Message::photos_chunk(of.clone(), 1, 1, &[1]).is_err());
        assert!(Message::photos_chunk(of, 0, MAX_PHOTO_CHUNKS + 1, &[1]).is_err());
        assert!(Message::photos_get(1, 0, 0).is_err());
        assert!(Message::photos_get(1, 0, PHOTO_WINDOW + 1).is_err());
        assert!(Message::photos_get(1, MAX_PHOTO_CHUNKS, 1).is_err());
    }
}
