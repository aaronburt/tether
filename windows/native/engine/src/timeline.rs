use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use tether_core::{MediaProgress, MediaState};
use tokio::{sync::mpsc, time::sleep};

use crate::{AppHandle, publish, spawn};

const SETTLE: Duration = Duration::from_secs(2);
const GONE: &str = "That position is no longer available.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Playhead {
    progress: MediaProgress,
    since: Instant,
}

impl Playhead {
    pub fn new(progress: MediaProgress) -> Self {
        Self {
            progress,
            since: Instant::now(),
        }
    }

    pub fn now(&self) -> MediaProgress {
        let passed = u64::try_from(self.since.elapsed().as_millis()).unwrap_or(u64::MAX);
        self.progress.after(passed)
    }

    pub fn next_second(&self) -> Option<Duration> {
        let now = self.now();
        let moving = now.rate > 0 && now.duration.is_none_or(|end| now.position < end);
        let left = (1000 - now.position % 1000) * 100;
        moving.then(|| Duration::from_millis(left.div_ceil(u64::from(now.rate))))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimelineView {
    pub playhead: Option<Playhead>,
    pub cover: Option<Arc<[u8]>>,
}

#[derive(Default)]
pub(crate) struct Timeline {
    pub seeks: Option<mpsc::Sender<(u32, u64)>>,
    playhead: Option<Playhead>,
    cover: Option<Arc<[u8]>>,
    before_seek: Option<Playhead>,
    turn: u64,
}

impl Timeline {
    pub fn report(&mut self, progress: Option<MediaProgress>) {
        self.playhead = progress.map(Playhead::new);
        self.before_seek = None;
    }

    pub fn show(&mut self, cover: Option<Vec<u8>>) {
        self.cover = cover.map(Arc::from);
    }

    pub fn follow(&mut self, before: Option<&MediaState>, now: Option<&MediaState>) {
        if before.map(|media| media.session) != now.map(|media| media.session) {
            self.report(None);
            self.cover = None;
        } else if before
            .zip(now)
            .is_some_and(|(before, now)| !before.same_track(now))
        {
            self.cover = None;
        }
    }

    pub fn view(&self, playing: Option<u32>) -> Option<TimelineView> {
        self.seeks.as_ref().filter(|_| playing.is_some())?;
        Some(TimelineView {
            playhead: self
                .playhead
                .filter(|playhead| Some(playhead.progress.session) == playing),
            cover: self.cover.clone(),
        })
    }

    fn seek(&mut self, position: u64) -> Result<u64, String> {
        let playhead = self.playhead.ok_or(GONE)?;
        let now = playhead.now();
        if !now.permits(now.session, position) {
            return Err(GONE.into());
        }
        self.seeks
            .as_ref()
            .ok_or("Connect your phone to control playback.")?
            .try_send((now.session, position))
            .map_err(|_| "Could not reach your phone. Try again.")?;
        self.before_seek.get_or_insert(playhead);
        self.playhead = Some(Playhead::new(MediaProgress { position, ..now }));
        self.turn += 1;
        Ok(self.turn)
    }

    fn settle(&mut self, turn: u64) -> bool {
        let unanswered = self.before_seek.take_if(|_| self.turn == turn);
        self.playhead = unanswered.or(self.playhead);
        unanswered.is_some()
    }
}

pub fn seek(app: AppHandle, position: u64) -> Result<(), String> {
    let turn = {
        let shared = app.state();
        let mut inner = shared.0.lock().expect("state lock");
        if inner.preferences.privacy {
            return Err(GONE.into());
        }
        inner.timeline.seek(position)?
    };
    publish(&app);
    spawn(async move {
        sleep(SETTLE).await;
        let reverted = {
            let shared = app.state();
            let mut inner = shared.0.lock().expect("state lock");
            inner.timeline.settle(turn)
        };
        if reverted {
            publish(&app);
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SONG: MediaProgress = MediaProgress {
        session: 3,
        position: 84_000,
        duration: Some(238_000),
        live: false,
        rate: 0,
        can_seek: true,
    };

    fn media(session: u32, title: &str) -> MediaState {
        MediaState {
            session,
            title: title.into(),
            artist: String::new(),
            app: "Player".into(),
            artwork: None,
            playing: false,
            actions: Vec::new(),
        }
    }

    fn ready() -> (Timeline, mpsc::Receiver<(u32, u64)>) {
        let (sender, receiver) = mpsc::channel(4);
        let mut timeline = Timeline {
            seeks: Some(sender),
            ..Timeline::default()
        };
        timeline.report(Some(SONG));
        timeline.show(Some(vec![1]));
        (timeline, receiver)
    }

    fn position(timeline: &Timeline) -> u64 {
        let view = timeline.view(Some(3)).unwrap();
        view.playhead.unwrap().now().position
    }

    #[test]
    fn a_jump_shows_at_once_and_goes_back_when_the_phone_does_not_answer() {
        let (mut timeline, mut sent) = ready();
        let first = timeline.seek(100_000).unwrap();
        let second = timeline.seek(120_000).unwrap();
        assert_eq!(sent.try_recv(), Ok((3, 100_000)));
        assert_eq!(sent.try_recv(), Ok((3, 120_000)));
        assert_eq!(position(&timeline), 120_000);
        assert!(!timeline.settle(first));
        assert!(timeline.settle(second));
        assert_eq!(position(&timeline), 84_000);
    }

    #[test]
    fn the_phones_answer_to_a_jump_stays() {
        let (mut timeline, _sent) = ready();
        let turn = timeline.seek(120_000).unwrap();
        timeline.report(Some(MediaProgress {
            position: 121_000,
            ..SONG
        }));
        assert!(!timeline.settle(turn));
        assert_eq!(position(&timeline), 121_000);
    }

    #[test]
    fn a_jump_that_the_player_does_not_allow_is_not_sent() {
        let (mut timeline, mut sent) = ready();
        assert!(timeline.seek(238_001).is_err());
        timeline.report(Some(MediaProgress {
            can_seek: false,
            ..SONG
        }));
        assert!(timeline.seek(1).is_err());
        timeline.report(None);
        assert!(timeline.seek(1).is_err());
        assert!(sent.try_recv().is_err());
    }

    #[test]
    fn a_new_track_drops_the_cover_and_a_new_player_drops_both() {
        let (mut timeline, _sent) = ready();
        let (one, two) = (media(3, "One"), media(3, "Two"));
        let paused = MediaState {
            playing: true,
            ..one.clone()
        };
        timeline.follow(Some(&one), Some(&paused));
        assert!(timeline.view(Some(3)).unwrap().cover.is_some());
        timeline.follow(Some(&one), Some(&two));
        let view = timeline.view(Some(3)).unwrap();
        assert!(view.cover.is_none() && view.playhead.is_some());
        timeline.follow(Some(&two), Some(&media(4, "Two")));
        assert_eq!(timeline.view(Some(4)).unwrap().playhead, None);
        assert_eq!(timeline.view(None), None);
        timeline.seeks = None;
        assert_eq!(timeline.view(Some(4)), None);
    }

    #[test]
    fn the_clock_ticks_on_each_second_of_the_track() {
        let moving = MediaProgress {
            position: 84_400,
            rate: 200,
            ..SONG
        };
        let wait = Playhead::new(moving).next_second().unwrap();
        assert!(wait <= Duration::from_millis(300) && wait >= Duration::from_millis(200));
        assert_eq!(Playhead::new(SONG).next_second(), None);
        let over = MediaProgress {
            position: 238_000,
            ..moving
        };
        assert_eq!(Playhead::new(over).next_second(), None);
    }
}
