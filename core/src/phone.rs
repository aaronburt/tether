use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::{Arc, Mutex, MutexGuard},
};

use crate::{
    CALLS, COLORS, CallEntry, ClientRequest, DISMISS, DND, DndState, Error, FindState, ICONS,
    Initiator, KeyPair, LOCATION, LocationFix, MAX_ANNOUNCED_NAME, MAX_CALLS, MAX_COLORS, MAX_ICON,
    MAX_NOTIFICATIONS, MAX_SCREEN_CHUNK, MAX_SCREEN_CHUNKS, MAX_SCREEN_DIMENSION,
    MAX_SCREEN_FRAME_BYTES, MEDIA, MediaAction, MediaState, Message, MessageId, NAME_PREFIX,
    NOTIFICATION_PULL, Notification, NotificationRef, PHONE_STATUS, PROTOCOL_VERSION, PairingCode,
    PhoneStatus, PublicKey, RING, Refusal, RelayEvent, Role, SCREEN, SCREEN_CONTROL, SHARE_TEXT,
    ScreenControl, ScreenFrameChunk, ScreenState, ScreenStatus, Secret, Session,
    message::{JPEG_SOI, MAX_KEY},
};

const UNACKNOWLEDGED: usize = 100;
const PENDING_TEXTS: usize = 16;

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
    Send { frame: Vec<u8> },
    Changed { state: LinkState },
    Dismiss { items: Vec<NotificationRef> },
    PullNotifications { request: String },
    Ring { ring: bool },
    Locate { request: String },
    MediaControl { session: u32, action: MediaAction },
    SetDnd { on: bool },
    StartScreen,
    StopScreen,
    ScreenControl { control: ScreenControl },
    ShowText { request: String, text: String },
    TextDelivered { token: u64 },
    Named { name: String },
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

