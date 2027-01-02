use std::{sync::Mutex, time::Duration};

use tether_core::ClipboardState;
use tether_link::{ClipboardCommand, ClipboardUpdate};
use tokio::{sync::mpsc, time::sleep};

use crate::{AppHandle, clipboard, runtime, spawn};

const SETTLE: Duration = Duration::from_millis(200);

static PLACING: Mutex<()> = Mutex::new(());

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ClipboardView {
    pub available: bool,
    pub phone_sends: bool,
    pub phone_receives: bool,
}

#[derive(Default)]
pub struct ClipboardSync {
    commands: Option<mpsc::Sender<ClipboardCommand>>,
    phone: ClipboardState,
    arrived: Option<String>,
    reading: bool,
}

impl ClipboardSync {
    pub fn connected(&mut self, commands: mpsc::Sender<ClipboardCommand>, on: bool) {
        self.commands = Some(commands);
        self.allow(on);
    }

    pub fn disconnected(&mut self) {
        self.commands = None;
        self.phone = ClipboardState::default();
    }

    pub fn allow(&self, on: bool) {
        self.send(ClipboardCommand::Allow(ClipboardState {
            send: on,
            receive: on,
        }));
    }

    pub fn apply(&mut self, update: ClipboardUpdate, on: bool) -> bool {
        match update {
            ClipboardUpdate::Phone(state) => {
                self.phone = state;
                false
            }
            ClipboardUpdate::Copied(text) => {
                self.arrived = on.then_some(text);
                on
            }
        }
    }

    pub fn view(&self) -> ClipboardView {
        ClipboardView {
            available: self.commands.is_some(),
            phone_sends: self.phone.send,
            phone_receives: self.phone.receive,
        }
    }

    fn send(&self, command: ClipboardCommand) {
        if let Some(commands) = &self.commands {
            let _ = commands.try_send(command);
        }
    }

    fn wants(&self, on: bool) -> bool {
        on && self.commands.is_some() && self.phone.receive
    }

    fn start_reading(&mut self, on: bool) -> bool {
        self.wants(on) && !std::mem::replace(&mut self.reading, true)
    }
}

fn with<T>(app: &AppHandle, work: impl FnOnce(&mut ClipboardSync, bool) -> T) -> T {
    let mut inner = app.state().0.lock().expect("state lock");
    let on = inner.preferences.clipboard;
    work(&mut inner.clipboard, on)
}

pub fn place(app: &AppHandle) {
    let app = app.clone();
    runtime().spawn_blocking(move || {
        let _placing = PLACING.lock().expect("clipboard lock");
        if let Some(text) = with(&app, |sync, _| sync.arrived.take()) {
            clipboard::place_from_phone(&text);
        }
    });
}

pub fn changed(app: &AppHandle) {
    if !with(app, ClipboardSync::start_reading) {
        return;
    }
    let app = app.clone();
    spawn(async move {
        sleep(SETTLE).await;
        if !with(&app, |sync, on| {
            sync.reading = false;
            sync.wants(on)
        }) {
            return;
        }
        let text = runtime().spawn_blocking(clipboard::text_to_sync).await;
        if let Ok(Some(text)) = text {
            with(&app, |sync, on| {
                if sync.wants(on) {
                    sync.send(ClipboardCommand::Copied(text));
                }
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const TAKES: ClipboardUpdate = ClipboardUpdate::Phone(ClipboardState {
        send: false,
        receive: true,
    });

    #[test]
    fn this_pc_says_whether_it_syncs_each_time_it_connects() {
        let mut sync = ClipboardSync::default();
        for on in [true, false] {
            let (sender, mut commands) = mpsc::channel(2);
            sync.connected(sender, on);
            sync.allow(!on);
            for on in [on, !on] {
                assert_eq!(
                    commands.try_recv(),
                    Ok(ClipboardCommand::Allow(ClipboardState {
                        send: on,
                        receive: on
                    }))
                );
            }
        }
    }

    #[test]
    fn the_clipboard_is_read_only_while_the_phone_takes_it() {
        let mut sync = ClipboardSync::default();
        assert!(!sync.start_reading(true));
        sync.connected(mpsc::channel(2).0, true);
        assert!(!sync.start_reading(true));
        sync.apply(TAKES, true);
        assert!(!sync.start_reading(false));
        assert!(sync.start_reading(true));
        assert!(!sync.start_reading(true));
        sync.reading = false;
        sync.disconnected();
        assert!(!sync.start_reading(true));
        assert_eq!(sync.view(), ClipboardView::default());
    }

    #[test]
    fn what_the_phone_copied_is_kept_only_while_syncing_is_on() {
        let mut sync = ClipboardSync::default();
        let copied = |text: &str| ClipboardUpdate::Copied(text.into());
        assert!(!sync.apply(copied("one"), false));
        assert_eq!(sync.arrived, None);
        assert!(sync.apply(copied("two"), true));
        assert!(sync.apply(copied("three"), true));
        assert_eq!(sync.arrived.as_deref(), Some("three"));
    }
}
