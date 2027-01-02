use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::{Arc, Mutex, MutexGuard},
    time::Instant,
};

use crate::{
    CALL_CONTROL, CALLS, CLIPBOARD, COLORS, CallAction, CallEntry, CallState, ClientRequest,
    ClipboardState, DISMISS, DND, DndState, Error, FILES, FileResult, FindState, ICONS, Initiator,
    KeyPair, LOCATION, LocationFix, MAX_ANNOUNCED_NAME, MAX_CALLS, MAX_COLORS, MAX_ICON,
    MAX_NOTIFICATIONS, MAX_PHOTO_BYTES, MAX_PHOTOS, MAX_SCREEN_CHUNK, MAX_SCREEN_CHUNKS,
    MAX_SCREEN_DIMENSION, MAX_SCREEN_FRAME_BYTES, MEDIA, MEDIA_PLAYER, MEDIA_VOLUME, MediaAction,
    MediaProgress, MediaState, MediaVolume, Message, MessageId, NAME_PREFIX, NOTIFICATION_PULL,
    Notification, NotificationRef, PHONE_SOUND, PHONE_STATUS, PHOTO_CHUNK, PHOTOS,
    PROTOCOL_VERSION, PairingCode, PhoneStatus, Photo, PublicKey, REPLY, RING, Refusal, RelayEvent,
    ReplyResult, Role, SCREEN, SCREEN_CONTROL, SCREEN_SOUND, SCREEN_TYPING, SCREEN_VIDEO,
    SHARE_TEXT, ScreenControl, ScreenFrameChunk, ScreenState, ScreenStatus, ScreenVideoChunk,
    Secret, Session,
    message::{JPEG_SOI, MAX_KEY, is_cover, starts_video},
    phone_clipboard::PhoneClipboard,
    phone_files::PhoneFiles,
};

const UNACKNOWLEDGED: usize = 100;
const PENDING_TEXTS: usize = 16;
const PENDING_REPLIES: usize = 16;

#[derive(Debug, uniffi::Record)]
pub struct PhoneKeys {
    pub private_key: Vec<u8>,
    pub public_key: Vec<u8>,
}

#[derive(Debug, uniffi::Record)]
pub struct DesktopSummary {
    pub relay: String,
    pub fingerprint: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum LinkState {
    WaitingForDesktop,
    Secured,
    Refused,
}

#[derive(Debug, PartialEq, uniffi::Enum)]
pub enum Step {
    Send {
        frame: Vec<u8>,
    },
    Changed {
        state: LinkState,
    },
    Dismiss {
        items: Vec<NotificationRef>,
    },
    PullNotifications {
        request: String,
    },
    Reply {
        request: String,
        key: String,
        time: i64,
        text: String,
    },
    Ring {
        ring: bool,
    },
    Locate {
        request: String,
    },
    MediaControl {
        session: u32,
        action: MediaAction,
    },
    SetMediaVolume {
        session: u32,
        level: u32,
    },
    MediaSeek {
        session: u32,
        position: u64,
    },
    SetDnd {
        on: bool,
    },
    CallControl {
        call: u32,
        action: CallAction,
    },
    StartScreen,
    StopScreen,
    ScreenSeen {
        frame_id: u32,
    },
    RefreshScreen,
    ScreenControl {
        control: ScreenControl,
    },
    Named {
        name: String,
    },
    PullPhotos {
        request: String,
    },
    ReadPhoto {
        request: String,
        photo: u64,
    },
    ShowText {
        request: String,
        text: String,
    },
    TextDelivered {
        token: u64,
    },
    ReadFile {
        token: u64,
        offset: u64,
        length: u32,
    },
    FileSent {
        token: u64,
        result: FileResult,
    },
    CreateFile {
        file: String,
        name: String,
        size: u64,
    },
    WriteFile {
        file: String,
        data: Vec<u8>,
        received: u64,
    },
    FinishFile {
        file: String,
    },
    DropFile {
        file: String,
        result: FileResult,
    },
    SetClipboard {
        text: String,
    },
    Reconnect,
}

#[uniffi::export]
pub fn notification_snapshot_limit() -> u32 {
    MAX_NOTIFICATIONS as u32
}

#[uniffi::export]
pub fn generate_phone_keys() -> Result<PhoneKeys, Error> {
    let keys = KeyPair::generate()?;
    Ok(PhoneKeys {
        private_key: keys.private().as_bytes().to_vec(),
        public_key: keys.public().as_bytes().to_vec(),
    })
}

#[uniffi::export]
pub fn read_pairing_code(code: String) -> Result<DesktopSummary, Error> {
    let code = PairingCode::parse(&code)?;
    Ok(DesktopSummary {
        relay: code.relay,
        fingerprint: code.desktop_key.as_bytes()[..4]
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect(),
    })
}

enum Link {
    Idle,
    Greeting(Box<Initiator>),
    Secured(Box<Session>),
}

struct PhotoRead {
    request: MessageId,
    photo: u64,
    from: u16,
    count: u16,
}

#[derive(Default)]
struct PhotoShare {
    available: bool,
    wanted: bool,
    pull: Option<MessageId>,
    read: Option<PhotoRead>,
    cache: Option<(u64, Vec<u8>)>,
}

impl PhotoShare {
    fn forget(&mut self) {
        self.pull = None;
        self.read = None;
        self.cache = None;
    }

    fn state_frame(&self, session: &mut Session) -> Option<Step> {
        let message = Message::photos_state(self.available).ok()?;
        let frame = session.send(&message).ok()?;
        Some(Step::Send { frame })
    }

    fn window(&mut self, session: &mut Session, read: PhotoRead) -> Vec<Step> {
        let Some((_, data)) = self.cache.as_ref().filter(|(id, _)| *id == read.photo) else {
            return failed_frame(session, read.request);
        };
        let total = data.len().div_ceil(PHOTO_CHUNK) as u16;
        let end = total.min(read.from.saturating_add(read.count));
        if read.from >= total {
            return failed_frame(session, read.request);
        }
        let mut steps = Vec::new();
        for (chunk, slice) in data
            .chunks(PHOTO_CHUNK)
            .enumerate()
            .skip(read.from.into())
            .take((end - read.from).into())
        {
            let Ok(frame) = Message::photos_chunk(read.request.clone(), chunk as u16, total, slice)
                .and_then(|message| session.send(&message))
            else {
                return vec![Step::Reconnect];
            };
            steps.push(Step::Send { frame });
        }
        if end == total {
            self.cache = None;
        }
        steps
    }
}

fn failed_frame(session: &mut Session, of: MessageId) -> Vec<Step> {
    Message::photos_failed(of)
        .and_then(|message| session.send(&message))
        .map(|frame| vec![Step::Send { frame }])
        .unwrap_or_default()
}

struct State {
    link: Link,
    photos: PhotoShare,
    files: PhoneFiles,
    clipboard: PhoneClipboard,
    unacknowledged: VecDeque<Message>,
    icons: HashMap<String, Vec<u8>>,
    can_dismiss: bool,
    desktop_pulls_notifications: bool,
    notification_pull: Option<MessageId>,
    replies_allowed: bool,
    replyable: HashMap<String, i64>,
    desktop_can_reply: bool,
    reply_requests: VecDeque<MessageId>,
    desktop_shows_icons: bool,
    icons_sent: HashSet<String>,
    calls: Vec<CallEntry>,
    desktop_shows_calls: bool,
    calls_sent: HashSet<String>,
    colors: Option<Vec<u32>>,
    desktop_shows_colors: bool,
    phone_status: Option<PhoneStatus>,
    desktop_shows_status: bool,
    find: FindState,
    desktop_can_ring: bool,
    desktop_can_locate: bool,
    location_request: Option<MessageId>,
    media: Option<MediaState>,
    desktop_can_control_media: bool,
    media_progress: Option<(MediaProgress, Instant)>,
    media_cover: Option<Vec<u8>>,
    desktop_shows_player: bool,
    media_volume: Option<MediaVolume>,
    desktop_can_set_volume: bool,
    dnd: DndState,
    desktop_can_dnd: bool,
    call: CallState,
    desktop_can_control_calls: bool,
    screen: ScreenState,
    desktop_shows_screen: bool,
    desktop_controls_screen: bool,
    typing_offered: bool,
    desktop_types: bool,
    desktop_plays_video: bool,
    sound_allowed: bool,
    desktop_plays_sound: bool,
    sound_playing: bool,
    desktop_hears_phone: bool,
    receives_text: bool,
    desktop_shares_text: bool,
    texts_to_show: VecDeque<MessageId>,
    texts_sent: VecDeque<(MessageId, u64)>,
}

impl State {
    fn shares_screen(&self) -> bool {
        self.screen.allowed && self.screen.status == ScreenStatus::Live
    }

