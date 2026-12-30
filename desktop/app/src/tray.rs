use std::time::{Duration, Instant};

use tauri::{
    AppHandle, Manager, Wry,
    async_runtime::spawn,
    menu::{CheckMenuItem, Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};

use crate::{FindCommand, Shared, Status, publish, set_muted, show};

struct Controls {
    mute: CheckMenuItem<Wry>,
    pause: MenuItem<Wry>,
    ring: MenuItem<Wry>,
    dnd: MenuItem<Wry>,
}

pub fn refresh(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let controls = handle.state::<Controls>();
        let shared = handle.state::<Shared>();
        let inner = shared.0.lock().expect("state lock");
        let linked = inner.status == Some(Status::Secured);
        let find = inner.finding.view();
        let dnd = inner.dnd.view();
        let muted = inner.preferences.muted;
        let paused = inner.paused();
        drop(inner);
        let _ = controls.mute.set_checked(muted);
        let _ = controls.pause.set_enabled(!muted);
        let _ = controls.pause.set_text(if paused {
            "Resume pop-ups"
        } else {
            "Mute for 1 hour"
        });
        let _ = controls
            .ring
            .set_enabled(linked && (find.can_ring || find.ringing));
        let _ = controls.ring.set_text(if find.ringing {
            "Stop ringing"
        } else {
            "Ring phone"
        });
        let _ = controls
            .dnd
            .set_enabled(linked && dnd.available && (!dnd.on || dnd.can_turn_off));
        let _ = controls.dnd.set_text(if dnd.on {
            "Turn off Do not disturb"
        } else {
            "Turn on Do not disturb"
        });
    });
}

fn toggle_pause(app: &AppHandle) {
    let shared = app.state::<Shared>();
    let mut inner = shared.0.lock().expect("state lock");
    if inner.paused() {
        inner.paused_until = None;
    } else if !inner.preferences.muted {
        let deadline = Instant::now() + Duration::from_secs(3600);
        inner.paused_until = Some(deadline);
        let app = app.clone();
        spawn(async move {
            tokio::time::sleep_until(deadline.into()).await;
            {
                let shared = app.state::<Shared>();
                let mut inner = shared.0.lock().expect("state lock");
                if inner.paused_until != Some(deadline) {
                    return;
                }
                inner.paused_until = None;
            }
            refresh(&app);
            publish(&app);
        });
    }
    drop(inner);
    refresh(app);
    publish(app);
}

fn action(app: &AppHandle, id: &str) -> Result<(), String> {
    let shared = app.state::<Shared>();
    match id {
        "open" => show(app),
        "mute" => {
            let muted = shared.0.lock().expect("state lock").preferences.muted;
            set_muted(app.clone(), !muted)?;
        }
        "pause" => toggle_pause(app),
        "ring" => {
            let inner = shared.0.lock().expect("state lock");
            inner
                .finding
                .send(FindCommand::Ring(!inner.finding.state.ringing))?;
        }
        "dnd" => {
            let inner = shared.0.lock().expect("state lock");
            inner.dnd.send(!inner.dnd.state.on)?;
        }
        "quit" => app.exit(0),
        _ => {}
    }
    Ok(())
}

pub fn install(app: &AppHandle, muted: bool) -> tauri::Result<()> {
    let item =
        |id: &str, label: &str, enabled| MenuItem::with_id(app, id, label, enabled, None::<&str>);
    let open = item("open", "Open Tether", true)?;
    let ring = item("ring", "Ring phone", false)?;
    let dnd = item("dnd", "Turn on Do not disturb", false)?;
    let mute = CheckMenuItem::with_id(app, "mute", "Mute pop-ups", true, muted, None::<&str>)?;
    let pause = item("pause", "Mute for 1 hour", !muted)?;
    let quit = item("quit", "Quit", true)?;
    let menu = Menu::with_items(app, &[&open, &ring, &dnd, &mute, &pause, &quit])?;
    app.manage(Controls {
        mute,
        pause,
        ring,
        dnd,
    });
    let mut builder = TrayIconBuilder::new()
        .tooltip("Tether")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            if let Err(problem) = action(app, event.id.as_ref()) {
                app.state::<Shared>().0.lock().expect("state lock").problem = Some(problem);
                refresh(app);
                publish(app);
                show(app);
            }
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
    Ok(())
}
