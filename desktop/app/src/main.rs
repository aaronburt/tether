#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod alerts;
mod icons;
mod photos;
mod preferences;
mod sharing;
mod store;
mod toast;
mod tray;
mod updates;

use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet, VecDeque},
    sync::Mutex,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use base64::{Engine, engine::general_purpose::STANDARD};
use preferences::{AppRule, Preferences};
use qrcode::{QrCode, render::svg};
use serde::Serialize;
use sharing::{Sharing, SharingView};
use tauri::{
    AppHandle, Emitter, Manager, WindowEvent,
    async_runtime::{JoinHandle, spawn},
};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
use tauri_plugin_window_state::StateFlags;
use tether_core::{
    CallAction, CallKind, CallState, DndState, FindState, IncomingCall, LocationFix, MAX_CALLS,
    MAX_NOTIFICATIONS, MAX_REPLY, MediaAction, MediaState, Notification, NotificationRef,
    PhoneStatus, ReplyResult, ScreenControl, ScreenState, ScreenStatus, SetupKey,
};
use tether_link::{
    FindCommand, Pairing, ReplyCommand, ScreenCommand, Status, Timing, Update, describe,
    run_with_notification_refresh,
};
use tokio::sync::mpsc;

const MAX_ICONS: usize = 200;

#[derive(Clone, Serialize)]
struct NotificationView {
    #[serde(flatten)]
    notification: Notification,
    can_reply: bool,
}

#[derive(Clone, Serialize)]
struct ReplyEvent {
    key: String,
    time: i64,
    result: Option<ReplyResult>,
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

#[derive(Clone, Serialize)]
struct CallView {
    key: String,
    number: String,
    name: String,
    kind: CallKind,
    time: i64,
    duration: u64,
}

#[derive(Clone, Serialize)]
struct FindView {
    can_ring: bool,
    ringing: bool,
    can_locate: bool,
    locating: bool,
    location_failed: bool,
    fix: Option<FixView>,
}

#[derive(Clone, Copy, Serialize)]
struct FixView {
    latitude: f64,
    longitude: f64,
    accuracy: u32,
    time: i64,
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

#[derive(Clone, Serialize)]
struct DndView {
    available: bool,
    on: bool,
    can_turn_off: bool,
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

#[derive(Clone, Serialize)]
struct ScreenView {
    available: bool,
    allowed: bool,
    status: ScreenStatus,
    can_control: bool,
    width: u16,
    height: u16,
    fps: u32,
}

#[derive(Clone, Serialize)]
struct ScreenFrameEvent {
    frame_id: u32,
    width: u16,
    height: u16,
    fps: u32,
    data: String,
}

#[derive(Default)]
struct ScreenSession {
    commands: Option<mpsc::Sender<ScreenCommand>>,
    state: ScreenState,
    fps: u32,
    window_start: Option<Instant>,
    window_frames: u32,
}

impl ScreenSession {
    fn reset_fps(&mut self) {
        self.fps = 0;
        self.window_start = None;
        self.window_frames = 0;
    }