    fn shares_sound(&self) -> bool {
        let with_screen = self.desktop_plays_sound && self.sound_allowed && self.shares_screen();
        let alone = self.desktop_hears_phone && self.sound_playing;
        with_screen || alone
    }
}

fn icon_frame(
    session: &mut Session,
    app: &str,
    icons: &HashMap<String, Vec<u8>>,
    sent: &mut HashSet<String>,
) -> Option<Step> {
    let png = icons.get(app)?;
    if sent.contains(app) {
        return None;
    }
    let message = Message::app_icon(app.to_string(), png).ok()?;
    let frame = session.send(&message).ok()?;
    sent.insert(app.to_string());
    Some(Step::Send { frame })
}

fn replyable_frame(session: &mut Session, key: &str, time: i64, replyable: bool) -> Option<Step> {
    let message = Message::notification_replyable(key.to_owned(), time, replyable).ok()?;
    let frame = session.send(&message).ok()?;
    Some(Step::Send { frame })
}

fn replied_frame(session: &mut Session, of: MessageId, result: ReplyResult) -> Option<Step> {
    let message = Message::notification_replied(of, result).ok()?;
    let frame = session.send(&message).ok()?;
    Some(Step::Send { frame })
}

fn call_frame(
    session: &mut Session,
    entry: &CallEntry,
    sent: &mut HashSet<String>,
) -> Option<Step> {
    if sent.contains(&entry.key) {
        return None;
    }
    let message = Message::call_logged(entry.clone()).ok()?;
    let frame = session.send(&message).ok()?;
    sent.insert(entry.key.clone());
    Some(Step::Send { frame })
}

fn color_frame(session: &mut Session, colors: &[u32]) -> Option<Step> {
    let message = Message::phone_colors(colors.to_vec()).ok()?;
    let frame = session.send(&message).ok()?;
    Some(Step::Send { frame })
}

fn status_frame(session: &mut Session, status: &PhoneStatus) -> Option<Step> {
    let message = Message::phone_status(status.clone()).ok()?;
    let frame = session.send(&message).ok()?;
    Some(Step::Send { frame })
}

fn find_frame(session: &mut Session, state: FindState) -> Option<Step> {
    let message = Message::phone_find(state).ok()?;
    let frame = session.send(&message).ok()?;
    Some(Step::Send { frame })
}

fn location_frame(session: &mut Session, of: MessageId, fix: Option<LocationFix>) -> Option<Step> {
    let message = Message::phone_location(of, fix).ok()?;
    let frame = session.send(&message).ok()?;
    Some(Step::Send { frame })
}

fn dnd_frame(session: &mut Session, state: DndState) -> Option<Step> {
    let message = Message::dnd_state(state).ok()?;
    let frame = session.send(&message).ok()?;
    Some(Step::Send { frame })
}

fn media_frame(session: &mut Session, state: Option<MediaState>) -> Option<Step> {
    let message = Message::media_state(state).ok()?;
    let frame = session.send(&message).ok()?;
    Some(Step::Send { frame })
}

fn volume_frame(session: &mut Session, volume: Option<MediaVolume>) -> Option<Step> {
    let message = Message::media_volume(volume).ok()?;
    let frame = session.send(&message).ok()?;
    Some(Step::Send { frame })
}

fn current_progress(progress: &Option<(MediaProgress, Instant)>) -> Option<MediaProgress> {
    progress.as_ref().map(|(progress, since)| {
        let passed = u64::try_from(since.elapsed().as_millis()).unwrap_or(u64::MAX);
        progress.after(passed)
    })
}

fn progress_frame(session: &mut Session, progress: Option<MediaProgress>) -> Option<Step> {
    let message = Message::media_progress(progress).ok()?;
    let frame = session.send(&message).ok()?;
    Some(Step::Send { frame })
}

fn cover_frame(session: &mut Session, player: u32, cover: Option<&[u8]>) -> Option<Step> {
    let message = Message::media_cover(player, cover).ok()?;
    let frame = session.send(&message).ok()?;
    Some(Step::Send { frame })
}

fn text_state_frame(session: &mut Session, receive: bool) -> Option<Step> {
    let message = Message::text_state(receive).ok()?;
    let frame = session.send(&message).ok()?;
    Some(Step::Send { frame })
}

fn text_received_frame(session: &mut Session, of: MessageId, accepted: bool) -> Option<Step> {
    let message = Message::text_received(of, accepted).ok()?;
    let frame = session.send(&message).ok()?;
    Some(Step::Send { frame })
}

fn call_state_frame(session: &mut Session, state: CallState) -> Option<Step> {
    let message = Message::call_state(state).ok()?;
    let frame = session.send(&message).ok()?;
    Some(Step::Send { frame })
}

fn screen_state_frame(session: &mut Session, state: ScreenState) -> Option<Step> {
    let message = Message::screen_state(state).ok()?;
    let frame = session.send(&message).ok()?;
    Some(Step::Send { frame })
}

fn sound_state_frame(session: &mut Session, allowed: bool) -> Option<Step> {
    let message = Message::sound_state(allowed).ok()?;
    let frame = session.send(&message).ok()?;
    Some(Step::Send { frame })
}

fn sound_playing_frame(session: &mut Session, playing: bool) -> Option<Step> {
    let message = Message::sound_playing(playing).ok()?;
    let frame = session.send(&message).ok()?;
    Some(Step::Send { frame })
}

fn announced_name(features: &[String]) -> Option<String> {
    let name = features
        .iter()
        .find_map(|feature| feature.strip_prefix(NAME_PREFIX))?
        .trim();
    let plain =
        !name.is_empty() && name.len() <= MAX_ANNOUNCED_NAME && !name.chars().any(char::is_control);
    plain.then(|| name.to_owned())
}

const FEATURES: &[&str] = &[
    ICONS,
    CALLS,
    COLORS,
    PHONE_STATUS,
    DISMISS,
    NOTIFICATION_PULL,
    REPLY,
    RING,
    LOCATION,
    MEDIA,
    DND,
    SCREEN,
    SCREEN_CONTROL,
    SHARE_TEXT,
    PHOTOS,
    CALL_CONTROL,
    SCREEN_VIDEO,
    FILES,
    SCREEN_TYPING,
    SCREEN_SOUND,
    CLIPBOARD,
    PHONE_SOUND,
    MEDIA_VOLUME,
    MEDIA_PLAYER,
];

fn newly(agreed: &mut bool, features: &[String], name: &str) -> bool {
    let added = !*agreed && features.iter().any(|feature| feature == name);
    *agreed |= added;
    added
}

fn secure(
    initiator: Initiator,
    reply: &[u8],
    unacknowledged: &VecDeque<Message>,
    typing_offered: bool,
) -> Result<(Session, Vec<Step>), Error> {
    let mut session = initiator.finish(reply)?;
    let mut steps = Vec::new();
    let features: Vec<&str> = FEATURES
        .iter()
        .copied()
        .filter(|feature| typing_offered || *feature != SCREEN_TYPING)
        .collect();
    for hello in Message::hellos(&features)? {
        steps.push(Step::Send {
            frame: session.send(&hello)?,
        });
    }
    for message in unacknowledged {
        steps.push(Step::Send {
            frame: session.send(message)?,
        });
    }
    steps.push(Step::Changed {
        state: LinkState::Secured,
    });
    Ok((session, steps))
}

#[derive(uniffi::Object)]
pub struct PhoneChannel {
    code: PairingCode,
    keys: KeyPair,
    state: Mutex<State>,
}

fn bytes(value: Vec<u8>) -> Result<[u8; 32], Error> {
    value.try_into().map_err(|_| Error::InvalidCode)
}

fn waiting() -> Vec<Step> {
    vec![Step::Changed {
        state: LinkState::WaitingForDesktop,
    }]
}

#[uniffi::export]
impl PhoneChannel {
    #[uniffi::constructor]
    pub fn new(
        code: String,
        private_key: Vec<u8>,
        public_key: Vec<u8>,
    ) -> Result<Arc<Self>, Error> {
        Ok(Arc::new(Self {
            code: PairingCode::parse(&code)?,
            keys: KeyPair::from_parts(
                Secret::from_bytes(bytes(private_key)?),
                PublicKey::from_bytes(bytes(public_key)?),
            ),
            state: Mutex::new(State {
                link: Link::Idle,
                photos: PhotoShare::default(),
                files: PhoneFiles::default(),
                clipboard: PhoneClipboard::default(),
                unacknowledged: VecDeque::new(),
                icons: HashMap::new(),
                can_dismiss: false,
                desktop_pulls_notifications: false,
                notification_pull: None,
                replies_allowed: false,
                replyable: HashMap::new(),
                desktop_can_reply: false,
                reply_requests: VecDeque::new(),
                desktop_shows_icons: false,
                icons_sent: HashSet::new(),
                calls: Vec::new(),
                desktop_shows_calls: false,
                calls_sent: HashSet::new(),
                colors: None,
                desktop_shows_colors: false,
                phone_status: None,
                desktop_shows_status: false,
                find: FindState::default(),
                desktop_can_ring: false,
                desktop_can_locate: false,
                location_request: None,
                media: None,
                media_volume: None,
                desktop_can_set_volume: false,
                desktop_can_control_media: false,
                media_progress: None,
                media_cover: None,
                desktop_shows_player: false,
                dnd: DndState::default(),
                desktop_can_dnd: false,
                call: CallState::default(),
                desktop_can_control_calls: false,
                screen: ScreenState::default(),
                desktop_shows_screen: false,
                desktop_controls_screen: false,
                typing_offered: false,
                desktop_types: false,
                desktop_plays_video: false,
                sound_allowed: false,
                desktop_plays_sound: false,
                sound_playing: false,
                desktop_hears_phone: false,
                receives_text: false,
                desktop_shares_text: false,
                texts_to_show: VecDeque::new(),
                texts_sent: VecDeque::new(),
            }),
        }))
    }

