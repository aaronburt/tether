use serde::{Deserialize, Serialize};

pub const MEDIA_PLAYER: &str = "media-player";
pub const MAX_MEDIA_COVER: usize = 45 * 1024;
pub const MAX_MEDIA_TIME: u64 = 7 * 24 * 60 * 60 * 1000;
pub const MAX_MEDIA_RATE: u32 = 1600;
const NOTICEABLE: u64 = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(deny_unknown_fields)]
pub struct MediaProgress {
    pub session: u32,
    pub position: u64,
    pub duration: Option<u64>,
    pub live: bool,
    pub rate: u32,
    pub can_seek: bool,
}

impl MediaProgress {
    fn end(&self) -> u64 {
        self.duration.unwrap_or(MAX_MEDIA_TIME)
    }

    pub fn after(mut self, passed: u64) -> Self {
        let moved = passed.saturating_mul(u64::from(self.rate)) / 100;
        self.position = self.position.saturating_add(moved).min(self.end());
        self
    }

    pub fn permits(&self, session: u32, position: u64) -> bool {
        self.session == session && self.can_seek && position <= self.end()
    }

    pub(crate) fn fit(mut self) -> Self {
        self.duration = self.duration.filter(|end| *end > 0);
        self.position = self.position.min(self.end());
        self.rate = self.rate.min(MAX_MEDIA_RATE);
        self.live &= self.duration.is_none();
        self.can_seek &= self.duration.is_some();
        self
    }

    pub(crate) fn is_valid(&self) -> bool {
        self.session != 0
            && self
                .duration
                .is_none_or(|end| (1..=MAX_MEDIA_TIME).contains(&end))
            && self.position <= self.end()
            && self.rate <= MAX_MEDIA_RATE
            && !(self.live && self.duration.is_some())
            && !(self.can_seek && self.duration.is_none())
    }

    pub(crate) fn follows(&self, expected: &Self) -> bool {
        let position = expected.position;
        Self { position, ..*self } == *expected && self.position.abs_diff(position) < NOTICEABLE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SONG: MediaProgress = MediaProgress {
        session: 3,
        position: 84_000,
        duration: Some(238_000),
        live: false,
        rate: 100,
        can_seek: true,
    };

    #[test]
    fn the_position_moves_at_the_players_rate_and_stops_at_the_end() {
        assert_eq!(SONG.after(1_500).position, 85_500);
        assert_eq!(SONG.after(u64::MAX).position, 238_000);
        assert_eq!(MediaProgress { rate: 0, ..SONG }.after(60_000), SONG_PAUSED);
        let faster = MediaProgress { rate: 150, ..SONG };
        assert_eq!(faster.after(2_000).position, 87_000);
    }

    const SONG_PAUSED: MediaProgress = MediaProgress { rate: 0, ..SONG };

    #[test]
    fn only_a_position_inside_the_current_track_is_permitted() {
        assert!(SONG.permits(3, 0) && SONG.permits(3, 238_000));
        assert!(!SONG.permits(3, 238_001));
        assert!(!SONG.permits(4, 0));
        let fixed = MediaProgress {
            can_seek: false,
            ..SONG
        };
        assert!(!fixed.permits(3, 0));
    }

    #[test]
    fn small_differences_follow_the_expected_position() {
        let near = MediaProgress {
            position: 84_999,
            ..SONG
        };
        let jumped = MediaProgress {
            position: 85_000,
            ..SONG
        };
        assert!(near.follows(&SONG) && !jumped.follows(&SONG));
        assert!(!SONG_PAUSED.follows(&SONG));
    }

    #[test]
    fn odd_values_from_a_player_are_made_to_fit() {
        let odd = MediaProgress {
            position: 999_999,
            live: true,
            rate: 5_000,
            ..SONG
        }
        .fit();
        assert!(odd.is_valid());
        assert_eq!((odd.position, odd.live), (238_000, false));
        let endless = MediaProgress {
            duration: Some(0),
            live: true,
            ..SONG
        }
        .fit();
        assert!(endless.is_valid() && endless.live && !endless.can_seek);
    }
}