    fn disconnected(&mut self) {
        self.commands = None;
        self.state = ScreenState::default();
        self.reset_fps();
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
            width: self.state.width,
            height: self.state.height,
            fps: self.fps,
        }
    }
}

#[derive(Default, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum SyncStatus {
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
    dnd: DndControl,
    call_controls: CallControls,
    screen: ScreenSession,
    photos: photos::Library,
    phone_status: Option<PhoneStatus>,
    sharing: Sharing,
    colors: Vec<u32>,
    icons: HashMap<String, icons::Icon>,
    update: Option<String>,
    preferences: Preferences,
    paused_until: Option<Instant>,
    disconnected_at: Option<Instant>,
    disconnect_timer: Option<StopOnDrop<()>>,
    sync: SyncStatus,
    last_sync: Option<u64>,
}

#[derive(Default)]
struct Shared(Mutex<Inner>);

#[derive(Clone, Serialize)]
struct View {
    set_up: bool,
    paired: bool,
    link: &'static str,
    detail: String,
    relay: Option<String>,
    uptime_ms: Option<u64>,
    relay_latency_ms: Option<u64>,
    version: String,
    problem: Option<String>,
    qr: Option<String>,
    can_clear: bool,
    preferences: Preferences,
    paused: bool,
    sync: SyncStatus,
    last_sync: Option<u64>,
    autostart: bool,
    notifications: Vec<NotificationView>,
    calls: Vec<CallView>,
    find: FindView,
    media: Option<MediaState>,
    dnd: DndView,
    incoming: CallState,
    screen: ScreenView,
    sharing: SharingView,
    phone_status: Option<PhoneStatus>,
    colors: Vec<String>,
    icons: HashMap<String, String>,
    update: Option<String>,
}

fn qr(pairing: &Pairing) -> Option<String> {
    let code = QrCode::new(pairing.code().encode()).ok()?;
    Some(code.render::<svg::Color>().min_dimensions(320, 320).build())
}

fn view_of(app: &AppHandle) -> View {
    let version = app.package_info().version.to_string();
    let autostart = app.autolaunch().is_enabled().unwrap_or(false);
    let shared = app.state::<Shared>();
    let inner = shared.0.lock().expect("state lock");
    let (link, detail) = link(inner.status.as_ref());
    View {
        set_up: inner.pairing.is_some(),
        paired: inner.pairing.as_ref().is_some_and(|p| p.phone.is_some()),
        link,
        detail,
        relay: inner.pairing.as_ref().map(|p| p.relay.clone()),
        uptime_ms: inner
            .secured_at
            .map(|start| start.elapsed().as_millis() as u64),
        relay_latency_ms: inner.relay_latency_ms,
        version: short(&version).to_string(),
        problem: inner.problem.clone(),
        qr: inner
            .pairing
            .as_ref()
            .filter(|pairing| pairing.phone.is_none())
            .and_then(qr),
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
            .map(|entry| NotificationView {
                can_reply: !inner.preferences.privacy
                    && inner.replying.offers(&entry.key, entry.time),
                notification: inner.preferences.preview(entry),
            })
            .collect(),
        calls: inner.visible_calls(),
        find: inner.finding.view(),
        media: if inner.preferences.privacy {
            None
        } else {
            inner.media.clone()
        },
        dnd: inner.dnd.view(),
        incoming: inner.call_controls.view(inner.preferences.privacy),
        screen: inner.screen.view(),
        sharing: inner.sharing.view(inner.preferences.privacy),
        phone_status: inner.phone_status.clone(),
        colors: inner
            .colors
            .iter()
            .map(|color| format!("#{color:06x}"))
            .collect(),
        icons: inner
            .icons
            .iter()
            .map(|(app, icon)| (app.clone(), icon.url.clone()))
            .collect(),
        update: inner.update.clone(),
    }
}

fn publish(app: &AppHandle) {
    let _ = app.emit("state", view_of(app));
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

pub(crate) fn short(version: &str) -> &str {
    version.strip_suffix(".0").unwrap_or(version)
}

fn apply(app: &AppHandle, generation: u64, update: Update) {
    let shared = app.state::<Shared>();
    let mut toast = None;
    let mut screen_frame = None;
    let mut ringing = None;
    let mut reply_event = None;
    let mut publish_view = true;
    let mut photo_status = None;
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
                    inner.dnd.disconnected();
                    inner.call_controls.disconnected();
                    inner.screen.disconnected();
                    inner.sharing.disconnected();
                    inner.photos.disconnected();
                    photo_status = Some(inner.photos.status());
                }
                inner.status = Some(status);
            }
            Update::RelayLatency(duration) => {
                let latency = duration.as_millis() as u64;
                inner.relay_latency_ms = Some(latency);
                drop(inner);
                let _ = app.emit("relay-latency", latency);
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
                inner.problem = store::save(&pairing).err();
                inner.pairing = Some(*pairing);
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
            Update::DndControl(sender) => inner.dnd.commands = Some(sender),
            Update::Dnd(state) => inner.dnd.state = state,
            Update::CallControl(sender) => inner.call_controls.commands = Some(sender),
            Update::CallState(state) => {
                let private = inner.preferences.privacy;
                let arrived = inner.call_controls.update(state, private);
                ringing = arrived.filter(|_| inner.phone_alerts_enabled());
            }
            Update::ScreenCommands(sender) => inner.screen.commands = Some(sender),
            Update::ScreenTyping => publish_view = false,
            Update::ScreenState(state) => {
                if state.status != ScreenStatus::Live {
                    inner.screen.reset_fps();
                }
                inner.screen.state = state;
            }
            Update::ScreenVideo(_)
            | Update::SoundAllowed(_)
            | Update::SoundPlaying(_)
            | Update::Sound(_) => publish_view = false,
            Update::ScreenFrame(frame) => {
                if inner.screen.state.allowed && inner.screen.state.status == ScreenStatus::Live {
                    let fps = inner.screen.record_frame();
                    screen_frame = Some(ScreenFrameEvent {
                        frame_id: frame.frame_id,
                        width: frame.width,
                        height: frame.height,
                        fps,
                        data: STANDARD.encode(&frame.jpeg),
                    });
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
            Update::PhotoCommands(sender) => {
                inner.photos.connected(sender);
                photo_status = Some(inner.photos.status());
                publish_view = false;
            }
            Update::Photos(update) => {
                inner.photos.apply(update);
                photo_status = Some(inner.photos.status());
                publish_view = false;
            }
            Update::File(_) | Update::ClipboardCommands(_) | Update::Clipboard(_) => {}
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
        let _ = app.emit("reply-result", event);
    }
    if let Some(frame) = screen_frame {
        let _ = app.emit("screen-frame", frame);
    }
    if let Some(status) = photo_status {
        let _ = app.emit("photos", status);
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

fn connect(app: &AppHandle, inner: &mut Inner, pairing: Pairing) {
    inner.generation += 1;
    let generation = inner.generation;
    inner.pairing = Some(pairing.clone());
    let (updates, mut received) = mpsc::channel(64);
    let (refresh, requests) = mpsc::channel(1);
    inner.notification_refresh = Some(refresh);
    let app = app.clone();
    inner.link = Some(spawn(async move {
        let link = spawn(run_with_notification_refresh(
            pairing,
            updates,
            Timing::default(),
            requests,
        ));
        let _stop = StopOnDrop(link);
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

#[tauri::command]
fn clear_notifications(app: AppHandle, items: Vec<NotificationRef>) -> Result<(), String> {
    let shared = app.state::<Shared>();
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

#[tauri::command]
fn reply_to_notification(
    app: AppHandle,
    key: String,
    time: i64,
    text: String,
) -> Result<(), String> {
    let shared = app.state::<Shared>();
    let inner = shared.0.lock().expect("state lock");
    if inner.preferences.privacy {
        return Err("Turn off privacy mode to reply.".into());
    }
    inner.replying.send(NotificationRef { key, time }, text)
}

#[tauri::command]
fn ring_phone(app: AppHandle, ring: bool) -> Result<(), String> {
    let shared = app.state::<Shared>();
    let inner = shared.0.lock().expect("state lock");
    inner.finding.send(FindCommand::Ring(ring))
}

#[tauri::command]
fn locate_phone(app: AppHandle) -> Result<(), String> {
    {
        let shared = app.state::<Shared>();
        let mut inner = shared.0.lock().expect("state lock");
        inner.finding.send(FindCommand::Locate)?;
        inner.finding.locating = true;
        inner.finding.failed = false;
    }
    publish(&app);
    Ok(())
}

#[tauri::command]
fn media_control(app: AppHandle, session: u32, action: MediaAction) -> Result<(), String> {
    let shared = app.state::<Shared>();
    let inner = shared.0.lock().expect("state lock");
    if inner.preferences.privacy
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

#[tauri::command]
fn set_dnd(app: AppHandle, on: bool) -> Result<(), String> {
    let shared = app.state::<Shared>();
    let inner = shared.0.lock().expect("state lock");
    inner.dnd.send(on)
}

fn send_call(app: &AppHandle, call: u32, action: CallAction) -> Result<(), String> {
    let shared = app.state::<Shared>();
    let inner = shared.0.lock().expect("state lock");
    inner.call_controls.send(call, action)
}

#[tauri::command]
fn call_control(app: AppHandle, call: u32, action: CallAction) -> Result<(), String> {
    send_call(&app, call, action)
}

#[tauri::command]
fn screen_start(app: AppHandle) -> Result<(), String> {
    let shared = app.state::<Shared>();
    let inner = shared.0.lock().expect("state lock");
    inner.screen.send(ScreenCommand::Start)
}

#[tauri::command]
fn screen_stop(app: AppHandle) -> Result<(), String> {
    let shared = app.state::<Shared>();
    let inner = shared.0.lock().expect("state lock");
    inner.screen.send(ScreenCommand::Stop)
}

#[tauri::command]
fn screen_control(app: AppHandle, control: ScreenControl) -> Result<(), String> {
    let shared = app.state::<Shared>();
    let inner = shared.0.lock().expect("state lock");
    inner.screen.send(ScreenCommand::Control(control))
}

fn with_photos<T>(app: &AppHandle, work: impl FnOnce(&mut photos::Library, bool) -> T) -> T {
    let shared = app.state::<Shared>();
    let mut inner = shared.0.lock().expect("state lock");
    let hidden = inner.preferences.privacy;
    work(&mut inner.photos, hidden)
}

const PHOTOS_HIDDEN: &str = "Photos are hidden while privacy mode is on.";

#[tauri::command]
fn photo_status(app: AppHandle) -> photos::PhotoStatus {
    with_photos(&app, |photos, _| photos.status())
}

#[tauri::command]
fn photo_list(app: AppHandle) -> Vec<photos::PhotoView> {
    with_photos(
        &app,
        |photos, hidden| {
            if hidden { Vec::new() } else { photos.list() }
        },
    )
}

#[tauri::command]
fn photos_refresh(app: AppHandle) -> Result<(), String> {
    let status = with_photos(&app, |photos, hidden| {
        if !hidden {
            photos.refresh()?;
        }
        Ok::<_, String>(photos.status())
    })?;
    let _ = app.emit("photos", status);
    Ok(())
}

#[tauri::command]
fn photo_open(app: AppHandle, id: String) -> Result<(), String> {
    let id = id.parse().map_err(|_| "Unknown photo.")?;
    let status = with_photos(&app, |photos, hidden| {
        if hidden {
            return Err(PHOTOS_HIDDEN.to_string());
        }
        photos.open(id)?;
        Ok(photos.status())
    })?;
    let _ = app.emit("photos", status);
    Ok(())
}

#[tauri::command]
fn photo_close(app: AppHandle) {
    let status = with_photos(&app, |photos, _| {
        photos.close();
        photos.status()
    });
    let _ = app.emit("photos", status);
}

#[tauri::command]
async fn photo_data(app: AppHandle, id: String) -> Result<String, String> {
    let id = id.parse().map_err(|_| "Unknown photo.")?;
    with_photos(&app, |photos, hidden| {
        if hidden {
            return Err(PHOTOS_HIDDEN.to_string());
        }
        photos.picture(id)
    })
}

#[tauri::command]
async fn photo_save(app: AppHandle, id: String) -> Result<String, String> {
    let id = id.parse().map_err(|_| "Unknown photo.")?;
    let folder = app
        .path()
        .download_dir()
        .map_err(|error| format!("Could not find your Downloads folder: {error}"))?;
    with_photos(&app, |photos, hidden| {
        if hidden {
            return Err(PHOTOS_HIDDEN.to_string());
        }
        photos.save(id, &folder)
    })
}

#[tauri::command]
fn send_text(app: AppHandle, text: String) -> Result<(), String> {
    let result = app
        .state::<Shared>()
        .0
        .lock()
        .expect("state lock")
        .sharing
        .send(text);
    publish(&app);
    result
}

#[tauri::command]
fn open_shared_link(app: AppHandle, id: u64) -> Result<(), String> {
    let link = {
        let shared = app.state::<Shared>();
        let inner = shared.0.lock().expect("state lock");
        if inner.preferences.privacy {
            None
        } else {
            inner.sharing.link(id).map(str::to_owned)
        }
    };
    let link = link.ok_or("That link is no longer available.")?;
    tauri_plugin_opener::open_url(link, None::<&str>)
        .map_err(|error| format!("Could not open the link: {error}"))
}

#[tauri::command]
fn view(app: AppHandle) -> View {
    view_of(&app)
}

impl Inner {
    fn track_diagnostics(&mut self, status: &Status) {
        if *status == Status::Secured {
            self.secured_at.get_or_insert_with(Instant::now);
        } else {
            self.secured_at = None;
            if *status != Status::WaitingForPhone {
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
    let shared = app.state::<Shared>();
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

#[tauri::command]
fn set_privacy(app: AppHandle, enabled: bool) -> Result<(), String> {
    update_preferences(&app, |preferences| preferences.privacy = enabled)?;
    publish(&app);
    Ok(())
}

#[tauri::command]
fn set_phone_alerts(app: AppHandle, alerts: alerts::AlertSettings) -> Result<(), String> {
    if !alerts.valid() {
        return Err("Choose a supported disconnect delay.".into());
    }
    update_preferences(&app, |preferences| preferences.alerts = alerts)?;
    publish(&app);
    Ok(())
}

#[tauri::command]
fn set_muted(app: AppHandle, muted: bool) -> Result<(), String> {
    update_preferences(&app, |preferences| preferences.muted = muted)?;
    app.state::<Shared>()
        .0
        .lock()
        .expect("state lock")
        .paused_until = None;
    tray::refresh(&app);
    publish(&app);
    Ok(())
}

#[tauri::command]
fn set_app_rule(app: AppHandle, name: String, rule: Option<AppRule>) -> Result<(), String> {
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

#[tauri::command]
fn set_autostart(app: AppHandle, enabled: bool) -> Result<(), String> {
    let manager = app.autolaunch();
    let result = if enabled {
        manager.enable()
    } else {
        manager.disable()
    };
    result.map_err(|error| format!("Could not update startup setting: {error}"))?;
    publish(&app);
    Ok(())
}

#[tauri::command]
fn refresh_notifications(app: AppHandle) -> Result<(), String> {
    let shared = app.state::<Shared>();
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

#[tauri::command]
async fn set_up(app: AppHandle, code: String) -> Result<(), String> {
    let key = SetupKey::parse(&code).map_err(|error| error.to_string())?;
    let pairing = Pairing::create(&key)
        .await
        .map_err(|error| error.to_string())?;
    store::save(&pairing)?;
    {
        let shared = app.state::<Shared>();
        let mut inner = shared.0.lock().expect("state lock");
        inner.problem = None;
        connect(&app, &mut inner, pairing);
    }
    publish(&app);
    Ok(())
}

#[tauri::command]
async fn unpair(app: AppHandle, without_relay: bool) -> Result<(), String> {
    let pairing = app
        .state::<Shared>()
        .0
        .lock()
        .expect("state lock")
        .pairing
        .clone();
    let Some(pairing) = pairing else {
        return Ok(());
    };
    if !without_relay {
        pairing.leave().await.map_err(|error| error.to_string())?;
    }
    store::forget()?;
    {
        let shared = app.state::<Shared>();
        let mut inner = shared.0.lock().expect("state lock");
        if let Some(link) = inner.link.take() {
            link.abort();
        }
        let generation = inner.generation + 1;
        *inner = Inner {
            generation,
            update: inner.update.take(),
            preferences: std::mem::take(&mut inner.preferences),
            paused_until: inner.paused_until,
            ..Inner::default()
        };
    }
    tray::refresh(&app);
    publish(&app);
    Ok(())
}

fn show(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| show(app)))
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(StateFlags::POSITION | StateFlags::SIZE | StateFlags::MAXIMIZED)
                .build(),
        )
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(Shared::default())
        .invoke_handler(tauri::generate_handler![
            view,
            clear_notifications,
            reply_to_notification,
            refresh_notifications,
            ring_phone,
            locate_phone,
            media_control,
            set_dnd,
            call_control,
            screen_start,
            screen_stop,
            screen_control,
            send_text,
            open_shared_link,
            photo_status,
            photo_list,
            photos_refresh,
            photo_open,
            photo_close,
            photo_data,
            photo_save,
            set_muted,
            set_privacy,
            set_phone_alerts,
            set_app_rule,
            set_autostart,
            set_up,
            unpair,
            updates::check_for_updates,
            updates::install_update
        ])
        .setup(|app| {
            let preferences = preferences::load(app.handle());
            tray::install(app.handle(), preferences.muted)?;
            updates::watch(app.handle());
            if std::env::args().any(|arg| arg == "--minimized")
                && let Some(window) = app.get_webview_window("main")
            {
                let _ = window.hide();
            }
            let shared = app.state::<Shared>();
            let mut inner = shared.0.lock().expect("state lock");
            inner.preferences = preferences;
            match store::load() {
                Ok(Some(pairing)) => connect(app.handle(), &mut inner, pairing),
                Ok(None) => {}
                Err(problem) => inner.problem = Some(problem),
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .run(tauri::generate_context!())
        .expect("Tether could not start");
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