    pub fn relay_url(&self) -> String {
        self.code.relay.clone()
    }

    pub fn join_request(&self) -> String {
        self.state().link = Link::Idle;
        serde_json::to_string(&ClientRequest::Join {
            version: PROTOCOL_VERSION,
            role: Role::Phone,
            channel: self.code.channel,
            token: self.code.token.clone(),
        })
        .expect("plain struct")
    }

    pub fn received_text(&self, text: String) -> Vec<Step> {
        match serde_json::from_str(&text) {
            Ok(RelayEvent::Joined { peer_present: true } | RelayEvent::Peer { present: true }) => {
                self.greet()
            }
            Ok(
                RelayEvent::Joined {
                    peer_present: false,
                }
                | RelayEvent::Peer { present: false },
            ) => {
                self.state().link = Link::Idle;
                waiting()
            }
            Ok(RelayEvent::Error {
                reason: Refusal::Refused | Refusal::Version,
            }) => vec![Step::Changed {
                state: LinkState::Refused,
            }],
            _ => vec![Step::Reconnect],
        }
    }

    pub fn received_frame(&self, frame: Vec<u8>) -> Vec<Step> {
        let mut state = self.state();
        match std::mem::replace(&mut state.link, Link::Idle) {
            Link::Idle => vec![Step::Reconnect],
            Link::Greeting(initiator) => match secure(
                *initiator,
                &frame,
                &state.unacknowledged,
                state.typing_offered,
            ) {
                Ok((session, steps)) => {
                    state.can_dismiss = false;
                    state.desktop_pulls_notifications = false;
                    state.notification_pull = None;
                    state.desktop_can_reply = false;
                    state.reply_requests.clear();
                    state.desktop_shows_icons = false;
                    state.icons_sent.clear();
                    state.desktop_shows_calls = false;
                    state.calls_sent.clear();
                    state.desktop_shows_colors = false;
                    state.desktop_shows_status = false;
                    state.desktop_can_ring = false;
                    state.desktop_can_locate = false;
                    state.location_request = None;
                    state.desktop_can_control_media = false;
                    state.desktop_shows_player = false;
                    state.desktop_can_set_volume = false;
                    state.desktop_can_dnd = false;
                    state.desktop_can_control_calls = false;
                    state.desktop_shows_screen = false;
                    state.desktop_controls_screen = false;
                    state.desktop_types = false;
                    state.desktop_plays_video = false;
                    state.desktop_plays_sound = false;
                    state.desktop_hears_phone = false;
                    state.desktop_shares_text = false;
                    state.texts_to_show.clear();
                    state.texts_sent.clear();
                    state.photos.wanted = false;
                    state.photos.forget();
                    state.files.disconnected();
                    state.clipboard.disconnected();
                    state.link = Link::Secured(Box::new(session));
                    steps
                }
                Err(_) => vec![Step::Reconnect],
            },
            Link::Secured(mut session) => match session.receive(&frame) {
                Ok(Message::Ack { of, .. }) => {
                    state.unacknowledged.retain(|message| *message.id() != of);
                    state.link = Link::Secured(session);
                    let sent = state.texts_sent.iter().position(|(id, _)| *id == of);
                    sent.and_then(|at| state.texts_sent.remove(at))
                        .map(|(_, token)| Step::TextDelivered { token })
                        .into_iter()
                        .collect()
                }
                Ok(Message::TextSend { id, text }) if state.desktop_shares_text => {
                    let steps = if state.receives_text {
                        let request = id.as_str().to_owned();
                        state.texts_to_show.push_back(id);
                        if state.texts_to_show.len() > PENDING_TEXTS {
                            state.texts_to_show.pop_front();
                        }
                        vec![Step::ShowText { request, text }]
                    } else {
                        text_received_frame(&mut session, id, false)
                            .into_iter()
                            .collect()
                    };
                    state.link = Link::Secured(session);
                    steps
                }
                Ok(Message::NotificationDismiss { items, .. }) if state.can_dismiss => {
                    state.link = Link::Secured(session);
                    vec![Step::Dismiss { items }]
                }
                Ok(Message::NotificationsPull { id }) if state.desktop_pulls_notifications => {
                    let request = id.as_str().to_owned();
                    state.notification_pull = Some(id);
                    state.link = Link::Secured(session);
                    vec![Step::PullNotifications { request }]
                }
                Ok(Message::NotificationReply {
                    id,
                    key,
                    time,
                    text,
                }) if state.desktop_can_reply => {
                    let refusal = if !state.replies_allowed {
                        Some(ReplyResult::Off)
                    } else if state.replyable.get(&key) != Some(&time) {
                        Some(ReplyResult::Gone)
                    } else {
                        None
                    };
                    let steps = match refusal {
                        Some(result) => replied_frame(&mut session, id, result)
                            .into_iter()
                            .collect(),
                        None => {
                            let request = id.as_str().to_owned();
                            state.reply_requests.push_back(id);
                            if state.reply_requests.len() > PENDING_REPLIES {
                                state.reply_requests.pop_front();
                            }
                            vec![Step::Reply {
                                request,
                                key,
                                time,
                                text,
                            }]
                        }
                    };
                    state.link = Link::Secured(session);
                    steps
                }
                Ok(Message::PhoneRing { ring, .. }) if state.desktop_can_ring => {
                    state.link = Link::Secured(session);
                    if ring && !state.find.ring {
                        Vec::new()
                    } else {
                        vec![Step::Ring { ring }]
                    }
                }
                Ok(Message::PhoneLocate { id }) if state.desktop_can_locate => {
                    let steps = if state.find.location {
                        let request = id.as_str().to_owned();
                        state.location_request = Some(id);
                        vec![Step::Locate { request }]
                    } else {
                        location_frame(&mut session, id, None).into_iter().collect()
                    };
                    state.link = Link::Secured(session);
                    steps
                }
                Ok(Message::MediaControl {
                    session: target,
                    action,
                    ..
                }) => {
                    state.link = Link::Secured(session);
                    if state.desktop_can_control_media
                        && state
                            .media
                            .as_ref()
                            .is_some_and(|m| m.permits(target, action))
                    {
                        vec![Step::MediaControl {
                            session: target,
                            action,
                        }]
                    } else {
                        Vec::new()
                    }
                }
                Ok(Message::MediaSetVolume {
                    session: target,
                    level,
                    ..
                }) => {
                    state.link = Link::Secured(session);
                    let playing = state.media.as_ref().map(|media| media.session);
                    if state.desktop_can_set_volume
                        && playing == Some(target)
                        && state
                            .media_volume
                            .is_some_and(|volume| volume.permits(target, level))
                    {
                        vec![Step::SetMediaVolume {
                            session: target,
                            level,
                        }]
                    } else {
                        Vec::new()
                    }
                }
                Ok(Message::MediaSeek {
                    session: target,
                    position,
                    ..
                }) => {
                    state.link = Link::Secured(session);
                    let permitted = state.desktop_shows_player
                        && state
                            .media_progress
                            .as_ref()
                            .is_some_and(|(progress, _)| progress.permits(target, position));
                    permitted
                        .then_some(Step::MediaSeek {
                            session: target,
                            position,
                        })
                        .into_iter()
                        .collect()
                }
                Ok(Message::DndSet { on, .. }) if state.desktop_can_dnd => {
                    state.link = Link::Secured(session);
                    if !state.dnd.available || (!on && state.dnd.on && !state.dnd.can_turn_off) {
                        Vec::new()
                    } else {
                        vec![Step::SetDnd { on }]
                    }
                }
                Ok(Message::CallControl { call, action, .. })
                    if state.desktop_can_control_calls =>
                {
                    state.link = Link::Secured(session);
                    if state.call.permits(call, action) {
                        vec![Step::CallControl { call, action }]
                    } else {
                        Vec::new()
                    }
                }
                Ok(Message::ScreenStart { .. }) if state.desktop_shows_screen => {
                    state.link = Link::Secured(session);
                    if state.screen.allowed {
                        vec![Step::StartScreen]
                    } else {
                        Vec::new()
                    }
                }
                Ok(Message::ScreenStop { .. }) if state.desktop_shows_screen => {
                    state.link = Link::Secured(session);
                    vec![Step::StopScreen]
                }
                Ok(Message::ScreenSeen { frame_id, .. }) if state.desktop_plays_video => {
                    state.link = Link::Secured(session);
                    if state.shares_screen() {
                        vec![Step::ScreenSeen { frame_id }]
                    } else {
                        Vec::new()
                    }
                }
                Ok(Message::ScreenRefresh { .. }) if state.desktop_plays_video => {
                    state.link = Link::Secured(session);
                    if state.shares_screen() {
                        vec![Step::RefreshScreen]
                    } else {
                        Vec::new()
                    }
                }
                Ok(Message::ScreenControl { control, .. })
                    if state.desktop_controls_screen
                        && (state.desktop_types || !control.types()) =>
                {
                    state.link = Link::Secured(session);
                    if state.screen.allowed
                        && state.screen.status == ScreenStatus::Live
                        && state.screen.can_control
                    {
                        vec![Step::ScreenControl { control }]
                    } else {
                        Vec::new()
                    }
                }
                Ok(Message::PhotosPull { id }) if state.photos.wanted => {
                    let steps = if state.photos.available {
                        let request = id.as_str().to_owned();
                        state.photos.pull = Some(id);
                        vec![Step::PullPhotos { request }]
                    } else {
                        Message::photos_complete(id, false)
                            .and_then(|message| session.send(&message))
                            .map(|frame| vec![Step::Send { frame }])
                            .unwrap_or_default()
                    };
                    state.link = Link::Secured(session);
                    steps
                }
                Ok(Message::PhotosGet {
                    id,
                    photo,
                    from,
                    count,
                }) if state.photos.wanted => {
                    let read = PhotoRead {
                        request: id,
                        photo,
                        from,
                        count,
                    };
                    let cached = state
                        .photos
                        .cache
                        .as_ref()
                        .is_some_and(|(id, _)| *id == photo);
                    let steps = if !state.photos.available {
                        failed_frame(&mut session, read.request)
                    } else if cached {
                        state.photos.read = None;
                        state.photos.window(&mut session, read)
                    } else {
                        let request = read.request.as_str().to_owned();
                        state.photos.cache = None;
                        state.photos.read = Some(read);
                        vec![Step::ReadPhoto { request, photo }]
                    };
                    state.link = Link::Secured(session);
                    steps
                }
                Ok(
                    message @ (Message::FileOffer { .. }
                    | Message::FileGet { .. }
                    | Message::FileChunk { .. }
                    | Message::FileDigest { .. }
                    | Message::FileEnd { .. }),
                ) if state.files.is_agreed() => {
                    let steps = state.files.receive(&mut session, message);
                    state.link = Link::Secured(session);
                    steps
                }
                Ok(message @ (Message::ClipboardState { .. } | Message::ClipboardText { .. }))
                    if state.clipboard.is_agreed() =>
                {
                    state.link = Link::Secured(session);
                    state.clipboard.receive(message).into_iter().collect()
                }
                Ok(Message::Welcome { features, .. }) => {
                    let State {
                        unacknowledged,
                        can_dismiss,
                        desktop_pulls_notifications,
                        replies_allowed,
                        replyable,
                        desktop_can_reply,
                        icons,
                        desktop_shows_icons,
                        icons_sent,
                        calls,
                        desktop_shows_calls,
                        calls_sent,
                        colors,
                        desktop_shows_colors,
                        phone_status,
                        desktop_shows_status,
                        find,
                        desktop_can_ring,
                        desktop_can_locate,
                        dnd,
                        media,
                        desktop_can_control_media,
                        media_volume,
                        desktop_can_set_volume,
                        media_progress,
                        media_cover,
                        desktop_shows_player,
                        desktop_can_dnd,
                        call,
                        desktop_can_control_calls,
                        screen,
                        desktop_shows_screen,
                        desktop_controls_screen,
                        typing_offered,
                        desktop_types,
                        desktop_plays_video,
                        sound_allowed,
                        desktop_plays_sound,
                        sound_playing,
                        desktop_hears_phone,
                        receives_text,
                        desktop_shares_text,
                        photos,
                        files,
                        clipboard,
                        ..
                    } = &mut *state;
                    newly(can_dismiss, &features, DISMISS);
                    newly(desktop_pulls_notifications, &features, NOTIFICATION_PULL);
                    let mut steps = Vec::new();
                    if let Some(name) = announced_name(&features) {
                        steps.push(Step::Named { name });
                    }
                    if newly(desktop_shows_icons, &features, ICONS) {
                        for message in unacknowledged.iter() {
                            if let Message::NotificationPosted { app, .. } = message {
                                steps.extend(icon_frame(&mut session, app, icons, icons_sent));
                            }
                        }
                    }
                    if newly(desktop_can_reply, &features, REPLY) && *replies_allowed {
                        for (key, time) in replyable.iter() {
                            steps.extend(replyable_frame(&mut session, key, *time, true));
                        }
                    }
                    if newly(desktop_shows_calls, &features, CALLS) {
                        for entry in calls.iter() {
                            steps.extend(call_frame(&mut session, entry, calls_sent));
                        }
                    }
                    if newly(desktop_shows_colors, &features, COLORS)
                        && let Some(colors) = colors
                    {
                        steps.extend(color_frame(&mut session, colors));
                    }
                    if newly(desktop_shows_status, &features, PHONE_STATUS)
                        && let Some(status) = phone_status
                    {
                        steps.extend(status_frame(&mut session, status));
                    }
                    let rings = newly(desktop_can_ring, &features, RING);
                    let locates = newly(desktop_can_locate, &features, LOCATION);
                    if rings || locates {
                        steps.extend(find_frame(&mut session, *find));
                    }
                    if newly(desktop_can_control_media, &features, MEDIA) && media.is_some() {
                        steps.extend(media_frame(&mut session, media.clone()));
                    }
                    if *desktop_can_control_media
                        && newly(desktop_can_set_volume, &features, MEDIA_VOLUME)
                        && media_volume.is_some()
                    {
                        steps.extend(volume_frame(&mut session, *media_volume));
                    }
                    if *desktop_can_control_media
                        && newly(desktop_shows_player, &features, MEDIA_PLAYER)
                        && let Some(player) = media
                    {
                        let progress = current_progress(media_progress);
                        if progress.is_some() {
                            steps.extend(progress_frame(&mut session, progress));
                        }
                        if media_cover.is_some() {
                            let cover = media_cover.as_deref();
                            steps.extend(cover_frame(&mut session, player.session, cover));
                        }
                    }
                    if newly(desktop_can_dnd, &features, DND) {
                        steps.extend(dnd_frame(&mut session, *dnd));
                    }
                    if newly(desktop_can_control_calls, &features, CALL_CONTROL) {
                        steps.extend(call_state_frame(&mut session, call.clone()));
                    }
                    let shows_screen = newly(desktop_shows_screen, &features, SCREEN);
                    if *desktop_shows_screen {
                        newly(desktop_controls_screen, &features, SCREEN_CONTROL);
                        newly(desktop_plays_video, &features, SCREEN_VIDEO);
                    }
                    if *typing_offered {
                        newly(desktop_types, &features, SCREEN_TYPING);
                    }
                    if shows_screen {
                        steps.extend(screen_state_frame(&mut session, *screen));
                    }
                    if *desktop_plays_video && newly(desktop_plays_sound, &features, SCREEN_SOUND) {
                        steps.extend(sound_state_frame(&mut session, *sound_allowed));
                    }
                    if newly(desktop_hears_phone, &features, PHONE_SOUND) && *sound_playing {
                        steps.extend(sound_playing_frame(&mut session, true));
                    }
                    if newly(desktop_shares_text, &features, SHARE_TEXT) {
                        steps.extend(text_state_frame(&mut session, *receives_text));
                    }
                    if newly(&mut photos.wanted, &features, PHOTOS) && photos.available {
                        steps.extend(photos.state_frame(&mut session));
                    }
                    if !files.is_agreed() && features.iter().any(|feature| feature == FILES) {
                        steps.extend(files.agree(&mut session));
                    }
                    if !clipboard.is_agreed() && features.iter().any(|name| name == CLIPBOARD) {
                        steps.push(clipboard.agree(&mut session));
                    }
                    state.link = Link::Secured(session);
                    steps
                }
                _ => vec![Step::Reconnect],
            },
        }
    }

