#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod icons;
mod preferences;
mod store;
mod toast;
mod updates;

use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet, VecDeque},
    sync::Mutex,
};

use qrcode::{QrCode, render::svg};
use serde::Serialize;
use tauri::{
    AppHandle, Emitter, Manager, WindowEvent, Wry,
    async_runtime::{JoinHandle, spawn},
    menu::{CheckMenuItem, Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
use tether_core::{
    CallKind, DndState, FindState, LocationFix, MAX_CALLS, MAX_NOTIFICATIONS, Notification,
    NotificationRef, SetupString,
};
use tether_link::{
    FindCommand, Pairing, Status, Timing, Update, describe, run_with_notification_refresh,
};
use tokio::sync::mpsc;

const MAX_ICONS: usize = 200;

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
struct Inner {
    pairing: Option<Pairing>,
    link: Option<JoinHandle<()>>,
    notification_refresh: Option<mpsc::Sender<()>>,
    generation: u64,
    status: Option<Status>,
    problem: Option<String>,
    dismissals: Option<mpsc::Sender<Vec<NotificationRef>>>,
    notifications: VecDeque<Notification>,
    calls: Vec<CallView>,
    finding: Finding,
    dnd: DndControl,
    colors: Vec<u32>,
    icons: HashMap<String, icons::Icon>,
    update: Option<String>,
    muted: bool,
    mute_item: Option<CheckMenuItem<Wry>>,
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
    version: String,
    problem: Option<String>,
    qr: Option<String>,
    can_clear: bool,
    muted: bool,
    autostart: bool,
    notifications: Vec<Notification>,
    calls: Vec<CallView>,
    find: FindView,
    dnd: DndView,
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
        version: short(&version).to_string(),
        problem: inner.problem.clone(),
        qr: inner
            .pairing
            .as_ref()
            .filter(|pairing| pairing.phone.is_none())
            .and_then(qr),
        can_clear: inner.dismissals.is_some() && link == "secured",
        muted: inner.muted,
        autostart,
        notifications: inner.notifications.iter().cloned().collect(),
        calls: inner.calls.clone(),
        find: inner.finding.view(),
        dnd: inner.dnd.view(),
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
    {
        let mut inner = shared.0.lock().expect("state lock");
        if inner.generation != generation {
            return;
        }
        match update {
            Update::Status(status) => {
                if status != Status::Secured {
                    inner.dismissals = None;
                    inner.finding.disconnected();
                    inner.dnd.disconnected();
                }
                inner.status = Some(status);
            }
            Update::Dismissals(sender) => inner.dismissals = Some(sender),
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
                if !inner.muted {
                    let heading = if n.title.is_empty() {
                        n.app.clone()
                    } else {
                        format!("{}: {}", n.app, n.title)
                    };
                    let logo = inner.icons.get(&n.app).and_then(|icon| icon.file.clone());
                    toast = Some((heading, n.text.clone(), logo));
                }
                inner.notifications.push_front(n);
                inner.notifications.truncate(MAX_NOTIFICATIONS);
            }
            Update::ActiveNotifications(mut notifications) => {
                notifications.sort_by_key(|notification| Reverse(notification.time));
                let mut seen = HashSet::new();
                inner.notifications = notifications
                    .into_iter()
                    .filter(|notification| seen.insert(notification.key.clone()))
                    .collect();
            }
            Update::Removed { key } => inner.notifications.retain(|entry| entry.key != key),
            Update::Icon { app: name, png } => {
                if inner.icons.len() < MAX_ICONS || inner.icons.contains_key(&name) {
                    inner.icons.insert(name, icons::keep(app, &png));
                }
            }
            Update::Colors(colors) => inner.colors = colors,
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
            Update::DndControl(sender) => inner.dnd.commands = Some(sender),
            Update::Dnd(state) => inner.dnd.state = state,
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
    if let Some((title, body, logo)) = toast {
        toast::show(app, &title, &body, logo.as_deref());
    }
    publish(app);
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
fn clear_notifications(app: AppHandle) -> Result<(), String> {
    let shared = app.state::<Shared>();
    let inner = shared.0.lock().expect("state lock");
    let sender = inner
        .dismissals
        .as_ref()
        .ok_or("Connect your phone to clear notifications.")?;
    let items = inner
        .notifications
        .iter()
        .map(|entry| NotificationRef {
            key: entry.key.clone(),
            time: entry.time,
        })
        .collect();
    sender
        .try_send(items)
        .map_err(|_| "Could not clear notifications. Try again.".to_string())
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
fn set_dnd(app: AppHandle, on: bool) -> Result<(), String> {
    let shared = app.state::<Shared>();
    let inner = shared.0.lock().expect("state lock");
    inner.dnd.send(on)
}

#[tauri::command]
fn view(app: AppHandle) -> View {
    view_of(&app)
}

fn update_muted(app: &AppHandle, muted: bool) -> Result<(), String> {
    preferences::save(app, preferences::Preferences { muted })?;
    let item = {
        let shared = app.state::<Shared>();
        let mut inner = shared.0.lock().expect("state lock");
        inner.muted = muted;
        inner.mute_item.clone()
    };
    if let Some(item) = item {
        let _ = item.set_checked(muted);
    }
    publish(app);
    Ok(())
}

#[tauri::command]
fn set_muted(app: AppHandle, muted: bool) -> Result<(), String> {
    update_muted(&app, muted)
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
fn refresh_notifications(app: AppHandle) {
    let shared = app.state::<Shared>();
    let inner = shared.0.lock().expect("state lock");
    if let Some(refresh) = &inner.notification_refresh {
        let _ = refresh.try_send(());
    }
}

#[tauri::command]
async fn set_up(app: AppHandle, setup: String) -> Result<(), String> {
    let setup = SetupString::parse(&setup).map_err(|error| error.to_string())?;
    let pairing = Pairing::create(&setup)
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
        pairing.revoke().await.map_err(|error| error.to_string())?;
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
            muted: inner.muted,
            mute_item: inner.mute_item.take(),
            ..Inner::default()
        };
    }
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

fn tray(app: &AppHandle, muted: bool) -> tauri::Result<CheckMenuItem<Wry>> {
    let open = MenuItem::with_id(app, "open", "Open Tether", true, None::<&str>)?;
    let mute = CheckMenuItem::with_id(app, "mute", "Mute pop-ups", true, muted, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &mute, &quit])?;
    let mut builder = TrayIconBuilder::new()
        .tooltip("Tether")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show(app),
            "mute" => {
                let next = !app.state::<Shared>().0.lock().expect("state lock").muted;
                if let Err(problem) = update_muted(app, next) {
                    let (current, item) = {
                        let shared = app.state::<Shared>();
                        let mut inner = shared.0.lock().expect("state lock");
                        inner.problem = Some(problem);
                        (inner.muted, inner.mute_item.clone())
                    };
                    if let Some(item) = item {
                        let _ = item.set_checked(current);
                    }
                    publish(app);
                }
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(mute)
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| show(app)))
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(Shared::default())
        .invoke_handler(tauri::generate_handler![
            view,
            clear_notifications,
            refresh_notifications,
            ring_phone,
            locate_phone,
            set_dnd,
            set_muted,
            set_autostart,
            set_up,
            unpair,
            updates::check_for_updates,
            updates::install_update
        ])
        .setup(|app| {
            let muted = preferences::load(app.handle()).muted;
            let mute_item = tray(app.handle(), muted)?;
            updates::watch(app.handle());
            if std::env::args().any(|arg| arg == "--minimized")
                && let Some(window) = app.get_webview_window("main")
            {
                let _ = window.hide();
            }
            let shared = app.state::<Shared>();
            let mut inner = shared.0.lock().expect("state lock");
            inner.muted = muted;
            inner.mute_item = Some(mute_item);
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
