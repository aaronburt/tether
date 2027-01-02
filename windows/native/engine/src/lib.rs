pub mod alerts;
mod autostart;
pub mod clipboard;
mod clipboard_sync;
pub mod credits;
mod direct;
pub mod files;
mod firewall;
mod host;
mod icons;
pub mod launch;
pub mod photos;
mod player;
pub mod preferences;
mod router;
pub mod sharing;
mod store;
pub mod tiles;
mod toast;
pub mod tray;
pub mod ui;
mod updates;
mod volume;

use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet, VecDeque},
    convert::Infallible,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use clipboard_sync::ClipboardSync;
pub use clipboard_sync::ClipboardView;
use direct::Direct;
pub use direct::{DirectView, Reach, close};
use files::{Files, FilesView};
use host::JoinHandle;
pub use host::{AppHandle, Event, Folders, Identity, encryption_library, runtime, settled, spawn};
pub use player::{Player, Players, SoundPackets, Speaker, VideoPacket};
use preferences::{AppRule, Preferences};
use qrcode::{QrCode, types::Color};
pub use router::Closed;
use sharing::{Sharing, SharingView};
use tether_core::{
    CallAction, CallKind, CallState, DndState, FindState, IncomingCall, LocationFix, MAX_CALLS,
    MAX_NOTIFICATIONS, MAX_REPLY, MediaAction, MediaState, MediaVolume, Notification,
    NotificationRef, PhoneStatus, ReplyResult, ScreenControl, ScreenState, ScreenStatus, SetupKey,
};
use tether_link::{
    Extras, FileAccess, FindCommand, Pairing, ReplyCommand, ScreenCommand, Status, Timing, Update,
    describe, run_direct, run_with_extras,
};
use tokio::sync::mpsc;
pub use updates::{Release, check_for_updates, install_update};
use volume::PhoneVolume;
pub use volume::{LOUDEST, Loudness, set_phone_volume, set_sound_volume};

const MAX_ICONS: usize = 200;

#[derive(Debug, Clone, PartialEq)]
pub struct NotificationView {
    pub notification: Notification,
    pub can_reply: bool,
    pub code: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReplyEvent {
    pub key: String,
    pub time: i64,
    pub result: Option<ReplyResult>,
}

#[derive(Default)]
struct Replying {
    commands: Option<mpsc::Sender<ReplyCommand>>,
    targets: HashMap<String, i64>,
}

impl Replying {
    fn offer(&mut self, key: String, time: i64, replyable: bool) {
        if !replyable {
            self.targets.remove(&key);
        } else if self.targets.len() < MAX_NOTIFICATIONS || self.targets.contains_key(&key) {
            self.targets.insert(key, time);
        }
    }

    fn offers(&self, key: &str, time: i64) -> bool {
        self.commands.is_some() && self.targets.get(key) == Some(&time)
    }