    pub fn set_icon(&self, app: String, png: Vec<u8>) {
        if png.len() > MAX_ICON {
            return;
        }
        let app = Message::app_name(app);
        let mut state = self.state();
        if state.icons.get(&app) != Some(&png) {
            state.icons_sent.remove(&app);
            state.icons.insert(app, png);
        }
    }

    pub fn set_calls(&self, mut calls: Vec<CallEntry>) -> Vec<Step> {
        calls.truncate(MAX_CALLS);
        calls.retain(|entry| entry.key.len() <= MAX_KEY);
        let mut state = self.state();
        let State {
            link,
            calls: cached,
            desktop_shows_calls,
            calls_sent,
            ..
        } = &mut *state;
        *cached = calls;
        calls_sent.retain(|key| cached.iter().any(|entry| &entry.key == key));
        let Link::Secured(session) = link else {
            return Vec::new();
        };
        if !*desktop_shows_calls {
            return Vec::new();
        }
        let mut steps = Vec::new();
        for entry in cached.iter() {
            steps.extend(call_frame(session, entry, calls_sent));
        }
        steps
    }

    pub fn set_colors(&self, mut colors: Vec<u32>) -> Vec<Step> {
        colors.truncate(MAX_COLORS);
        let mut state = self.state();
        if state.colors.as_ref() == Some(&colors) {
            return Vec::new();
        }
        state.colors = Some(colors.clone());
        let shows = state.desktop_shows_colors;
        match &mut state.link {
            Link::Secured(session) if shows => color_frame(session, &colors).into_iter().collect(),
            _ => Vec::new(),
        }
    }

