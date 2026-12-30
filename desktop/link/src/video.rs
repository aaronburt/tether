use std::time::{Duration, Instant};

use tether_core::{MAX_SCREEN_FRAME_BYTES, Message};

pub const REFRESH_AFTER: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenVideo {
    pub frame_id: u32,
    pub width: u16,
    pub height: u16,
    pub key: bool,
    pub data: Vec<u8>,
}

pub struct VideoPart<'a> {
    pub frame_id: u32,
    pub chunk: u16,
    pub total: u16,
    pub width: u16,
    pub height: u16,
    pub key: bool,
    pub data: &'a str,
}

struct Growing {
    frame: ScreenVideo,
    next: u16,
    total: u16,
}

#[derive(Default)]
pub struct VideoJoiner {
    growing: Option<Growing>,
    last: Option<u32>,
    asked: Option<Instant>,
}

impl VideoJoiner {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn push(&mut self, part: VideoPart<'_>) -> Option<ScreenVideo> {
        let joined = self.join(&part);
        if joined.is_none() {
            self.growing = None;
            self.last = None;
        }
        joined.flatten()
    }

    pub fn wants_refresh(&mut self, now: Instant) -> bool {
        let lost = self.last.is_none() && self.growing.is_none();
        let recent = self
            .asked
            .is_some_and(|asked| now.duration_since(asked) < REFRESH_AFTER);
        if lost && !recent {
            self.asked = Some(now);
        }
        lost && !recent
    }

    fn join(&mut self, part: &VideoPart<'_>) -> Option<Option<ScreenVideo>> {
        let data = Message::video_chunk_bytes(part.data, part.chunk)?;
        if part.chunk == 0 {
            let follows = self
                .last
                .is_some_and(|last| last.wrapping_add(1) == part.frame_id);
            if self.growing.is_some() || !(part.key || follows) {
                return None;
            }
            self.growing = Some(Growing {
                frame: ScreenVideo {
                    frame_id: part.frame_id,
                    width: part.width,
                    height: part.height,
                    key: part.key,
                    data: Vec::new(),
                },
                next: 0,
                total: part.total,
            });
        }
        let growing = self.growing.as_mut()?;
        let frame = &mut growing.frame;
        let belongs = frame.frame_id == part.frame_id
            && growing.next == part.chunk
            && growing.total == part.total
            && part.chunk < part.total
            && (frame.width, frame.height, frame.key) == (part.width, part.height, part.key)
            && frame.data.len() + data.len() <= MAX_SCREEN_FRAME_BYTES;
        if !belongs {
            return None;
        }
        frame.data.extend(data);
        growing.next += 1;
        if growing.next < growing.total {
            return Some(None);
        }
        let frame = self.growing.take()?.frame;
        self.last = Some(frame.frame_id);
        Some(Some(frame))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tether_core::ScreenVideoChunk;

    #[derive(Clone, Copy)]
    struct Sent(u32, u16, u16, bool);

    fn push(joiner: &mut VideoJoiner, Sent(frame_id, chunk, total, key): Sent) -> Option<u32> {
        push_sized(joiner, Sent(frame_id, chunk, total, key), 720).map(|frame| frame.frame_id)
    }

    fn push_sized(
        joiner: &mut VideoJoiner,
        Sent(frame_id, chunk, total, key): Sent,
        width: u16,
    ) -> Option<ScreenVideo> {
        let message = Message::screen_video(ScreenVideoChunk {
            frame_id,
            chunk,
            total,
            width,
            height: 1600,
            key,
            data: if chunk == 0 {
                b"\0\0\0\x01head".to_vec()
            } else {
                vec![chunk as u8; 3]
            },
        })
        .unwrap();
        let Message::ScreenVideo { data, .. } = message else {
            unreachable!();
        };
        joiner.push(VideoPart {
            frame_id,
            chunk,
            total,
            width,
            height: 1600,
            key,
            data: &data,
        })
    }

    #[test]
    fn joins_parts_in_order_and_follows_frame_numbers_across_the_wrap() {
        let mut joiner = VideoJoiner::default();
        assert_eq!(push(&mut joiner, Sent(u32::MAX, 0, 3, true)), None);
        assert_eq!(push(&mut joiner, Sent(u32::MAX, 1, 3, true)), None);
        let whole = push_sized(&mut joiner, Sent(u32::MAX, 2, 3, true), 720).unwrap();
        assert_eq!(whole.data, b"\0\0\0\x01head\x01\x01\x01\x02\x02\x02");
        assert!(whole.key);
        assert_eq!(push(&mut joiner, Sent(0, 0, 1, false)), Some(0));
        assert_eq!(push(&mut joiner, Sent(1, 0, 1, false)), Some(1));
        assert!(!joiner.wants_refresh(Instant::now()));
    }

    #[test]
    fn a_gap_shows_nothing_until_the_next_key_picture() {
        for broken in [
            Sent(3, 0, 1, false),
            Sent(2, 1, 2, false),
            Sent(1, 0, 1, false),
        ] {
            let mut joiner = VideoJoiner::default();
            assert_eq!(push(&mut joiner, Sent(1, 0, 1, true)), Some(1));
            assert_eq!(push(&mut joiner, broken), None);
            assert_eq!(push(&mut joiner, Sent(4, 0, 1, false)), None);
            assert!(joiner.wants_refresh(Instant::now()));
            assert_eq!(push(&mut joiner, Sent(5, 0, 1, true)), Some(5));
            assert_eq!(push(&mut joiner, Sent(6, 0, 1, false)), Some(6));
            assert!(!joiner.wants_refresh(Instant::now()));
        }
    }

    #[test]
    fn parts_that_disagree_are_dropped() {
        for wrong in [
            Sent(1, 0, 3, true),
            Sent(1, 2, 3, true),
            Sent(1, 1, 2, true),
            Sent(1, 1, 3, false),
            Sent(2, 1, 3, true),
        ] {
            let mut joiner = VideoJoiner::default();
            assert_eq!(push(&mut joiner, Sent(1, 0, 3, true)), None);
            assert_eq!(push(&mut joiner, wrong), None);
            assert_eq!(push(&mut joiner, Sent(1, 2, 3, true)), None);
            assert!(joiner.wants_refresh(Instant::now()));
        }
        let mut joiner = VideoJoiner::default();
        push(&mut joiner, Sent(1, 0, 2, true));
        assert_eq!(push_sized(&mut joiner, Sent(1, 1, 2, true), 722), None);
        assert!(joiner.wants_refresh(Instant::now()));
    }

    #[test]
    fn asks_for_a_refresh_at_most_once_a_second() {
        let mut joiner = VideoJoiner::default();
        let now = Instant::now();
        assert!(joiner.wants_refresh(now));
        assert!(!joiner.wants_refresh(now + REFRESH_AFTER / 2));
        assert!(joiner.wants_refresh(now + REFRESH_AFTER));
    }
}
