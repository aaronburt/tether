use std::sync::{
    Arc,
    mpsc::{SyncSender, TrySendError},
};

use tether_link::ScreenVideo;

use crate::{AppHandle, Loudness};

pub type Player = fn(AppHandle) -> SyncSender<VideoPacket>;
pub type Speaker = fn(Loudness) -> SyncSender<SoundPackets>;
pub type SoundPackets = Vec<Vec<u8>>;

#[derive(Debug, Default, Clone, Copy)]
pub struct Players {
    pub video: Option<Player>,
    pub sound: Option<Speaker>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoPacket {
    pub width: u16,
    pub height: u16,
    pub fps: u32,
    pub key: bool,
    pub data: Arc<[u8]>,
}

impl VideoPacket {
    pub(crate) fn new(video: ScreenVideo, fps: u32) -> Self {
        Self {
            width: video.width,
            height: video.height,
            fps,
            key: video.key,
            data: video.data.into(),
        }
    }
}

#[derive(Default)]
pub(crate) struct Playing {
    packets: Option<SyncSender<VideoPacket>>,
    behind: bool,
}

impl Playing {
    pub fn play(
        &mut self,
        packet: VideoPacket,
        open: impl FnOnce() -> SyncSender<VideoPacket>,
    ) -> bool {
        if self.behind && !packet.key {
            return true;
        }
        match self.packets.get_or_insert_with(open).try_send(packet) {
            Ok(()) => {
                self.behind = false;
                true
            }
            Err(problem) => {
                if matches!(problem, TrySendError::Disconnected(_)) {
                    self.packets = None;
                }
                self.behind = true;
                false
            }
        }
    }
}

#[derive(Default)]
pub(crate) struct Speaking {
    packets: Option<SyncSender<SoundPackets>>,
}

impl Speaking {
    pub fn speak(
        &mut self,
        packets: SoundPackets,
        open: impl FnOnce() -> SyncSender<SoundPackets>,
    ) {
        let speaker = self.packets.get_or_insert_with(open);
        if let Err(TrySendError::Disconnected(_)) = speaker.try_send(packets) {
            self.packets = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{Receiver, sync_channel};

    use super::*;

    fn packet(mark: u8, key: bool) -> VideoPacket {
        VideoPacket {
            width: 720,
            height: 1560,
            fps: 30,
            key,
            data: [mark].into(),
        }
    }

    fn marks(packets: &Receiver<VideoPacket>) -> Vec<u8> {
        packets.try_iter().map(|packet| packet.data[0]).collect()
    }

    #[test]
    fn a_player_that_falls_behind_continues_at_the_next_key_picture() {
        let (sender, packets) = sync_channel(2);
        let mut playing = Playing::default();
        let mut opened = Some(sender);
        let mut play =
            |mark, key| playing.play(packet(mark, key), || opened.take().expect("opened twice"));
        assert!(play(1, true));
        assert!(play(2, false));
        assert!(!play(3, false));
        assert!(play(4, false));
        assert_eq!(marks(&packets), [1, 2]);
        assert!(play(5, false));
        assert!(play(6, true));
        assert!(play(7, false));
        assert_eq!(marks(&packets), [6, 7]);
    }

    #[test]
    fn a_key_picture_that_does_not_fit_is_asked_for_again() {
        let (sender, packets) = sync_channel(1);
        let mut playing = Playing::default();
        assert!(playing.play(packet(1, true), || sender));
        assert!(!playing.play(packet(2, true), || unreachable!()));
        assert!(!playing.play(packet(3, true), || unreachable!()));
        assert_eq!(marks(&packets), [1]);
        assert!(playing.play(packet(4, true), || unreachable!()));
        assert_eq!(marks(&packets), [4]);
    }

    #[test]
    fn a_player_that_stopped_is_opened_again_at_a_key_picture() {
        let (stopped, gone) = sync_channel(4);
        let mut playing = Playing::default();
        assert!(playing.play(packet(1, true), || stopped));
        drop(gone);
        assert!(!playing.play(packet(2, false), || unreachable!()));
        assert!(playing.play(packet(3, false), || unreachable!()));
        let (sender, packets) = sync_channel(4);
        assert!(playing.play(packet(4, true), || sender));
        assert_eq!(marks(&packets), [4]);
    }

    #[test]
    fn sound_that_does_not_fit_is_left_out_and_a_speaker_that_stopped_is_opened_again() {
        let (sender, heard) = sync_channel(2);
        let mut speaking = Speaking::default();
        speaking.speak(vec![vec![1]], || sender);
        for mark in 2..5 {
            speaking.speak(vec![vec![mark]], || unreachable!());
        }
        assert_eq!(heard.try_iter().collect::<Vec<_>>(), [[[1]], [[2]]]);
        drop(heard);
        speaking.speak(vec![vec![5]], || unreachable!());
        let (sender, heard) = sync_channel(2);
        speaking.speak(vec![vec![6]], || sender);
        drop(speaking);
        assert_eq!(heard.iter().collect::<Vec<_>>(), [[[6]]]);
    }

    #[test]
    fn a_player_ends_when_sharing_does() {
        let (sender, packets) = sync_channel(4);
        let mut playing = Playing::default();
        assert!(playing.play(packet(1, true), || sender));
        drop(playing);
        assert_eq!(packets.iter().count(), 1);
    }
}