    pub fn set_phone_status(&self, status: PhoneStatus) -> Vec<Step> {
        let status = status.fit();
        let mut state = self.state();
        if !status.is_valid() || state.phone_status.as_ref() == Some(&status) {
            return Vec::new();
        }
        state.phone_status = Some(status.clone());
        let wanted = state.desktop_shows_status;
        match &mut state.link {
            Link::Secured(session) if wanted => {
                status_frame(session, &status).into_iter().collect()
            }
            _ => Vec::new(),
        }
    }

    pub fn set_find(&self, find: FindState) -> Vec<Step> {
        let mut state = self.state();
        if state.find == find {
            return Vec::new();
        }
        state.find = find;
        let wanted = state.desktop_can_ring || state.desktop_can_locate;
        match &mut state.link {
            Link::Secured(session) if wanted => find_frame(session, find).into_iter().collect(),
            _ => Vec::new(),
        }
    }

    pub fn set_media(&self, state: Option<MediaState>) -> Vec<Step> {
        let media = state.map(MediaState::fit).filter(MediaState::is_valid);
        let mut state = self.state();
        if state.media == media {
            return Vec::new();
        }
        let (before, now) = (state.media.as_ref(), media.as_ref());
        if before.map(|media| media.session) != now.map(|media| media.session) {
            state.media_progress = None;
            state.media_cover = None;
        } else if before
            .zip(now)
            .is_some_and(|(before, now)| !before.same_track(now))
        {
            state.media_cover = None;
        }
        state.media = media.clone();
        let wanted = state.desktop_can_control_media;
        match &mut state.link {
            Link::Secured(session) if wanted => media_frame(session, media).into_iter().collect(),
            _ => Vec::new(),
        }
    }