    fn send(&self, target: NotificationRef, text: String) -> Result<(), String> {
        let commands = self
            .commands
            .as_ref()
            .ok_or("Connect your phone to reply.")?;
        if !self.offers(&target.key, target.time) {
            return Err("That notification can't be replied to any more.".into());
        }
        if text.trim().is_empty() || text.len() > MAX_REPLY {
            return Err("Write a shorter reply.".into());
        }
        commands
            .try_send(ReplyCommand { target, text })
            .map_err(|_| "Could not send your reply. Try again.".into())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CallView {
    pub key: String,
    pub number: String,
    pub name: String,
    pub kind: CallKind,
    pub time: i64,
    pub duration: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FindView {
    pub can_ring: bool,
    pub ringing: bool,
    pub can_locate: bool,
    pub locating: bool,
    pub location_failed: bool,
    pub fix: Option<FixView>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FixView {
    pub latitude: f64,
    pub longitude: f64,
    pub accuracy: u32,
    pub time: i64,
}

impl From<LocationFix> for FixView {
    fn from(fix: LocationFix) -> Self {
        Self {
            latitude: f64::from(fix.latitude_e7) / 1e7,
            longitude: f64::from(fix.longitude_e7) / 1e7,
            accuracy: fix.accuracy,
            time: fix.time,
        }
    }
}

#[derive(Default)]
struct Finding {
    commands: Option<mpsc::Sender<FindCommand>>,
    state: FindState,
    locating: bool,
    failed: bool,
    fix: Option<LocationFix>,
}

impl Finding {
    fn disconnected(&mut self) {
        self.commands = None;
        self.state = FindState::default();
        self.locating = false;
        self.failed = false;
    }

    fn send(&self, command: FindCommand) -> Result<(), String> {
        self.commands
            .as_ref()
            .ok_or("Connect your phone to reach it.")?
            .try_send(command)
            .map_err(|_| "Could not reach your phone. Try again.".to_string())
    }

    fn view(&self) -> FindView {
        FindView {
            can_ring: self.state.ring,
            ringing: self.state.ringing,
            can_locate: self.state.location,
            locating: self.locating,
            location_failed: self.failed,
            fix: self.fix.map(FixView::from),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct DndView {
    pub available: bool,
    pub on: bool,
    pub can_turn_off: bool,
}

#[derive(Default)]
struct DndControl {
    commands: Option<mpsc::Sender<bool>>,
    state: DndState,
}

impl DndControl {
    fn disconnected(&mut self) {
        self.commands = None;
        self.state = DndState::default();
    }

    fn send(&self, on: bool) -> Result<(), String> {
        let sender = self
            .commands
            .as_ref()
            .ok_or("Connect your phone to control Do not disturb.")?;
        if !self.state.available {
            return Err("Turn on Do not disturb access on your phone.".to_string());
        }
        if !on && self.state.on && !self.state.can_turn_off {
            return Err(
                "Do not disturb was turned on on your phone and can't be turned off from here."
                    .to_string(),
            );
        }
        sender
            .try_send(on)
            .map_err(|_| "Could not reach your phone. Try again.".to_string())
    }

    fn view(&self) -> DndView {
        DndView {
            available: self.state.available,
            on: self.state.on,
            can_turn_off: self.state.can_turn_off,
        }
    }
}

#[derive(Default)]
struct CallControls {
    commands: Option<mpsc::Sender<(u32, CallAction)>>,
    state: CallState,
}

impl CallControls {
    fn disconnected(&mut self) {
        self.commands = None;
        self.state = CallState::default();
    }

    fn send(&self, call: u32, action: CallAction) -> Result<(), String> {
        if !self.state.permits(call, action) {
            return Err("That call is no longer ringing.".into());
        }
        self.commands
            .as_ref()
            .ok_or("Connect your phone to control calls.")?
            .try_send((call, action))
            .map_err(|_| "Could not reach your phone. Try again.".into())
    }

    fn view(&self, private: bool) -> CallState {
        let mut state = self.state.clone();
        if private && let Some(incoming) = &mut state.incoming {
            incoming.name.clear();
            incoming.number.clear();
        }
        state
    }

    fn update(&mut self, state: CallState, private: bool) -> Option<IncomingCall> {
        let before = self.state.incoming.as_ref().map(|incoming| incoming.call);
        self.state = state;
        self.view(private)
            .incoming
            .filter(|incoming| Some(incoming.call) != before)
    }
}

fn caller(incoming: &IncomingCall) -> String {
    match (incoming.name.as_str(), incoming.number.as_str()) {
        ("", "") => "Unknown caller".into(),
        ("", number) => number.into(),
        (name, "") => name.into(),
        (name, number) => format!("{name}, {number}"),
    }
}

pub const CANNOT_TYPE: &str =
    "Typing needs Android 13 or later and the newest Tether on your phone.";

const SOUND_RESUMES_WITHIN: Duration = Duration::from_secs(20);

const SOUND_IS_OFF: &str = "Turn on Share phone sound on your phone.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundView {
    Unavailable,
    Off,
    On,
    Muted,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ScreenView {
    pub available: bool,
    pub allowed: bool,
    pub status: ScreenStatus,
    pub can_control: bool,
    pub can_type: bool,
    pub sound: SoundView,
    pub sound_here: bool,
    pub sound_volume: u8,
    pub width: u16,
    pub height: u16,
    pub fps: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ScreenFrameEvent {
    pub frame_id: u32,
    pub width: u16,
    pub height: u16,
    pub fps: u32,
    pub jpeg: Arc<[u8]>,
}

#[derive(Default)]
struct ScreenSession {
    commands: Option<mpsc::Sender<ScreenCommand>>,
    can_type: bool,
    playing: player::Playing,
    speaking: player::Speaking,
    sound_allowed: Option<bool>,
    sound_playing: bool,
    sound_dropped: Option<Instant>,
    muted: bool,
    loudness: Loudness,
    state: ScreenState,
    fps: u32,
    window_start: Option<Instant>,
    window_frames: u32,
}

impl ScreenSession {
    fn ended(&mut self) {
        self.playing = player::Playing::default();
        self.speaking = player::Speaking::default();
        self.fps = 0;
        self.window_start = None;
        self.window_frames = 0;
    }

    fn disconnected(&mut self) {
        self.commands = None;
        self.can_type = false;
        self.sound_allowed = None;
        if std::mem::take(&mut self.sound_playing) {
            self.sound_dropped = Some(Instant::now());
        }
        self.state = ScreenState::default();
        self.ended();
    }

    fn live(&self) -> bool {
        self.state.allowed && self.state.status == ScreenStatus::Live
    }

    fn sound(&self) -> SoundView {
        match self.sound_allowed.filter(|_| !self.sound_playing) {
            None if self.sound_playing && self.muted => SoundView::Muted,
            None if self.sound_playing => SoundView::On,
            None => SoundView::Unavailable,
            Some(false) => SoundView::Off,
            Some(true) if self.muted => SoundView::Muted,
            Some(true) => SoundView::On,
        }
    }

    fn mute(&mut self, muted: bool) -> Result<(), String> {
        if matches!(self.sound(), SoundView::Off | SoundView::Unavailable) {
            return Err(SOUND_IS_OFF.to_string());
        }
        self.muted = muted;
        if muted {
            self.speaking = player::Speaking::default();
        }
        Ok(())
    }

    fn sound_alone(&mut self, playing: bool) {
        self.sound_playing = playing;
        self.speaking = player::Speaking::default();
        let dropped = self.sound_dropped.take();
        let resumed = dropped.is_some_and(|at| at.elapsed() < SOUND_RESUMES_WITHIN);
        if playing && !resumed {
            self.muted = false;
        }
    }

    fn sends_sound(&self) -> bool {
        self.live() || self.sound_playing
    }

    fn sound_here(&self) -> bool {
        self.sends_sound() && matches!(self.sound(), SoundView::On | SoundView::Muted)
    }

    fn record_frame(&mut self) -> u32 {
        let now = Instant::now();
        self.window_frames += 1;
        let start = *self.window_start.get_or_insert(now);
        let elapsed = now.duration_since(start);
        if elapsed >= Duration::from_secs(1) {
            self.fps = (f64::from(self.window_frames) / elapsed.as_secs_f64()).round() as u32;
            self.window_start = Some(now);
            self.window_frames = 0;
        }
        self.fps
    }

    fn send(&self, command: ScreenCommand) -> Result<(), String> {
        let sender = self
            .commands
            .as_ref()
            .ok_or("Connect your phone to share its screen.")?;
        match &command {
            ScreenCommand::Start if !self.state.allowed => {
                return Err("Turn on Allow screen sharing on your phone.".to_string());
            }
            ScreenCommand::Control(control) => {
                if !self.state.allowed || self.state.status != ScreenStatus::Live {
                    return Err("Start screen sharing before controlling your phone.".to_string());
                }
                if !self.state.can_control {
                    return Err("Turn on Allow screen control on your phone.".to_string());
                }
                if control.types() && !self.can_type {
                    return Err(CANNOT_TYPE.to_string());
                }
                if !control.is_valid() {
                    return Err("That screen control action was invalid.".to_string());
                }
            }
            _ => {}
        }
        sender
            .try_send(command)
            .map_err(|_| "Could not reach your phone. Try again.".to_string())
    }

    fn view(&self) -> ScreenView {
        ScreenView {
            available: self.commands.is_some(),
            allowed: self.state.allowed,
            status: self.state.status,
            can_control: self.state.can_control,
            can_type: self.can_type && self.state.can_control,
            sound: self.sound(),
            sound_here: self.sound_here(),
            sound_volume: self.loudness.percent(),
            width: self.state.width,
            height: self.state.height,
            fps: self.fps,
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum SyncStatus {
    #[default]
    Unsupported,
    Syncing,
    Synced,
    Unavailable,
    TimedOut,
}

#[derive(Default)]
struct Inner {
    pairing: Option<Pairing>,
    direct: Option<Direct>,
    link: Option<JoinHandle<()>>,
    notification_refresh: Option<mpsc::Sender<()>>,
    generation: u64,
    status: Option<Status>,
    secured_at: Option<Instant>,
    relay_latency_ms: Option<u64>,
    problem: Option<String>,
    dismissals: Option<mpsc::Sender<Vec<NotificationRef>>>,
    notifications: VecDeque<Notification>,
    replying: Replying,
    calls: Vec<CallView>,
    finding: Finding,
    media: Option<MediaState>,
    media_commands: Option<mpsc::Sender<(u32, MediaAction)>>,
    volume: PhoneVolume,
    dnd: DndControl,
    call_controls: CallControls,
    screen: ScreenSession,
    unplayable: bool,
    photos: photos::Library,
    phone_status: Option<PhoneStatus>,
    sharing: Sharing,
    files: Files,
    clipboard: ClipboardSync,
    colors: Vec<u32>,
    icons: HashMap<String, icons::Icon>,
    preferences: Preferences,
    paused_until: Option<Instant>,
    disconnected_at: Option<Instant>,
    disconnect_timer: Option<StopOnDrop<()>>,
    sync: SyncStatus,
    last_sync: Option<u64>,
    update: Option<String>,
}

#[derive(Default)]
struct Shared(Mutex<Inner>);

#[derive(Debug, Clone, PartialEq)]
pub struct View {
    pub set_up: bool,
    pub paired: bool,
    pub link: &'static str,
    pub detail: String,
    pub relay: Option<String>,
    pub direct: Option<DirectView>,
    pub uptime_ms: Option<u64>,
    pub relay_latency_ms: Option<u64>,
    pub update: Option<String>,
    pub problem: Option<String>,
    pub qr: Option<Qr>,
    pub can_clear: bool,
    pub preferences: Preferences,
    pub paused: bool,
    pub sync: SyncStatus,
    pub last_sync: Option<u64>,
    pub autostart: bool,
    pub notifications: Vec<NotificationView>,
    pub calls: Vec<CallView>,
    pub find: FindView,
    pub media: Option<MediaState>,
    pub volume: Option<MediaVolume>,
    pub dnd: DndView,
    pub incoming: CallState,
    pub screen: ScreenView,
    pub sharing: SharingView,
    pub files: FilesView,
    pub clipboard: ClipboardView,
    pub phone_status: Option<PhoneStatus>,
    pub colors: Vec<u32>,
    pub icons: HashMap<String, Arc<[u8]>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Qr {
    pub width: usize,
    pub dark: Vec<bool>,
}

fn qr(code: String) -> Option<Qr> {
    let code = QrCode::new(code).ok()?;
    Some(Qr {
        width: code.width(),
        dark: code
            .to_colors()
            .into_iter()
            .map(|color| color == Color::Dark)
            .collect(),
    })
}

fn view_of(app: &AppHandle) -> View {
    let autostart = autostart::enabled(app.identity());
    let shared = app.state();
    let inner = shared.0.lock().expect("state lock");
    compose(&inner, autostart)
}

impl View {
    pub fn empty() -> Self {
        compose(&Inner::default(), false)
    }
}

fn compose(inner: &Inner, autostart: bool) -> View {
    let (link, detail) = link(inner.status.as_ref());
    View {
        set_up: inner.pairing.is_some() || inner.direct.is_some(),
        paired: inner.paired(),
        link,
        detail,
        relay: inner
            .pairing
            .as_ref()
            .filter(|_| inner.direct.is_none())
            .map(|pairing| pairing.relay.clone()),
        direct: inner.direct.as_ref().map(Direct::view),
        uptime_ms: inner
            .secured_at
            .map(|start| start.elapsed().as_millis() as u64),
        relay_latency_ms: inner.relay_latency_ms,
        update: inner.update.clone(),
        problem: inner.problem.clone(),
        qr: inner.code().and_then(qr),
        can_clear: inner.dismissals.is_some() && link == "secured",
        preferences: inner.preferences.clone(),
        paused: inner.paused(),
        sync: inner.sync,
        last_sync: inner.last_sync,
        autostart,
        notifications: inner
            .notifications
            .iter()
            .filter(|entry| inner.preferences.visible(&entry.app))
            .map(|entry| {
                let notification = inner.preferences.preview(entry);
                NotificationView {
                    can_reply: !inner.preferences.privacy
                        && inner.replying.offers(&entry.key, entry.time),
                    code: ui::codes::find(&notification.title, &notification.text),
                    notification,
                }
            })
            .collect(),
        calls: inner.visible_calls(),
        find: inner.finding.view(),
        media: if inner.preferences.privacy {
            None
        } else {
            inner.media.clone()
        },
        volume: inner
            .volume
            .view(inner.media.as_ref().map(|media| media.session)),
        dnd: inner.dnd.view(),
        incoming: inner.call_controls.view(inner.preferences.privacy),
        screen: inner.screen.view(),
        sharing: inner.sharing.view(inner.preferences.privacy),
        files: inner.files.view(inner.preferences.privacy),
        clipboard: inner.clipboard.view(),
        phone_status: inner.phone_status.clone(),
        colors: inner.colors.clone(),
        icons: inner
            .icons
            .iter()
            .map(|(app, icon)| (app.clone(), icon.png.clone()))
            .collect(),
    }
}

fn publish(app: &AppHandle) {
    app.emit(Event::State);
}

fn link(status: Option<&Status>) -> (&'static str, String) {
    match status {
        None | Some(Status::Connecting) => ("connecting", String::new()),
        Some(Status::WaitingForPhone) => ("waiting", String::new()),
        Some(Status::Secured) => ("secured", String::new()),
        Some(Status::Offline { why }) => ("offline", why.clone()),
        Some(Status::Refused(reason)) => ("refused", describe(reason).to_string()),
    }
}

fn apply(app: &AppHandle, generation: u64, update: Update) {
    let shared = app.state();
    let mut toast = None;
    let mut screen_frame = None;
    let mut ringing = None;
    let mut reply_event = None;
    let mut publish_view = true;
    let mut photos_changed = false;
    let mut copied = false;
    let update_tray = matches!(
        &update,
        Update::Status(_) | Update::PhoneStatus(_) | Update::Find(_) | Update::Dnd(_)
    );
    {
        let mut inner = shared.0.lock().expect("state lock");
        if inner.generation != generation {
            return;
        }
        match update {
            Update::Status(status) => {
                if inner.record_disconnect(&status) {
                    inner.schedule_disconnect(app);
                }
                inner.track_diagnostics(&status);
                if status != Status::Secured {
                    inner.dismissals = None;
                    inner.replying = Replying::default();
                    inner.phone_status = None;
                    inner.sync = SyncStatus::Unsupported;
                    inner.finding.disconnected();
                    inner.media = None;
                    inner.media_commands = None;
                    inner.volume = PhoneVolume::default();
                    inner.dnd.disconnected();
                    inner.call_controls.disconnected();
                    inner.screen.disconnected();
                    inner.sharing.disconnected();
                    inner.files.disconnected();
                    inner.clipboard.disconnected();
                    inner.photos.disconnected();
                    photos_changed = true;
                }
                inner.status = Some(status);
            }
            Update::RelayLatency(duration) => {
                let latency = duration.as_millis() as u64;
                inner.relay_latency_ms = Some(latency);
                drop(inner);
                app.emit(Event::RelayLatency(latency));
                return;
            }
            Update::Dismissals(sender) => inner.dismissals = Some(sender),
            Update::Replies(sender) => inner.replying.commands = Some(sender),
            Update::Replyable {
                key,
                time,
                replyable,
            } => inner.replying.offer(key, time, replyable),
            Update::Replied { target, result } => {
                reply_event = Some(ReplyEvent {
                    key: target.key,
                    time: target.time,
                    result,
                });
                publish_view = false;
            }
            Update::Cleared(items) => {
                inner
                    .notifications
                    .retain(|entry| !items.iter().any(|item| item.matches(entry)));
            }
            Update::Paired(pairing) => {
                inner.problem = store::save(app.identity(), &*pairing).err();
                inner.pairing = Some(*pairing);
            }
            Update::DirectPaired(phone) => {
                let saved = match &mut inner.direct {
                    Some(direct) => direct.paired(app, phone),
                    None => Ok(()),
                };
                inner.problem = saved.err();
            }
            Update::Posted(n) => {
                inner.notifications.retain(|entry| entry.key != n.key);
                if !inner.paused() && inner.preferences.pop_up(&n.app) {
                    let n = inner.preferences.preview(&n);
                    let heading = if n.title.is_empty() {
                        n.app.clone()
                    } else {
                        format!("{}: {}", n.app, n.title)
                    };
                    let logo = inner.icons.get(&n.app).and_then(|icon| icon.file.clone());
                    toast = Some((heading, n.text, logo));
                }
                inner.notifications.push_front(n);
                inner.notifications.truncate(MAX_NOTIFICATIONS);
            }
            Update::SyncStarted => inner.sync = SyncStatus::Syncing,
            Update::SyncUnavailable => inner.sync = SyncStatus::Unavailable,
            Update::SyncTimedOut => inner.sync = SyncStatus::TimedOut,
            Update::ActiveNotifications(mut notifications) => {
                inner.sync = SyncStatus::Synced;
                inner.last_sync = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .ok()
                    .map(|elapsed| elapsed.as_millis() as u64);
                notifications.sort_by_key(|notification| Reverse(notification.time));
                let mut seen = HashSet::new();
                inner.notifications = notifications
                    .into_iter()
                    .filter(|notification| seen.insert(notification.key.clone()))
                    .collect();
            }
            Update::Removed { key } => {
                inner.replying.targets.remove(&key);
                inner.notifications.retain(|entry| entry.key != key);
            }
            Update::Icon { app: name, png } => {
                if inner.icons.len() < MAX_ICONS || inner.icons.contains_key(&name) {
                    inner.icons.insert(name, icons::keep(app, &png));
                }
            }
            Update::Colors(colors) => inner.colors = colors,
            Update::PhoneStatus(status) => {
                let before = inner.phone_status.as_ref().and_then(|phone| phone.battery);
                if inner.phone_alerts_enabled()
                    && let Some(body) = inner.preferences.alerts.battery(before, &status)
                {
                    toast = Some(("Phone battery".into(), body, None));
                }
                inner.phone_status = Some(status);
            }
            Update::Finder(sender) => inner.finding.commands = Some(sender),
            Update::Find(state) => {
                if !state.location {
                    inner.finding.locating = false;
                    inner.finding.fix = None;
                }
                inner.finding.state = state;
            }
            Update::Location(fix) => {
                inner.finding.locating = false;
                inner.finding.failed = fix.is_none();
                inner.finding.fix = fix.or(inner.finding.fix);
            }
            Update::MediaControl(sender) => inner.media_commands = Some(sender),
            Update::Media(state) => inner.media = state,
            Update::VolumeControl(sender) => inner.volume.control = Some(sender),
            Update::Volume(volume) => inner.volume.reported = volume,
            Update::DndControl(sender) => inner.dnd.commands = Some(sender),
            Update::Dnd(state) => inner.dnd.state = state,
            Update::CallControl(sender) => inner.call_controls.commands = Some(sender),
            Update::CallState(state) => {
                let private = inner.preferences.privacy;
                let arrived = inner.call_controls.update(state, private);
                ringing = arrived.filter(|_| inner.phone_alerts_enabled());
            }
            Update::ScreenCommands(sender) => inner.screen.commands = Some(sender),
            Update::ScreenTyping => inner.screen.can_type = true,
            Update::ScreenState(state) => {
                if state.status != ScreenStatus::Live {
                    inner.screen.ended();
                }
                inner.screen.state = state;
            }
            Update::ScreenFrame(frame) => {
                if inner.screen.live() {
                    let fps = inner.screen.record_frame();
                    screen_frame = Some(ScreenFrameEvent {
                        frame_id: frame.frame_id,
                        width: frame.width,
                        height: frame.height,
                        fps,
                        jpeg: frame.jpeg.into(),
                    });
                }
                publish_view = false;
            }
            Update::ScreenVideo(video) => {
                if inner.screen.live()
                    && let Some(player) = app.players().video
                {
                    let fps = inner.screen.record_frame();
                    let kept = inner
                        .screen
                        .playing
                        .play(VideoPacket::new(video, fps), || player(app.clone()));
                    if !kept {
                        let _ = inner.screen.send(ScreenCommand::Refresh);
                    }
                }
                publish_view = false;
            }
            Update::SoundAllowed(allowed) => inner.screen.sound_allowed = Some(allowed),
            Update::SoundPlaying(playing) => inner.screen.sound_alone(playing),
            Update::Sound(packets) => {
                if inner.screen.sends_sound()
                    && inner.screen.sound() == SoundView::On
                    && let Some(speaker) = app.players().sound
                {
                    let loudness = inner.screen.loudness.clone();
                    let open = || speaker(loudness);
                    inner.screen.speaking.speak(packets, open);
                }
                publish_view = false;
            }
            Update::TextSender(sender) => inner.sharing.commands = Some(sender),
            Update::TextReceive(receive) => inner.sharing.receive = receive,
            Update::TextResult { token, accepted } => inner.sharing.settle(token, accepted),
            Update::TextShared(text) => {
                if !inner.paused() && !inner.preferences.muted {
                    let body = if inner.preferences.privacy {
                        "Content hidden".into()
                    } else {
                        text.chars().take(200).collect()
                    };
                    toast = Some(("From your phone".into(), body, None));
                }
                inner.sharing.received(text);
            }
            Update::File(update) => {
                let arrived = inner.files.apply(update);
                if let Some(name) = arrived.filter(|_| inner.phone_alerts_enabled()) {
                    let body = if inner.preferences.privacy {
                        "Saved in Downloads".into()
                    } else {
                        format!("{name} is in Downloads")
                    };
                    toast = Some(("File from your phone".into(), body, None));
                }
            }
            Update::ClipboardCommands(sender) => {
                let on = inner.preferences.clipboard;
                inner.clipboard.connected(sender, on);
            }
            Update::Clipboard(update) => {
                let on = inner.preferences.clipboard;
                copied = inner.clipboard.apply(update, on);
                publish_view = !copied;
            }
            Update::PhotoCommands(sender) => {
                inner.photos.connected(sender);
                photos_changed = true;
                publish_view = false;
            }
            Update::Photos(update) => {
                inner.photos.apply(update);
                photos_changed = true;
                publish_view = false;
            }
            Update::Call(call) => {
                inner.calls.retain(|entry| entry.key != call.key);
                inner.calls.push(CallView {
                    key: call.key,
                    number: call.number,
                    name: call.name,
                    kind: call.kind,
                    time: call.time,
                    duration: call.duration,
                });
                inner.calls.sort_by_key(|entry| Reverse(entry.time));
                inner.calls.truncate(MAX_CALLS);
            }
        }
    }
    if let Some(event) = reply_event {
        app.emit(Event::ReplyResult(event));
    }
    if let Some(frame) = screen_frame {
        app.emit(Event::ScreenFrame(frame));
    }
    if photos_changed {
        app.emit(Event::Photos);
    }
    if copied {
        clipboard_sync::place(app);
    }
    if let Some((title, body, logo)) = toast {
        toast::show(app, &title, &body, logo.as_deref());
    }
    if let Some(incoming) = ringing {
        toast::ring(app, &caller(&incoming), &incoming);
    }
    if update_tray {
        tray::refresh(app);
    }
    if publish_view {
        publish(app);
    }
}

fn reset(inner: &mut Inner, pairing: Option<Pairing>, direct: Option<Direct>) {
    if let Some(link) = inner.link.take() {
        link.abort();
    }
    *inner = Inner {
        pairing,
        direct,
        generation: inner.generation + 1,
        preferences: std::mem::take(&mut inner.preferences),
        paused_until: inner.paused_until,
        update: inner.update.take(),
        unplayable: inner.unplayable,
        screen: ScreenSession {
            loudness: inner.screen.loudness.clone(),
            ..ScreenSession::default()
        },
        ..Inner::default()
    };
}

fn connect(app: &AppHandle, inner: &mut Inner) {
    if inner.pairing.is_none() && inner.direct.is_none() {
        return;
    }
    inner.generation += 1;
    let generation = inner.generation;
    let (updates, mut received) = mpsc::channel(64);
    let (refresh, requests) = mpsc::channel(1);
    inner.notification_refresh = Some(refresh);
    let files = app.identity().folders.downloads.clone().map(|folder| {
        let (sender, commands) = mpsc::channel(2 * files::MOST_WAITING);
        inner.files.commands = Some(sender);
        FileAccess { folder, commands }
    });
    let players = app.players();
    let extras = Extras {
        files,
        video: players.video.is_some() && !inner.unplayable,
        sound: players.sound.is_some(),
        clipboard: true,
        volume: true,
    };
    let Some(link) = inner.link_up(updates, requests, extras).map(StopOnDrop) else {
        return;
    };
    let app = app.clone();
    inner.link = Some(spawn(async move {
        let _stop = link;
        while let Some(update) = received.recv().await {
            apply(&app, generation, update);
        }
    }));
}

struct StopOnDrop<T>(JoinHandle<T>);

impl<T> Drop for StopOnDrop<T> {
    fn drop(&mut self) {
        self.0.abort();
    }
}

pub fn clear_notifications(app: AppHandle, items: Vec<NotificationRef>) -> Result<(), String> {
    let shared = app.state();
    let inner = shared.0.lock().expect("state lock");
    let sender = inner
        .dismissals
        .as_ref()
        .ok_or("Connect your phone to clear notifications.")?;
    let items = inner.dismissible(&items);
    if items.is_empty() {
        return Ok(());
    }
    sender
        .try_send(items)
        .map_err(|_| "Could not clear notifications. Try again.".to_string())
}

pub fn reply_to_notification(
    app: AppHandle,
    key: String,
    time: i64,
    text: String,
) -> Result<(), String> {
    let shared = app.state();
    let inner = shared.0.lock().expect("state lock");
    if inner.preferences.privacy {
        return Err("Turn off privacy mode to reply.".into());
    }
    inner.replying.send(NotificationRef { key, time }, text)
}

pub fn ring_phone(app: AppHandle, ring: bool) -> Result<(), String> {
    let shared = app.state();
    let inner = shared.0.lock().expect("state lock");
    inner.finding.send(FindCommand::Ring(ring))
}

pub fn locate_phone(app: AppHandle) -> Result<(), String> {
    {
        let shared = app.state();
        let mut inner = shared.0.lock().expect("state lock");
        inner.finding.send(FindCommand::Locate)?;
        inner.finding.locating = true;
        inner.finding.failed = false;
    }
    publish(&app);
    Ok(())
}

pub fn media_control(app: AppHandle, session: u32, action: MediaAction) -> Result<(), String> {
    let shared = app.state();
    let inner = shared.0.lock().expect("state lock");
    let moves_volume = matches!(action, MediaAction::VolumeDown | MediaAction::VolumeUp);
    if inner.preferences.privacy
        || (moves_volume && inner.screen.sound_here())
        || !inner
            .media
            .as_ref()
            .is_some_and(|m| m.permits(session, action))
    {
        return Err("That media control is no longer available.".into());
    }
    inner
        .media_commands
        .as_ref()
        .ok_or("Connect your phone to control playback.")?
        .try_send((session, action))
        .map_err(|_| "Could not send the media control.".into())
}

pub fn set_dnd(app: AppHandle, on: bool) -> Result<(), String> {
    let shared = app.state();
    let inner = shared.0.lock().expect("state lock");
    inner.dnd.send(on)
}

fn send_call(app: &AppHandle, call: u32, action: CallAction) -> Result<(), String> {
    let shared = app.state();
    let inner = shared.0.lock().expect("state lock");
    inner.call_controls.send(call, action)
}

pub fn call_control(app: AppHandle, call: u32, action: CallAction) -> Result<(), String> {
    send_call(&app, call, action)
}

pub fn screen_start(app: AppHandle) -> Result<(), String> {
    let shared = app.state();
    let inner = shared.0.lock().expect("state lock");
    inner.screen.send(ScreenCommand::Start)
}

pub fn screen_stop(app: AppHandle) -> Result<(), String> {
    let shared = app.state();
    let inner = shared.0.lock().expect("state lock");
    inner.screen.send(ScreenCommand::Stop)
}

pub fn screen_refresh(app: AppHandle) -> Result<(), String> {
    let shared = app.state();
    let inner = shared.0.lock().expect("state lock");
    inner.screen.send(ScreenCommand::Refresh)
}

pub fn mute_sound(app: AppHandle, muted: bool) -> Result<(), String> {
    {
        let shared = app.state();
        let mut inner = shared.0.lock().expect("state lock");
        inner.screen.mute(muted)?;
    }
    publish(&app);
    Ok(())
}

pub fn give_up_on_video(app: AppHandle) {
    {
        let shared = app.state();
        let mut inner = shared.0.lock().expect("state lock");
        if inner.unplayable || (inner.pairing.is_none() && inner.direct.is_none()) {
            return;
        }
        inner.unplayable = true;
        inner.problem = Some(
            "Windows could not play your phone's screen as video. Start sharing again to see it as pictures."
                .into(),
        );
        if let Some(link) = inner.link.take() {
            link.abort();
        }
        inner.screen.disconnected();
        connect(&app, &mut inner);
    }
    publish(&app);
}

pub fn screen_control(app: AppHandle, control: ScreenControl) -> Result<(), String> {
    let shared = app.state();
    let inner = shared.0.lock().expect("state lock");
    inner.screen.send(ScreenCommand::Control(control))
}

fn with_photos<T>(app: &AppHandle, work: impl FnOnce(&mut photos::Library, bool) -> T) -> T {
    let shared = app.state();
    let mut inner = shared.0.lock().expect("state lock");
    let hidden = inner.preferences.privacy;
    work(&mut inner.photos, hidden)
}

const PHOTOS_HIDDEN: &str = "Photos are hidden while privacy mode is on.";

pub fn photo_status(app: AppHandle) -> photos::PhotoStatus {
    with_photos(&app, |photos, _| photos.status())
}

pub fn photo_list(app: AppHandle) -> Vec<photos::PhotoView> {
    with_photos(
        &app,
        |photos, hidden| {
            if hidden { Vec::new() } else { photos.list() }
        },
    )
}

pub fn photos_refresh(app: AppHandle) -> Result<(), String> {
    with_photos(
        &app,
        |photos, hidden| {
            if hidden { Ok(()) } else { photos.refresh() }
        },
    )?;
    app.emit(Event::Photos);
    Ok(())
}

pub fn photo_open(app: AppHandle, id: u64) -> Result<(), String> {
    with_photos(&app, |photos, hidden| {
        if hidden {
            return Err(PHOTOS_HIDDEN.to_string());
        }
        photos.open(id)
    })?;
    app.emit(Event::Photos);
    Ok(())
}

pub fn photo_close(app: AppHandle) {
    with_photos(&app, |photos, _| photos.close());
    app.emit(Event::Photos);
}

pub fn photo_data(app: AppHandle, id: u64) -> Result<Arc<[u8]>, String> {
    with_photos(&app, |photos, hidden| {
        if hidden {
            return Err(PHOTOS_HIDDEN.to_string());
        }
        photos.picture(id)
    })
}

pub fn photo_save(app: AppHandle, id: u64) -> Result<String, String> {
    let folder = app
        .identity()
        .folders
        .downloads
        .clone()
        .ok_or("Could not find your Downloads folder.")?;
    with_photos(&app, |photos, hidden| {
        if hidden {
            return Err(PHOTOS_HIDDEN.to_string());
        }
        photos.save(id, &folder)
    })
}

pub fn send_text(app: AppHandle, text: String) -> Result<(), String> {
    let result = app.state().0.lock().expect("state lock").sharing.send(text);
    publish(&app);
    result
}

pub fn open_shared_link(app: AppHandle, id: u64) -> Result<(), String> {
    let link = {
        let shared = app.state();
        let inner = shared.0.lock().expect("state lock");
        if inner.preferences.privacy {
            None
        } else {
            inner.sharing.link(id).map(str::to_owned)
        }
    };
    let link = link.ok_or("That link is no longer available.")?;
    open::that_detached(link).map_err(|error| format!("Could not open the link: {error}"))
}

pub fn send_files(app: AppHandle, paths: Vec<PathBuf>) -> Result<(), String> {
    let result = app.state().0.lock().expect("state lock").files.send(paths);
    publish(&app);
    result
}

pub fn send_files_when_ready(app: AppHandle, paths: Vec<PathBuf>) -> Result<(), String> {
    let result = {
        let shared = app.state();
        let mut inner = shared.0.lock().expect("state lock");
        if inner.paired() {
            inner.files.send_when_ready(paths)
        } else {
            Err("Pair your phone first, then send the files again.".into())
        }
    };
    publish(&app);
    result
}

pub fn cancel_file(app: AppHandle, id: u64) -> Result<(), String> {
    let result = app.state().0.lock().expect("state lock").files.cancel(id);
    publish(&app);
    result
}

pub fn show_file(app: AppHandle, id: u64) -> Result<(), String> {
    let path = {
        let shared = app.state();
        let inner = shared.0.lock().expect("state lock");
        inner.files.path(id).map(std::path::Path::to_owned)
    };
    let path = path
        .filter(|path| path.exists())
        .ok_or("That file has been moved or deleted.")?;
    files::reveal(&path)
}

pub fn view(app: AppHandle) -> View {
    view_of(&app)
}

impl Inner {
    fn paired(&self) -> bool {
        match &self.direct {
            Some(direct) => direct.pairing.phone.is_some(),
            None => self
                .pairing
                .as_ref()
                .is_some_and(|pairing| pairing.phone.is_some()),
        }
    }

    fn code(&self) -> Option<String> {
        match &self.direct {
            Some(direct) => direct.code(),
            None => self
                .pairing
                .as_ref()
                .filter(|pairing| pairing.phone.is_none())
                .map(|pairing| pairing.code().encode()),
        }
    }

    fn link_up(
        &self,
        updates: mpsc::Sender<Update>,
        requests: mpsc::Receiver<()>,
        extras: Extras,
    ) -> Option<JoinHandle<Infallible>> {
        let timing = Timing::default();
        if let Some(direct) = &self.direct {
            let (pairing, listener) = (direct.pairing.clone(), direct.listener.clone());
            return Some(spawn(run_direct(
                pairing, listener, updates, timing, requests, extras,
            )));
        }
        let pairing = self.pairing.clone()?;
        Some(spawn(run_with_extras(
            pairing, updates, timing, requests, extras,
        )))
    }

    fn track_diagnostics(&mut self, status: &Status) {
        if *status == Status::Secured {
            self.secured_at.get_or_insert_with(Instant::now);
        } else {
            self.secured_at = None;
            if *status != Status::WaitingForPhone || self.direct.is_some() {
                self.relay_latency_ms = None;
            }
        }
    }

    fn visible_calls(&self) -> Vec<CallView> {
        let mut calls = self.calls.clone();
        if self.preferences.privacy {
            for call in &mut calls {
                call.name = "Caller hidden".into();
                call.number.clear();
            }
        }
        calls
    }

    fn paused(&self) -> bool {
        self.paused_until
            .is_some_and(|deadline| deadline > Instant::now())
    }

    fn dismissible(&self, requested: &[NotificationRef]) -> Vec<NotificationRef> {
        self.notifications
            .iter()
            .filter(|entry| self.preferences.visible(&entry.app))
            .filter(|entry| requested.iter().any(|item| item.matches(entry)))
            .map(|entry| NotificationRef {
                key: entry.key.clone(),
                time: entry.time,
            })
            .collect()
    }
}

fn update_preferences(app: &AppHandle, edit: impl FnOnce(&mut Preferences)) -> Result<(), String> {
    let shared = app.state();
    let mut inner = shared.0.lock().expect("state lock");
    let mut preferences = inner.preferences.clone();
    edit(&mut preferences);
    preferences::save(app, &preferences)?;
    let delay_changed =
        inner.preferences.alerts.disconnect_minutes != preferences.alerts.disconnect_minutes;
    inner.preferences = preferences;
    if delay_changed {
        inner.schedule_disconnect(app);
    }
    Ok(())
}

pub fn set_privacy(app: AppHandle, enabled: bool) -> Result<(), String> {
    update_preferences(&app, |preferences| preferences.privacy = enabled)?;
    publish(&app);
    Ok(())
}

pub fn set_clipboard(app: AppHandle, enabled: bool) -> Result<(), String> {
    update_preferences(&app, |preferences| preferences.clipboard = enabled)?;
    let shared = app.state();
    shared
        .0
        .lock()
        .expect("state lock")
        .clipboard
        .allow(enabled);
    publish(&app);
    Ok(())
}

pub fn clipboard_changed(app: &AppHandle) {
    clipboard_sync::changed(app);
}

pub fn set_phone_alerts(app: AppHandle, alerts: alerts::AlertSettings) -> Result<(), String> {
    if !alerts.valid() {
        return Err("Choose a supported disconnect delay.".into());
    }
    update_preferences(&app, |preferences| preferences.alerts = alerts)?;
    publish(&app);
    Ok(())
}

pub fn set_muted(app: AppHandle, muted: bool) -> Result<(), String> {
    update_preferences(&app, |preferences| preferences.muted = muted)?;
    app.state().0.lock().expect("state lock").paused_until = None;
    tray::refresh(&app);
    publish(&app);
    Ok(())
}

pub fn set_app_rule(app: AppHandle, name: String, rule: Option<AppRule>) -> Result<(), String> {
    update_preferences(&app, |preferences| {
        if let Some(rule) = rule {
            preferences.apps.insert(name, rule);
        } else {
            preferences.apps.remove(&name);
        }
    })?;
    publish(&app);
    Ok(())
}

pub fn set_autostart(app: AppHandle, enabled: bool) -> Result<(), String> {
    autostart::set(app.identity(), enabled)
        .map_err(|error| format!("Could not update startup setting: {error}"))?;
    publish(&app);
    Ok(())
}

pub fn refresh_notifications(app: AppHandle) -> Result<(), String> {
    let shared = app.state();
    let inner = shared.0.lock().expect("state lock");
    if inner.status != Some(Status::Secured)
        || matches!(inner.sync, SyncStatus::Unsupported | SyncStatus::Syncing)
    {
        return Ok(());
    }
    if let Some(refresh) = &inner.notification_refresh {
        refresh
            .try_send(())
            .map_err(|_| "Could not refresh notifications. Try again.")?;
    }
    Ok(())
}

pub async fn set_up(app: AppHandle, code: String) -> Result<(), String> {
    let key = SetupKey::parse(&code).map_err(|error| error.to_string())?;
    let pairing = Pairing::create(&key)
        .await
        .map_err(|error| error.to_string())?;
    store::save(app.identity(), &pairing)?;
    {
        let shared = app.state();
        let mut inner = shared.0.lock().expect("state lock");
        inner.problem = None;
        inner.pairing = Some(pairing);
        connect(&app, &mut inner);
    }
    publish(&app);
    Ok(())
}

pub async fn set_direct(app: AppHandle, enabled: bool) -> Result<(), String> {
    if enabled {
        direct::turn_on(app).await
    } else {
        direct::turn_off(app).await
    }
}

pub async fn unpair(app: AppHandle, without_relay: bool) -> Result<(), String> {
    if !forget_direct_phone(&app)? {
        let pairing = app.state().0.lock().expect("state lock").pairing.clone();
        let Some(pairing) = pairing else {
            return Ok(());
        };
        if !without_relay {
            pairing.leave().await.map_err(|error| error.to_string())?;
        }
        store::forget(app.identity())?;
        reset(&mut app.state().0.lock().expect("state lock"), None, None);
    }
    tiles::forget(&app);
    tray::refresh(&app);
    publish(&app);
    Ok(())
}

fn forget_direct_phone(app: &AppHandle) -> Result<bool, String> {
    let shared = app.state();
    let mut inner = shared.0.lock().expect("state lock");
    let Some(direct) = &mut inner.direct else {
        return Ok(false);
    };
    direct.forget_phone(app)?;
    let (relay, direct) = (inner.pairing.take(), inner.direct.take());
    reset(&mut inner, relay, direct);
    connect(app, &mut inner);
    Ok(true)
}

fn show(app: &AppHandle) {
    app.emit(Event::Show);
}

pub fn start(
    identity: Identity,
    release: Release,
    icon: Option<&std::path::Path>,
    players: Players,
    events: impl Fn(Event) + Send + Sync + 'static,
) -> AppHandle {
    let app = AppHandle::new(identity, release, players, events);
    #[cfg(windows)]
    toast::register(app.identity(), icon);
    #[cfg(not(windows))]
    let _ = icon;
    {
        let mut inner = app.state().0.lock().expect("state lock");
        inner.preferences = preferences::load(&app);
        let volume = inner.preferences.sound_volume.unwrap_or(LOUDEST);
        inner.screen.loudness.set(volume);
        match store::load(app.identity()) {
            Ok(pairing) => inner.pairing = pairing,
            Err(problem) => inner.problem = Some(problem),
        }
        direct::resume(&app, &mut inner);
        connect(&app, &mut inner);
    }
    let shelf = app.clone();
    runtime().spawn_blocking(move || tiles::tidy(&shelf));
    updates::watch(&app);
    app
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ringing_call_is_announced_once_and_only_it_can_be_answered_for() {
        let ringing = |call| CallState {
            available: true,
            incoming: Some(IncomingCall {
                call,
                number: "555-0142".into(),
                name: "Alex".into(),
                can_decline: true,
                can_silence: false,
                silenced: false,
            }),
        };
        let mut controls = CallControls::default();
        let arrived = controls.update(ringing(1), false).unwrap();
        assert_eq!(caller(&arrived), "Alex, 555-0142");
        assert!(controls.update(ringing(1), false).is_none());
        assert!(controls.send(2, CallAction::Decline).is_err());
        assert!(controls.send(1, CallAction::Silence).is_err());
        assert_eq!(
            controls.send(1, CallAction::Decline),
            Err("Connect your phone to control calls.".into())
        );
        let (sender, mut commands) = mpsc::channel(1);
        controls.commands = Some(sender);
        assert!(controls.send(1, CallAction::Decline).is_ok());
        assert_eq!(commands.try_recv(), Ok((1, CallAction::Decline)));
        let hidden = controls.update(ringing(2), true).unwrap();
        assert_eq!(caller(&hidden), "Unknown caller");
        controls.disconnected();
        assert!(controls.send(2, CallAction::Decline).is_err());
        assert!(controls.view(false).incoming.is_none());
    }

    #[test]
    fn privacy_hides_caller_identity_until_switched_off() {
        let mut inner = Inner::default();
        inner.calls.push(CallView {
            key: "call".into(),
            number: "555-0100".into(),
            name: "Example".into(),
            kind: CallKind::Missed,
            time: 10,
            duration: 0,
        });
        inner.preferences.privacy = true;
        let hidden = inner.visible_calls();
        assert_eq!(hidden[0].name, "Caller hidden");
        assert!(hidden[0].number.is_empty());
        assert_eq!(hidden[0].kind, CallKind::Missed);
        inner.preferences.privacy = false;
        assert_eq!(inner.visible_calls()[0].name, "Example");
        assert_eq!(inner.visible_calls()[0].number, "555-0100");
    }

    #[test]
    fn relay_latency_survives_phone_disconnect_but_uptime_does_not() {
        let mut inner = Inner {
            relay_latency_ms: Some(123),
            ..Inner::default()
        };
        inner.track_diagnostics(&Status::Secured);
        let started = inner.secured_at.unwrap();
        inner.track_diagnostics(&Status::Secured);
        assert_eq!(inner.secured_at, Some(started));
        inner.track_diagnostics(&Status::WaitingForPhone);
        assert_eq!(inner.secured_at, None);
        assert_eq!(inner.relay_latency_ms, Some(123));
        inner.track_diagnostics(&Status::Offline { why: "test".into() });
        assert_eq!(inner.relay_latency_ms, None);
    }

    #[test]
    fn sound_can_be_muted_only_while_the_phone_shares_it() {
        let mut screen = ScreenSession::default();
        assert_eq!(screen.sound(), SoundView::Unavailable);
        assert!(screen.mute(true).is_err());
        screen.sound_allowed = Some(false);
        assert_eq!(screen.sound(), SoundView::Off);
        assert_eq!(screen.mute(true), Err(SOUND_IS_OFF.into()));
        screen.sound_allowed = Some(true);
        assert_eq!(screen.sound(), SoundView::On);
        let (sender, heard) = std::sync::mpsc::sync_channel(1);
        screen.speaking.speak(vec![vec![1]], || sender);
        assert!(screen.mute(true).is_ok());
        assert_eq!(heard.iter().count(), 1);
        assert_eq!(screen.sound(), SoundView::Muted);
        screen.disconnected();
        assert_eq!(screen.sound(), SoundView::Unavailable);
        screen.sound_allowed = Some(true);
        assert_eq!(screen.sound(), SoundView::Muted);
        assert!(screen.mute(false).is_ok());
        assert_eq!(screen.sound(), SoundView::On);
    }

    #[test]
    fn sound_without_the_screen_can_be_muted_and_starts_out_loud() {
        for allowed in [None, Some(false), Some(true)] {
            let mut screen = ScreenSession {
                sound_allowed: allowed,
                muted: true,
                ..ScreenSession::default()
            };
            let before = screen.sound();
            assert!(!screen.sends_sound());
            screen.sound_alone(true);
            assert!(screen.sends_sound());
            assert!(screen.view().sound_here);
            assert_eq!(screen.sound(), SoundView::On);
            assert!(screen.mute(true).is_ok());
            assert_eq!(screen.sound(), SoundView::Muted);
            screen.sound_alone(false);
            assert!(!screen.sends_sound());
            assert_eq!(screen.sound(), before);
        }
        let mut screen = ScreenSession::default();
        screen.sound_alone(true);
        screen.disconnected();
        assert!(!screen.sends_sound());
        assert_eq!(screen.sound(), SoundView::Unavailable);
    }

    #[test]
    fn the_sound_volume_outlasts_a_change_of_connection() {
        let mut inner = Inner::default();
        inner.screen.loudness.set(40);
        reset(&mut inner, None, None);
        assert_eq!(inner.screen.loudness.percent(), 40);
    }

    #[test]
    fn sound_is_here_while_it_arrives_with_the_screen_or_alone() {
        let mut screen = ScreenSession {
            sound_allowed: Some(true),
            ..ScreenSession::default()
        };
        assert!(!screen.sound_here());
        screen.state.allowed = true;
        screen.state.status = ScreenStatus::Live;
        assert!(screen.sound_here());
        screen.mute(true).unwrap();
        assert!(screen.sound_here());
        screen.sound_allowed = Some(false);
        assert!(!screen.sound_here());
        screen.sound_alone(true);
        assert!(screen.sound_here());
        screen.sound_alone(false);
        assert!(!screen.sound_here());
    }

    #[test]
    fn a_short_drop_keeps_sound_without_the_screen_muted() {
        let mut screen = ScreenSession::default();
        screen.sound_alone(true);
        assert!(screen.mute(true).is_ok());
        screen.disconnected();
        screen.disconnected();
        screen.sound_alone(true);
        assert_eq!(screen.sound(), SoundView::Muted);
        screen.disconnected();
        screen.sound_dropped = Instant::now().checked_sub(SOUND_RESUMES_WITHIN);
        screen.sound_alone(true);
        assert_eq!(screen.sound(), SoundView::On);
    }

    #[test]
    fn a_code_can_be_copied_until_privacy_hides_it() {
        let mut inner = Inner::default();
        inner.notifications.push_back(Notification {
            key: "key".into(),
            app: "Bank".into(),
            title: "Your sign-in code".into(),
            text: "482913".into(),
            time: 1,
        });
        let code = |inner: &Inner| compose(inner, false).notifications[0].code.clone();
        assert_eq!(code(&inner).as_deref(), Some("482913"));
        inner.preferences.privacy = true;
        assert_eq!(code(&inner), None);
    }

    #[test]
    fn clear_only_matches_requested_visible_postings() {
        let mut inner = Inner::default();
        let mut items = vec![];
        for name in ["Hidden", "Muted", "Updated", "Filtered"] {
            inner.notifications.push_back(Notification {
                key: name.into(),
                app: name.into(),
                title: String::new(),
                text: String::new(),
                time: 10,
            });
            if name != "Filtered" {
                items.push(NotificationRef {
                    key: name.into(),
                    time: if name == "Updated" { 9 } else { 10 },
                });
            }
        }
        inner
            .preferences
            .apps
            .insert("Hidden".into(), AppRule::Hide);
        inner.preferences.apps.insert("Muted".into(), AppRule::Mute);
        assert_eq!(inner.dismissible(&items), vec![items[1].clone()]);
        assert!(inner.dismissible(&[]).is_empty());
    }
}
