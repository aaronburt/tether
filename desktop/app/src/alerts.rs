use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, async_runtime::spawn};
use tether_core::{PhoneStatus, PowerState};

use crate::{Inner, Shared, Status, StopOnDrop, toast};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AlertSettings {
    pub low: bool,
    pub charged: bool,
    pub full: bool,
    pub disconnect_minutes: u8,
}

impl AlertSettings {
    pub fn valid(self) -> bool {
        matches!(self.disconnect_minutes, 0 | 1 | 2 | 5 | 10 | 30)
    }

    pub fn battery(self, before: Option<u8>, phone: &PhoneStatus) -> Option<String> {
        let old = before?;
        let level = phone.battery?;
        let charging = matches!(phone.power, PowerState::Charging | PowerState::Full);
        if self.low && old > 15 && level <= 15 && !charging {
            Some(format!("Battery low at {level}%."))
        } else if self.full && old < 100 && level == 100 {
            Some("Fully charged.".into())
        } else if self.charged && old < 80 && level >= 80 && charging {
            Some(format!("Charged to {level}%."))
        } else {
            None
        }
    }
}

impl Inner {
    pub fn phone_alerts_enabled(&self) -> bool {
        !self.preferences.muted && !self.paused()
    }

    pub fn record_disconnect(&mut self, status: &Status) -> bool {
        if *status == Status::Secured {
            self.disconnected_at = None;
            self.disconnect_timer = None;
        } else if self.status == Some(Status::Secured) {
            self.disconnected_at = Some(Instant::now());
            return true;
        }
        false
    }

    fn disconnect_deadline(&self) -> Option<Instant> {
        let settings = self.preferences.alerts;
        if !settings.valid() || settings.disconnect_minutes == 0 {
            return None;
        }
        Some(
            self.disconnected_at?
                + Duration::from_secs(u64::from(settings.disconnect_minutes) * 60),
        )
    }

    fn take_disconnect(&mut self, deadline: Instant) -> bool {
        if self.disconnect_deadline() != Some(deadline) {
            return false;
        }
        self.disconnected_at = None;
        self.phone_alerts_enabled()
    }

    pub fn schedule_disconnect(&mut self, app: &AppHandle) {
        self.disconnect_timer = None;
        let Some(deadline) = self.disconnect_deadline() else {
            return;
        };
        let app = app.clone();
        self.disconnect_timer = Some(StopOnDrop(spawn(async move {
            tokio::time::sleep_until(deadline.into()).await;
            let shared = app.state::<Shared>();
            let notify = shared
                .0
                .lock()
                .expect("state lock")
                .take_disconnect(deadline);
            if notify {
                toast::show(
                    &app,
                    "Phone disconnected",
                    "Tether is trying to reconnect.",
                    None,
                );
            }
        })));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tether_core::PhoneNetwork;

    const ALL: AlertSettings = AlertSettings {
        low: true,
        charged: true,
        full: true,
        disconnect_minutes: 2,
    };

    fn phone(battery: Option<u8>, power: PowerState) -> PhoneStatus {
        PhoneStatus {
            name: "Phone".into(),
            network: PhoneNetwork::Mobile,
            battery,
            power,
        }
    }

    #[test]
    fn alerts_only_on_crossings_in_the_right_direction() {
        let low = phone(Some(14), PowerState::OnBattery);
        let charged = phone(Some(81), PowerState::Charging);
        let full = phone(Some(100), PowerState::Full);
        assert_eq!(
            ALL.battery(Some(16), &low).as_deref(),
            Some("Battery low at 14%.")
        );
        assert_eq!(
            ALL.battery(Some(79), &charged).as_deref(),
            Some("Charged to 81%.")
        );
        assert_eq!(
            ALL.battery(Some(79), &full).as_deref(),
            Some("Fully charged.")
        );
        assert_eq!(ALL.battery(Some(15), &low), None);
        assert_eq!(ALL.battery(Some(80), &charged), None);
        assert_eq!(ALL.battery(Some(100), &full), None);
        assert_eq!(
            ALL.battery(Some(16), &phone(Some(15), PowerState::Charging)),
            None
        );
        assert_eq!(
            ALL.battery(Some(79), &phone(Some(80), PowerState::OnBattery)),
            None
        );
        assert_eq!(ALL.battery(None, &low), None);
        assert_eq!(
            ALL.battery(Some(16), &phone(None, PowerState::Unknown)),
            None
        );
        assert_eq!(AlertSettings::default().battery(Some(16), &low), None);
    }

    #[test]
    fn initial_wait_does_not_alert_and_reconnecting_cancels_a_pending_alert() {
        let mut inner = Inner::default();
        inner.preferences.alerts = ALL;
        assert!(!inner.record_disconnect(&Status::WaitingForPhone));
        assert_eq!(inner.disconnect_deadline(), None);
        inner.status = Some(Status::Secured);
        assert!(inner.record_disconnect(&Status::Connecting));
        let deadline = inner.disconnect_deadline().unwrap();
        inner.status = Some(Status::Connecting);
        assert!(!inner.record_disconnect(&Status::WaitingForPhone));
        assert_eq!(inner.disconnect_deadline(), Some(deadline));
        assert!(!inner.record_disconnect(&Status::Secured));
        assert!(!inner.take_disconnect(deadline));
    }

    #[test]
    fn pending_disconnect_fires_once_and_obeys_changes_to_delay_and_mute() {
        let mut inner = Inner::default();
        inner.preferences.alerts = ALL;
        assert_eq!(inner.disconnect_deadline(), None);
        let lost = Instant::now();
        inner.disconnected_at = Some(lost);
        let first = lost + Duration::from_secs(120);
        assert_eq!(inner.disconnect_deadline(), Some(first));
        inner.preferences.alerts.disconnect_minutes = 5;
        assert!(!inner.take_disconnect(first));
        let later = lost + Duration::from_secs(300);
        assert!(inner.take_disconnect(later));
        assert!(!inner.take_disconnect(later));
        inner.disconnected_at = Some(lost);
        inner.preferences.muted = true;
        assert!(!inner.take_disconnect(later));
        inner.preferences.muted = false;
        assert!(!inner.take_disconnect(later));
        inner.disconnected_at = Some(lost);
        inner.preferences.alerts.disconnect_minutes = 0;
        assert_eq!(inner.disconnect_deadline(), None);
        inner.preferences.alerts.disconnect_minutes = 255;
        assert!(!inner.preferences.alerts.valid());
    }
}
