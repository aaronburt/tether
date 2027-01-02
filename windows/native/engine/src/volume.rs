use std::{
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
    },
    time::Duration,
};

use tether_core::MediaVolume;
use tokio::{sync::watch, time::sleep};

use crate::{AppHandle, publish, spawn, update_preferences};

const SETTLE: Duration = Duration::from_secs(1);
pub const LOUDEST: u8 = 100;

#[derive(Debug, Clone)]
pub struct Loudness(Arc<AtomicU8>);

impl Default for Loudness {
    fn default() -> Self {
        Self(Arc::new(AtomicU8::new(LOUDEST)))
    }
}

impl Loudness {
    pub fn percent(&self) -> u8 {
        self.0.load(Ordering::Relaxed)
    }

    pub fn set(&self, percent: u8) {
        self.0.store(percent.min(LOUDEST), Ordering::Relaxed);
    }

    pub fn gain(&self) -> f32 {
        (f32::from(self.percent()) / f32::from(LOUDEST)).powi(2)
    }
}

#[derive(Default)]
pub(crate) struct PhoneVolume {
    pub control: Option<watch::Sender<Option<(u32, u32)>>>,
    pub reported: Option<MediaVolume>,
    wanted: Option<u32>,
    turn: u64,
}

impl PhoneVolume {
    pub fn view(&self, playing: Option<u32>) -> Option<MediaVolume> {
        let reported = self
            .reported
            .filter(|volume| self.control.is_some() && Some(volume.session) == playing)?;
        Some(MediaVolume {
            level: self.wanted.unwrap_or(reported.level).min(reported.max),
            ..reported
        })
    }

    fn want(&mut self, playing: Option<u32>, level: u32) -> Result<u64, String> {
        let volume = self
            .view(playing)
            .filter(|volume| level <= volume.max)
            .ok_or("That volume control is no longer available.")?;
        let sent = self
            .control
            .as_ref()
            .is_some_and(|control| control.send(Some((volume.session, level))).is_ok());
        if !sent {
            return Err("Could not reach your phone. Try again.".into());
        }
        self.wanted = Some(level);
        self.turn += 1;
        Ok(self.turn)
    }

    fn settle(&mut self, turn: u64) -> bool {
        self.turn == turn && self.wanted.take().is_some()
    }
}

pub fn set_phone_volume(app: AppHandle, level: u32) -> Result<(), String> {
    let turn = {
        let shared = app.state();
        let mut inner = shared.0.lock().expect("state lock");
        if inner.preferences.privacy || inner.screen.sound_here() {
            return Err("That volume control is no longer available.".into());
        }
        let playing = inner.media.as_ref().map(|media| media.session);
        inner.volume.want(playing, level)?
    };
    publish(&app);
    spawn(async move {
        sleep(SETTLE).await;
        let settled = {
            let shared = app.state();
            let mut inner = shared.0.lock().expect("state lock");
            inner.volume.settle(turn)
        };
        if settled {
            publish(&app);
        }
    });
    Ok(())
}

pub fn set_sound_volume(app: AppHandle, percent: u8) -> Result<(), String> {
    let loudness = {
        let shared = app.state();
        let mut inner = shared.0.lock().expect("state lock");
        inner.screen.mute(false)?;
        inner.screen.loudness.set(percent);
        inner.screen.loudness.clone()
    };
    publish(&app);
    spawn(async move {
        sleep(SETTLE).await;
        if loudness.percent() == percent {
            let _ = update_preferences(&app, |preferences| {
                preferences.sound_volume = Some(percent);
            });
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(session: u32, level: u32) -> Option<MediaVolume> {
        Some(MediaVolume {
            session,
            level,
            max: 15,
        })
    }

    #[test]
    fn a_chosen_level_shows_at_once_and_then_gives_way_to_the_phone() {
        let (control, mut sent) = watch::channel(None);
        let mut volume = PhoneVolume {
            control: Some(control),
            reported: at(3, 6),
            ..PhoneVolume::default()
        };
        let first = volume.want(Some(3), 9).unwrap();
        let second = volume.want(Some(3), 12).unwrap();
        assert_eq!(*sent.borrow_and_update(), Some((3, 12)));
        volume.reported = at(3, 9);
        assert_eq!(volume.view(Some(3)), at(3, 12));
        assert!(!volume.settle(first));
        assert_eq!(volume.view(Some(3)), at(3, 12));
        assert!(volume.settle(second));
        assert_eq!(volume.view(Some(3)), at(3, 9));
        assert!(!volume.settle(second));
    }

    #[test]
    fn a_level_needs_a_phone_that_takes_it_and_the_player_it_was_meant_for() {
        let mut volume = PhoneVolume {
            reported: at(3, 6),
            ..PhoneVolume::default()
        };
        assert_eq!(volume.view(Some(3)), None);
        let (control, sent) = watch::channel(None);
        volume.control = Some(control);
        assert_eq!(volume.view(Some(3)), at(3, 6));
        for playing in [None, Some(4)] {
            assert_eq!(volume.view(playing), None);
            assert!(volume.want(playing, 6).is_err());
        }
        assert!(volume.want(Some(3), 16).is_err());
        assert_eq!(*sent.borrow(), None);
        drop(sent);
        assert!(volume.want(Some(3), 9).is_err());
        assert_eq!(volume.view(Some(3)), at(3, 6));
    }

    #[test]
    fn loudness_runs_from_silence_to_the_sound_as_it_came() {
        let loudness = Loudness::default();
        assert_eq!(loudness.gain(), 1.0);
        loudness.set(50);
        assert_eq!(loudness.gain(), 0.25);
        loudness.set(0);
        assert_eq!(loudness.gain(), 0.0);
        loudness.set(200);
        assert_eq!(loudness.percent(), LOUDEST);
    }
}