    pub fn set_media_progress(&self, progress: Option<MediaProgress>) -> Vec<Step> {
        let mut state = self.state();
        let player = state.media.as_ref().map(|media| media.session);
        let progress = progress
            .map(MediaProgress::fit)
            .filter(|progress| progress.is_valid() && Some(progress.session) == player);
        let expected = current_progress(&state.media_progress);
        let unchanged = match (&progress, &expected) {
            (Some(progress), Some(expected)) => progress.follows(expected),
            (None, None) => true,
            _ => false,
        };
        if unchanged {
            return Vec::new();
        }
        state.media_progress = progress.map(|progress| (progress, Instant::now()));
        let wanted = state.desktop_shows_player;
        match &mut state.link {
            Link::Secured(session) if wanted => {
                progress_frame(session, progress).into_iter().collect()
            }
            _ => Vec::new(),
        }
    }

    pub fn set_media_cover(&self, session: u32, cover: Option<Vec<u8>>) -> Vec<Step> {
        let mut state = self.state();
        let cover = cover.filter(|data| is_cover(data));
        if state.media.as_ref().is_none_or(|m| m.session != session) || state.media_cover == cover {
            return Vec::new();
        }
        state.media_cover = cover.clone();
        let wanted = state.desktop_shows_player;
        match &mut state.link {
            Link::Secured(link) if wanted => cover_frame(link, session, cover.as_deref())
                .into_iter()
                .collect(),
            _ => Vec::new(),
        }
    }

    pub fn set_media_volume(&self, volume: Option<MediaVolume>) -> Vec<Step> {
        let volume = volume.filter(MediaVolume::is_valid);
        let mut state = self.state();
        if state.media_volume == volume {
            return Vec::new();
        }
        state.media_volume = volume;
        let wanted = state.desktop_can_set_volume;
        match &mut state.link {
            Link::Secured(session) if wanted => volume_frame(session, volume).into_iter().collect(),
            _ => Vec::new(),
        }
    }

    pub fn set_dnd(&self, dnd: DndState) -> Vec<Step> {
        let mut state = self.state();
        if state.dnd == dnd {
            return Vec::new();
        }
        state.dnd = dnd;
        let wanted = state.desktop_can_dnd;
        match &mut state.link {
            Link::Secured(session) if wanted => dnd_frame(session, dnd).into_iter().collect(),
            _ => Vec::new(),
        }
    }

    pub fn set_text_receive(&self, receive: bool) -> Vec<Step> {
        let mut state = self.state();
        if state.receives_text == receive {
            return Vec::new();
        }
        state.receives_text = receive;
        if !receive {
            state.texts_to_show.clear();
        }
        let wanted = state.desktop_shares_text;
        match &mut state.link {
            Link::Secured(session) if wanted => {
                text_state_frame(session, receive).into_iter().collect()
            }
            _ => Vec::new(),
        }
    }

    pub fn set_call(&self, call: CallState) -> Vec<Step> {
        let call = call.fit();
        let mut state = self.state();
        if !call.is_valid() || state.call == call {
            return Vec::new();
        }
        state.call = call.clone();
        let wanted = state.desktop_can_control_calls;
        match &mut state.link {
            Link::Secured(session) if wanted => {
                call_state_frame(session, call).into_iter().collect()
            }
            _ => Vec::new(),
        }
    }

    pub fn text_shown(&self, request: String, shown: bool) -> Vec<Step> {
        let mut state = self.state();
        let State {
            link,
            texts_to_show,
            ..
        } = &mut *state;
        let Link::Secured(session) = link else {
            return Vec::new();
        };
        let at = texts_to_show.iter().position(|id| id.as_str() == request);
        let Some(id) = at.and_then(|at| texts_to_show.remove(at)) else {
            return Vec::new();
        };
        text_received_frame(session, id, shown)
            .into_iter()
            .collect()
    }

    pub fn share_text(&self, token: u64, text: String) -> Vec<Step> {
        let mut state = self.state();
        let State {
            link,
            desktop_shares_text,
            texts_sent,
            ..
        } = &mut *state;
        let Link::Secured(session) = link else {
            return Vec::new();
        };
        if !*desktop_shares_text {
            return Vec::new();
        }
        let Ok(message) = Message::text_shared(text) else {
            return Vec::new();
        };
        let Ok(frame) = session.send(&message) else {
            return Vec::new();
        };
        texts_sent.push_back((message.id().clone(), token));
        if texts_sent.len() > PENDING_TEXTS {
            texts_sent.pop_front();
        }
        vec![Step::Send { frame }]
    }

    pub fn set_clipboard(&self, state: ClipboardState) -> Vec<Step> {
        self.clipboard(|clipboard, session| clipboard.set(session, state))
    }

    pub fn share_clipboard(&self, text: String) -> Vec<Step> {
        self.clipboard(|clipboard, session| clipboard.share(session, &text))
    }

    pub fn offer_typing(&self, available: bool) {
        self.state().typing_offered = available;
    }

    pub fn set_screen(&self, screen: ScreenState) -> Vec<Step> {
        if !screen.is_valid() {
            return Vec::new();
        }
        let mut state = self.state();
        if state.screen == screen {
            return Vec::new();
        }
        state.screen = screen;
        let wanted = state.desktop_shows_screen;
        match &mut state.link {
            Link::Secured(session) if wanted => {
                screen_state_frame(session, screen).into_iter().collect()
            }
            _ => Vec::new(),
        }
    }