struct State {
    link: Link,
    unacknowledged: VecDeque<Message>,
    icons: HashMap<String, Vec<u8>>,
    can_dismiss: bool,
    desktop_pulls_notifications: bool,
    notification_pull: Option<MessageId>,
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
    dnd: DndState,
    desktop_can_dnd: bool,
    screen: ScreenState,
    desktop_shows_screen: bool,
    desktop_controls_screen: bool,
    receives_text: bool,
    desktop_shares_text: bool,
    texts_to_show: VecDeque<MessageId>,
    texts_sent: VecDeque<(MessageId, u64)>,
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

fn screen_state_frame(session: &mut Session, state: ScreenState) -> Option<Step> {
    let message = Message::screen_state(state).ok()?;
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

fn secure(
    initiator: Initiator,
    reply: &[u8],
    unacknowledged: &VecDeque<Message>,
) -> Result<(Session, Vec<Step>), Error> {
    let mut session = initiator.finish(reply)?;
    let hello = Message::hello(vec![
        ICONS.into(),
        CALLS.into(),
        COLORS.into(),
        PHONE_STATUS.into(),
        DISMISS.into(),
        NOTIFICATION_PULL.into(),
        RING.into(),
        LOCATION.into(),
        MEDIA.into(),
        DND.into(),
        SCREEN.into(),
        SCREEN_CONTROL.into(),
        SHARE_TEXT.into(),
    ])?;
    let mut steps = vec![Step::Send {
        frame: session.send(&hello)?,
    }];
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
                unacknowledged: VecDeque::new(),
                icons: HashMap::new(),
                can_dismiss: false,
                desktop_pulls_notifications: false,
                notification_pull: None,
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
                desktop_can_control_media: false,
                dnd: DndState::default(),
                desktop_can_dnd: false,
                screen: ScreenState::default(),
                desktop_shows_screen: false,
                desktop_controls_screen: false,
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
            Link::Greeting(initiator) => match secure(*initiator, &frame, &state.unacknowledged) {
                Ok((session, steps)) => {
                    state.can_dismiss = false;
                    state.desktop_pulls_notifications = false;
                    state.notification_pull = None;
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
                    state.desktop_can_dnd = false;
                    state.desktop_shows_screen = false;
                    state.desktop_controls_screen = false;
                    state.desktop_shares_text = false;
                    state.texts_to_show.clear();
                    state.texts_sent.clear();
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
                Ok(Message::DndSet { on, .. }) if state.desktop_can_dnd => {
                    state.link = Link::Secured(session);
                    if !state.dnd.available || (!on && state.dnd.on && !state.dnd.can_turn_off) {
                        Vec::new()
                    } else {
                        vec![Step::SetDnd { on }]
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
                Ok(Message::ScreenControl { control, .. }) if state.desktop_controls_screen => {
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
                Ok(Message::Welcome { features, .. }) => {
                    state.can_dismiss = features.iter().any(|feature| feature == DISMISS);
                    state.desktop_pulls_notifications =
                        features.iter().any(|feature| feature == NOTIFICATION_PULL);
                    let State {
                        unacknowledged,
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
                        desktop_can_dnd,
                        screen,
                        desktop_shows_screen,
                        desktop_controls_screen,
                        receives_text,
                        desktop_shares_text,
                        ..
                    } = &mut *state;
                    *desktop_shares_text = features.iter().any(|feature| feature == SHARE_TEXT);
                    *desktop_can_ring = features.iter().any(|feature| feature == RING);
                    *desktop_can_locate = features.iter().any(|feature| feature == LOCATION);
                    *desktop_can_control_media = features.iter().any(|feature| feature == MEDIA);
                    *desktop_can_dnd = features.iter().any(|feature| feature == DND);
                    *desktop_shows_screen = features.iter().any(|feature| feature == SCREEN);
                    *desktop_controls_screen = *desktop_shows_screen
                        && features.iter().any(|feature| feature == SCREEN_CONTROL);
                    *desktop_shows_icons = features.iter().any(|feature| feature == ICONS);
                    *desktop_shows_calls = features.iter().any(|feature| feature == CALLS);
                    *desktop_shows_colors = features.iter().any(|feature| feature == COLORS);
                    *desktop_shows_status = features.iter().any(|feature| feature == PHONE_STATUS);
                    let mut steps = Vec::new();
                    if let Some(name) = announced_name(&features) {
                        steps.push(Step::Named { name });
                    }
                    if *desktop_shows_icons {
                        for message in unacknowledged.iter() {
                            if let Message::NotificationPosted { app, .. } = message {
                                steps.extend(icon_frame(&mut session, app, icons, icons_sent));
                            }
                        }
                    }
                    if *desktop_shows_calls {
                        for entry in calls.iter() {
                            steps.extend(call_frame(&mut session, entry, calls_sent));
                        }
                    }
                    if *desktop_shows_colors && let Some(colors) = colors {
                        steps.extend(color_frame(&mut session, colors));
                    }
                    if *desktop_shows_status && let Some(status) = phone_status {
                        steps.extend(status_frame(&mut session, status));
                    }
                    if *desktop_can_ring || *desktop_can_locate {
                        steps.extend(find_frame(&mut session, *find));
                    }
                    if *desktop_can_control_media && media.is_some() {
                        steps.extend(media_frame(&mut session, media.clone()));
                    }
                    if *desktop_can_dnd {
                        steps.extend(dnd_frame(&mut session, *dnd));
                    }
                    if *desktop_shows_screen {
                        steps.extend(screen_state_frame(&mut session, *screen));
                    }
                    if *desktop_shares_text {
                        steps.extend(text_state_frame(&mut session, *receives_text));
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
        state.media = media.clone();
        let wanted = state.desktop_can_control_media;
        match &mut state.link {
            Link::Secured(session) if wanted => media_frame(session, media).into_iter().collect(),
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
        self.deliver(Message::notification_removed(key))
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
