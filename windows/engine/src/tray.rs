use std::time::{Duration, Instant};

use tether_core::{PhoneStatus, PowerState};

use crate::{AppHandle, Event, FindCommand, Status, host::spawn, publish, set_muted, show};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub id: &'static str,
    pub label: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tray {
    pub tooltip: String,
    pub items: Vec<Item>,
}

fn phone_summary(linked: bool, status: Option<&PhoneStatus>) -> String {
    if !linked {
        return "Phone disconnected".into();
    }
    let Some(status) = status else {
        return "Phone connected".into();
    };
    let level = status
        .battery
        .map_or_else(|| "Battery unknown".into(), |n| format!("{n}%"));
    let power = match status.power {
        PowerState::Charging => "Charging",
        PowerState::Full => "Full",
        PowerState::OnBattery => "On battery",
        PowerState::NotCharging => "Not charging",
        PowerState::Unknown => "Power unknown",
    };
    format!("Phone connected · {level} · {power}")
}

pub fn refresh(app: &AppHandle) {
    app.emit(Event::Tray);
}

pub fn contents(app: &AppHandle) -> Tray {
    let inner = app.state().0.lock().expect("state lock");
    let linked = inner.status == Some(Status::Secured);
    let summary = phone_summary(linked, inner.phone_status.as_ref());
    let find = inner.finding.view();
    let dnd = inner.dnd.view();
    let muted = inner.preferences.muted;
    let paused = inner.paused();
    let item = |id, label: &str, enabled| Item {
        id,
        label: label.into(),
        enabled,
    };
    Tray {
        tooltip: format!("Tether · {summary}"),
        items: vec![
            item("phone", &summary, false),
            item("open", "Open Tether", true),
            item(
                "ring",
                if find.ringing {
                    "Stop ringing"
                } else {
                    "Ring phone"
                },
                linked && (find.can_ring || find.ringing),
            ),
            item(
                "dnd",
                if dnd.on {
                    "Turn off Do not disturb"
                } else {
                    "Turn on Do not disturb"
                },
                linked && dnd.available && (!dnd.on || dnd.can_turn_off),
            ),
            item(
                "mute",
                if muted {
                    "Unmute pop-ups"
                } else {
                    "Mute pop-ups"
                },
                true,
            ),
            item(
                "pause",
                if paused {
                    "Resume pop-ups"
                } else {
                    "Mute for 1 hour"
                },
                !muted,
            ),
            item("quit", "Quit", true),
        ],
    }
}

fn toggle_pause(app: &AppHandle) {
    let shared = app.state();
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
                let shared = app.state();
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

fn act(app: &AppHandle, id: &str) -> Result<(), String> {
    let shared = app.state();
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
        "quit" => app.emit(Event::Quit),
        _ => {}
    }
    Ok(())
}

pub fn action(app: &AppHandle, id: &str) {
    if let Err(problem) = act(app, id) {
        app.state().0.lock().expect("state lock").problem = Some(problem);
        refresh(app);
        publish(app);
        show(app);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tether_core::PhoneNetwork;

    #[test]
    fn tray_distinguishes_empty_unknown_and_disconnected() {
        let mut phone = PhoneStatus {
            name: "Example".into(),
            battery: Some(0),
            power: PowerState::Charging,
            network: PhoneNetwork::Unknown,
        };
        assert_eq!(
            phone_summary(true, Some(&phone)),
            "Phone connected · 0% · Charging"
        );
        assert_eq!(phone_summary(false, Some(&phone)), "Phone disconnected");
        assert_eq!(phone_summary(true, None), "Phone connected");
        phone.battery = None;
        assert_eq!(
            phone_summary(true, Some(&phone)),
            "Phone connected · Battery unknown · Charging"
        );
    }
}