    pub fn send_screen_frame(
        &self,
        frame_id: u32,
        width: u16,
        height: u16,
        jpeg: Vec<u8>,
    ) -> Vec<Step> {
        if !(2..=MAX_SCREEN_DIMENSION).contains(&width)
            || !(2..=MAX_SCREEN_DIMENSION).contains(&height)
            || jpeg.len() < JPEG_SOI.len()
            || jpeg.len() > MAX_SCREEN_FRAME_BYTES
            || !jpeg.starts_with(JPEG_SOI)
        {
            return Vec::new();
        }
        let mut state = self.state();
        let State {
            link,
            screen,
            desktop_shows_screen,
            ..
        } = &mut *state;
        if !*desktop_shows_screen || !screen.allowed || screen.status != ScreenStatus::Live {
            return Vec::new();
        }
        let Link::Secured(session) = link else {
            return Vec::new();
        };
        let chunks: Vec<&[u8]> = jpeg.chunks(MAX_SCREEN_CHUNK).collect();
        if chunks.is_empty() || chunks.len() > MAX_SCREEN_CHUNKS as usize {
            return Vec::new();
        }
        let total = chunks.len() as u16;
        let mut steps = Vec::with_capacity(chunks.len());
        for (index, slice) in chunks.into_iter().enumerate() {
            let Ok(message) = Message::screen_frame(ScreenFrameChunk {
                frame_id,
                chunk: index as u16,
                total,
                width,
                height,
                data: slice.to_vec(),
            }) else {
                return Vec::new();
            };
            let Ok(frame) = session.send(&message) else {
                return Vec::new();
            };
            steps.push(Step::Send { frame });
        }
        steps
    }

    pub fn desktop_plays_video(&self) -> bool {
        self.state().desktop_plays_video
    }

    pub fn send_screen_video(
        &self,
        frame_id: u32,
        width: u16,
        height: u16,
        key: bool,
        data: Vec<u8>,
    ) -> Vec<Step> {
        if data.len() > MAX_SCREEN_FRAME_BYTES || !starts_video(&data) {
            return Vec::new();
        }
        let mut state = self.state();
        if !state.desktop_plays_video || !state.shares_screen() {
            return Vec::new();
        }
        let Link::Secured(session) = &mut state.link else {
            return Vec::new();
        };
        let parts = data.chunks(MAX_SCREEN_CHUNK);
        let total = parts.len() as u16;
        let messages = parts
            .zip(0..total)
            .map(|(part, chunk)| {
                Message::screen_video(ScreenVideoChunk {
                    frame_id,
                    chunk,
                    total,
                    width,
                    height,
                    key,
                    data: part.to_vec(),
                })
            })
            .collect::<Result<Vec<_>, _>>();
        let frames = messages.and_then(|messages| {
            messages
                .iter()
                .map(|message| session.send(message))
                .collect::<Result<Vec<_>, _>>()
        });
        frames
            .unwrap_or_default()
            .into_iter()
            .map(|frame| Step::Send { frame })
            .collect()
    }

    pub fn allow_sound(&self, allowed: bool) -> Vec<Step> {
        let mut state = self.state();
        if state.sound_allowed == allowed {
            return Vec::new();
        }
        state.sound_allowed = allowed;
        let wanted = state.desktop_plays_sound;
        match &mut state.link {
            Link::Secured(session) if wanted => {
                sound_state_frame(session, allowed).into_iter().collect()
            }
            _ => Vec::new(),
        }
    }

    pub fn desktop_plays_sound(&self) -> bool {
        self.state().desktop_plays_sound
    }

    pub fn play_sound(&self, playing: bool) -> Vec<Step> {
        let mut state = self.state();
        if state.sound_playing == playing {
            return Vec::new();
        }
        state.sound_playing = playing;
        let wanted = state.desktop_hears_phone;
        match &mut state.link {
            Link::Secured(session) if wanted => {
                sound_playing_frame(session, playing).into_iter().collect()
            }
            _ => Vec::new(),
        }
    }

    pub fn desktop_hears_phone(&self) -> bool {
        self.state().desktop_hears_phone
    }

    pub fn send_sound(&self, packets: Vec<Vec<u8>>) -> Vec<Step> {
        let mut state = self.state();
        if !state.shares_sound() {
            return Vec::new();
        }
        let Link::Secured(session) = &mut state.link else {
            return Vec::new();
        };
        Message::sound_packets(&packets)
            .and_then(|message| session.send(&message))
            .map(|frame| vec![Step::Send { frame }])
            .unwrap_or_default()
    }

    pub fn set_photos(&self, available: bool) -> Vec<Step> {
        let mut state = self.state();
        let State { link, photos, .. } = &mut *state;
        if photos.available == available {
            return Vec::new();
        }
        photos.available = available;
        if !available {
            photos.forget();
        }
        match link {
            Link::Secured(session) if photos.wanted => {
                photos.state_frame(session).into_iter().collect()
            }
            _ => Vec::new(),
        }
    }

    pub fn photos_changed(&self) -> Vec<Step> {
        let mut state = self.state();
        let State { link, photos, .. } = &mut *state;
        match link {
            Link::Secured(session) if photos.wanted && photos.available => {
                photos.state_frame(session).into_iter().collect()
            }
            _ => Vec::new(),
        }
    }

    pub fn recent_photos(&self, request: String, recent: Option<Vec<Photo>>) -> Vec<Step> {
        let mut state = self.state();
        let State { link, photos, .. } = &mut *state;
        let Link::Secured(session) = link else {
            return Vec::new();
        };
        let Some(id) = photos.pull.take_if(|id| id.as_str() == request) else {
            return Vec::new();
        };
        let available = photos.available && recent.is_some();
        let mut steps = Vec::new();
        for photo in recent
            .into_iter()
            .flatten()
            .filter(|_| available)
            .take(MAX_PHOTOS)
        {
            let Ok(message) = Message::photos_item(id.clone(), &photo) else {
                continue;
            };
            let Ok(frame) = session.send(&message) else {
                return vec![Step::Reconnect];
            };
            steps.push(Step::Send { frame });
        }
        let Ok(frame) =
            Message::photos_complete(id, available).and_then(|message| session.send(&message))
        else {
            return vec![Step::Reconnect];
        };
        steps.push(Step::Send { frame });
        steps
    }

    pub fn photo_data(&self, request: String, data: Option<Vec<u8>>) -> Vec<Step> {
        let mut state = self.state();
        let State { link, photos, .. } = &mut *state;
        let Link::Secured(session) = link else {
            return Vec::new();
        };
        let Some(read) = photos.read.take_if(|read| read.request.as_str() == request) else {
            return Vec::new();
        };
        let Some(data) = data.filter(|data| !data.is_empty() && data.len() <= MAX_PHOTO_BYTES)
        else {
            return failed_frame(session, read.request);
        };
        photos.cache = Some((read.photo, data));
        photos.window(session, read)
    }

    pub fn allow_files(&self, allowed: bool) -> Vec<Step> {
        self.files(|files, session| files.allow(session, allowed))
    }

    pub fn takes_files(&self) -> bool {
        let state = self.state();
        matches!(state.link, Link::Secured(_)) && state.files.is_agreed()
    }

    pub fn send_file(&self, token: u64, name: String, size: u64) -> Vec<Step> {
        self.files(|files, session| files.send(session, token, &name, size))
    }

    pub fn cancel_sending(&self, token: u64) -> Vec<Step> {
        self.files(|files, session| files.cancel_sending(session, token))
    }

    pub fn file_read(&self, token: u64, offset: u64, data: Option<Vec<u8>>) -> Vec<Step> {
        self.files(|files, session| files.read(session, token, offset, data.as_deref()))
    }

    pub fn file_created(&self, file: String, problem: Option<FileResult>) -> Vec<Step> {
        self.files(|files, session| files.created(session, &file, problem))
    }

    pub fn file_written(&self, file: String, problem: Option<FileResult>) -> Vec<Step> {
        self.files(|files, session| files.written(session, &file, problem))
    }

    pub fn file_finished(&self, file: String, problem: Option<FileResult>) -> Vec<Step> {
        self.files(|files, session| files.finished(session, &file, problem))
    }

    pub fn cancel_receiving(&self, file: String) -> Vec<Step> {
        self.files(|files, session| files.cancel_receiving(session, &file))
    }

    pub fn check_files(&self) -> Vec<Step> {
        let mut state = self.state();
        let State { link, files, .. } = &mut *state;
        match link {
            Link::Secured(session) => files.check(session),
            _ => Vec::new(),
        }
    }

    pub fn located(&self, request: String, fix: Option<LocationFix>) -> Vec<Step> {
        let mut state = self.state();
        let State {
            link,
            location_request,
            find,
            ..
        } = &mut *state;
        let Link::Secured(session) = link else {
            return Vec::new();
        };
        let Some(id) = location_request.take_if(|id| id.as_str() == request) else {
            return Vec::new();
        };
        let fix = fix.filter(|fix| find.location && fix.is_valid());
        location_frame(session, id, fix).into_iter().collect()
    }

    pub fn active_notifications(
        &self,
        request: String,
        notifications: Option<Vec<Notification>>,
    ) -> Vec<Step> {
        let mut state = self.state();
        let State {
            link,
            notification_pull,
            icons,
            icons_sent,
            desktop_shows_icons,
            ..
        } = &mut *state;
        let Link::Secured(session) = link else {
            return Vec::new();
        };
        let Some(id) = notification_pull.take_if(|id| id.as_str() == request) else {
            return Vec::new();
        };
        let mut steps = Vec::new();
        let available = notifications.is_some();
        for notification in notifications
            .into_iter()
            .flatten()
            .filter(|notification| notification.key.len() <= MAX_KEY)
            .take(MAX_NOTIFICATIONS)
        {
            if *desktop_shows_icons {
                steps.extend(icon_frame(
                    session,
                    &Message::app_name(notification.app.clone()),
                    icons,
                    icons_sent,
                ));
            }
            let Ok(frame) = Message::notifications_item(id.clone(), notification)
                .and_then(|message| session.send(&message))
            else {
                return vec![Step::Reconnect];
            };
            steps.push(Step::Send { frame });
        }
        let Ok(frame) = Message::notifications_complete(id, available)
            .and_then(|message| session.send(&message))
        else {
            return vec![Step::Reconnect];
        };
        steps.push(Step::Send { frame });
        steps
    }

    pub fn notify(&self, notification: Notification) -> Vec<Step> {
        self.deliver(Message::notification_posted(notification))
    }

    pub fn remove(&self, key: String) -> Vec<Step> {
        self.state().replyable.remove(&key);
        self.deliver(Message::notification_removed(key))
    }

    pub fn allow_replies(&self, allow: bool) -> Vec<Step> {
        let mut state = self.state();
        let State {
            link,
            replies_allowed,
            replyable,
            desktop_can_reply,
            ..
        } = &mut *state;
        if *replies_allowed == allow {
            return Vec::new();
        }
        *replies_allowed = allow;
        match link {
            Link::Secured(session) if *desktop_can_reply => replyable
                .iter()
                .filter_map(|(key, time)| replyable_frame(session, key, *time, allow))
                .collect(),
            _ => Vec::new(),
        }
    }

    pub fn set_replyable(&self, key: String, time: i64, replyable: bool) -> Vec<Step> {
        if key.is_empty() || key.len() > MAX_KEY {
            return Vec::new();
        }
        let mut state = self.state();
        let State {
            link,
            replies_allowed,
            replyable: offered,
            desktop_can_reply,
            ..
        } = &mut *state;
        let changed = if replyable {
            (offered.len() < MAX_NOTIFICATIONS || offered.contains_key(&key))
                && offered.insert(key.clone(), time) != Some(time)
        } else {
            offered.remove(&key).is_some()
        };
        match link {
            Link::Secured(session) if changed && *replies_allowed && *desktop_can_reply => {
                replyable_frame(session, &key, time, replyable)
                    .into_iter()
                    .collect()
            }
            _ => Vec::new(),
        }
    }

    pub fn replied(&self, request: String, result: ReplyResult) -> Vec<Step> {
        let mut state = self.state();
        let State {
            link,
            reply_requests,
            ..
        } = &mut *state;
        let Link::Secured(session) = link else {
            return Vec::new();
        };
        let Some(id) = reply_requests
            .iter()
            .position(|id| id.as_str() == request)
            .and_then(|index| reply_requests.remove(index))
        else {
            return Vec::new();
        };
        replied_frame(session, id, result).into_iter().collect()
    }

    pub fn unacknowledged(&self) -> u32 {
        self.state().unacknowledged.len() as u32
    }
}

impl PhoneChannel {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn files(
        &self,
        act: impl FnOnce(&mut PhoneFiles, Option<&mut Session>) -> Vec<Step>,
    ) -> Vec<Step> {
        let mut state = self.state();
        let State { link, files, .. } = &mut *state;
        let session = match link {
            Link::Secured(session) if files.is_agreed() => Some(&mut **session),
            _ => None,
        };
        act(files, session)
    }

    fn clipboard(
        &self,
        act: impl FnOnce(&mut PhoneClipboard, Option<&mut Session>) -> Option<Step>,
    ) -> Vec<Step> {
        let mut state = self.state();
        let State {
            link, clipboard, ..
        } = &mut *state;
        let session = match link {
            Link::Secured(session) if clipboard.is_agreed() => Some(&mut **session),
            _ => None,
        };
        act(clipboard, session).into_iter().collect()
    }

    fn greet(&self) -> Vec<Step> {
        let started = Initiator::start(
            &self.keys,
            &self.code.desktop_key,
            &self.code.psk,
            &self.code.channel,
        );
        match started {
            Ok((initiator, first)) => {
                self.state().link = Link::Greeting(Box::new(initiator));
                vec![Step::Send { frame: first }]
            }
            Err(_) => vec![Step::Reconnect],
        }
    }

    fn deliver(&self, message: Result<Message, Error>) -> Vec<Step> {
        let mut state = self.state();
        let Ok(message) = message else {
            return Vec::new();
        };
        let State {
            link,
            unacknowledged,
            icons,
            desktop_shows_icons,
            icons_sent,
            ..
        } = &mut *state;
        let Link::Secured(session) = link else {
            return Vec::new();
        };
        let mut steps = Vec::new();
        if *desktop_shows_icons && let Message::NotificationPosted { app, .. } = &message {
            steps.extend(icon_frame(session, app, icons, icons_sent));
        }
        let Ok(frame) = session.send(&message) else {
            return Vec::new();
        };
        unacknowledged.push_back(message);
        if unacknowledged.len() > UNACKNOWLEDGED {
            unacknowledged.pop_front();
        }
        steps.push(Step::Send { frame });
        steps
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(features: &[&str]) -> Option<String> {
        announced_name(
            &features
                .iter()
                .map(|feature| feature.to_string())
                .collect::<Vec<_>>(),
        )
    }

    #[test]
    fn only_a_short_plain_name_is_announced() {
        assert_eq!(
            named(&["calls", "name:Home Assistant"]),
            Some("Home Assistant".into())
        );
        assert_eq!(named(&["calls"]), None);
        assert_eq!(named(&["name:   "]), None);
        assert_eq!(named(&["name:Line\nbreak"]), None);
        assert_eq!(named(&[&format!("name:{}", "a".repeat(28))]), None);
    }
}
