use std::{
    collections::VecDeque,
    sync::mpsc::{Receiver, TryRecvError},
};

use crate::SoundPackets;

pub const RATE: usize = 48_000;
const SPARE: usize = milliseconds(40);
const MOST_SPARE: usize = milliseconds(160);
const STEP: usize = milliseconds(20);
const MESSAGE: usize = milliseconds(40);
const MOST: usize = milliseconds(300);
const WINDOW: usize = milliseconds(2_000);
const CALM: usize = milliseconds(10_000);
const BLEND: usize = milliseconds(5);
const QUIET: f32 = 0.001;
const IDLE: usize = milliseconds(2_000);
const MISSED_AFTER_A_PROBLEM: usize = 12;

pub type Frame = [f32; 2];

const fn milliseconds(count: usize) -> usize {
    RATE / 1_000 * count
}

pub struct SoundBuffer {
    waiting: VecDeque<Frame>,
    playing: bool,
    last: Frame,
    spare: usize,
    least: usize,
    window: usize,
    calm: usize,
    idle: usize,
    gain: Option<f32>,
    wanted_gain: f32,
}

impl Default for SoundBuffer {
    fn default() -> Self {
        Self {
            waiting: VecDeque::new(),
            playing: false,
            last: Frame::default(),
            spare: SPARE,
            least: usize::MAX,
            window: 0,
            calm: 0,
            idle: 0,
            gain: None,
            wanted_gain: 1.0,
        }
    }
}

impl SoundBuffer {
    pub fn add(&mut self, sound: impl IntoIterator<Item = Frame>) {
        self.idle = 0;
        self.waiting.extend(sound);
        if self.waiting.len() > MOST {
            self.skip(self.waiting.len() - self.enough());
        }
    }

    pub fn set_gain(&mut self, gain: f32) {
        self.wanted_gain = gain;
    }

    pub fn fill(&mut self, out: &mut [Frame]) {
        self.idle += out.len();
        if !self.playing && self.waiting.len() >= self.enough() {
            self.playing = true;
            self.watch_again();
        }
        for frame in &mut *out {
            *frame = self.next().unwrap_or_default();
        }
        if self.playing {
            self.watch(out.len());
        }
        self.soften(out);
    }

    fn soften(&mut self, out: &mut [Frame]) {
        let wanted = self.wanted_gain;
        let before = self.gain.replace(wanted).unwrap_or(wanted);
        let length = out.len() as f32;
        for (at, frame) in out.iter_mut().enumerate() {
            let gain = before + (wanted - before) * (at + 1) as f32 / length;
            *frame = frame.map(|side| side * gain);
        }
    }

    fn next(&mut self) -> Option<Frame> {
        if !self.playing {
            return None;
        }
        let next = self.waiting.pop_front();
        match next {
            Some(frame) => self.last = frame,
            None => self.ran_out(),
        }
        next
    }

    fn enough(&self) -> usize {
        self.spare + MESSAGE
    }

    fn ran_out(&mut self) {
        self.playing = false;
        if self.last.iter().any(|side| side.abs() > QUIET) {
            self.spare = (self.spare + STEP).min(MOST_SPARE);
            self.calm = 0;
        }
    }

    fn watch(&mut self, played: usize) {
        self.least = self.least.min(self.waiting.len());
        self.window += played;
        self.calm += played;
        if self.calm >= CALM {
            self.calm = 0;
            self.spare = (self.spare - STEP).max(SPARE);
        }
        if self.window >= WINDOW {
            if self.least >= self.spare + STEP {
                self.skip(self.least - self.spare);
            }
            self.watch_again();
        }
    }

    fn watch_again(&mut self) {
        self.least = usize::MAX;
        self.window = 0;
    }

    fn skip(&mut self, count: usize) {
        for at in 0..BLEND {
            let share = at as f32 / BLEND as f32;
            let before = self.waiting[at];
            let after = &mut self.waiting[count + at];
            for (after, before) in after.iter_mut().zip(before) {
                *after = before + (*after - before) * share;
            }
        }
        self.waiting.drain(..count);
    }
}

pub trait Output {
    fn play(&mut self, sound: &mut SoundBuffer) -> bool;
}

enum Ending {
    Closed,
    Idle,
    Lost,
}

pub fn speak<O: Output>(
    packets: &Receiver<SoundPackets>,
    mut decode: impl FnMut(&[u8]) -> Vec<Frame>,
    mut open: impl FnMut() -> Option<O>,
    gain: impl Fn() -> f32,
) {
    while let Ok(first) = packets.recv() {
        let mut buffer = SoundBuffer::default();
        let mut hear = |buffer: &mut SoundBuffer, message: SoundPackets| {
            for packet in &message {
                buffer.add(decode(packet));
            }
        };
        hear(&mut buffer, first);
        let ending = open().map_or(Ending::Lost, |mut output| {
            loop {
                buffer.set_gain(gain());
                match packets.try_recv() {
                    Ok(message) => hear(&mut buffer, message),
                    Err(TryRecvError::Disconnected) => return Ending::Closed,
                    Err(TryRecvError::Empty) if buffer.idle >= IDLE => return Ending::Idle,
                    Err(TryRecvError::Empty) if !output.play(&mut buffer) => return Ending::Lost,
                    Err(TryRecvError::Empty) => {}
                }
            }
        });
        match ending {
            Ending::Closed => return,
            Ending::Idle => {}
            Ending::Lost => packets.iter().take(MISSED_AFTER_A_PROBLEM).for_each(drop),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{
        cell::RefCell,
        rc::Rc,
        sync::mpsc::{SyncSender, sync_channel},
    };

    use super::*;

    const SENT: usize = 2_048;
    const TICK: usize = milliseconds(10);

    #[derive(Default)]
    struct Listener {
        buffer: SoundBuffer,
        sent: usize,
        played: Vec<Frame>,
    }

    impl Listener {
        fn arrive(&mut self) {
            let from = self.sent;
            self.sent += SENT;
            self.buffer.add((from..self.sent).map(marked));
        }

        fn play(&mut self, duration: usize) {
            for _ in 0..duration / TICK {
                let mut out = [[9.0; 2]; TICK];
                self.buffer.fill(&mut out);
                self.played.extend(out);
            }
        }

        fn stream(&mut self, duration: usize, late: usize) {
            let (start, sent) = (self.played.len(), self.sent);
            while self.played.len() < start + duration {
                while self.sent - sent + late < self.played.len() - start {
                    self.arrive();
                }
                self.play(TICK);
            }
        }

        fn silent(&self, from: usize) -> usize {
            self.played[from..]
                .iter()
                .filter(|frame| frame[0] == 0.0)
                .count()
        }
    }

    fn marked(at: usize) -> Frame {
        let loud = 0.25 + (at % 1_000) as f32 / 2_000.0;
        [loud, -loud]
    }

    #[test]
    fn sound_waits_for_a_little_more_than_one_message_and_then_plays_in_order() {
        let mut listener = Listener::default();
        listener.arrive();
        listener.play(TICK);
        assert_eq!(listener.silent(0), TICK);
        listener.arrive();
        listener.play(TICK * 4);
        let heard: Vec<Frame> = (0..TICK * 4).map(marked).collect();
        assert!(listener.played[TICK..] == heard);
    }

    #[test]
    fn steady_sound_plays_without_a_gap_or_a_skip() {
        let mut listener = Listener::default();
        listener.stream(milliseconds(30_000), 0);
        let first = listener.silent(0);
        assert!(first <= milliseconds(100), "{first}");
        let heard: Vec<Frame> = (0..listener.played.len() - first).map(marked).collect();
        assert!(listener.played[first..] == heard);
        assert!(listener.buffer.waiting.len() < milliseconds(110));
    }

    #[test]
    fn a_burst_after_a_stall_is_cut_short_so_sound_stays_with_the_picture() {
        let mut listener = Listener::default();
        listener.stream(milliseconds(1_000), 0);
        for _ in 0..40 {
            listener.arrive();
            assert!(listener.buffer.waiting.len() <= MOST);
        }
    }

    #[test]
    fn sound_that_stays_behind_catches_up_within_seconds() {
        let mut listener = Listener::default();
        listener.stream(milliseconds(1_000), 0);
        for _ in 0..4 {
            listener.arrive();
        }
        let behind = listener.buffer.waiting.len();
        assert!(behind > milliseconds(200), "{behind}");
        let from = listener.played.len();
        listener.stream(milliseconds(5_000), 0);
        assert_eq!(listener.silent(from), 0);
        let left = listener.buffer.waiting.len();
        assert!(left < milliseconds(110), "{left}");
    }

    #[test]
    fn a_skip_blends_instead_of_clicking() {
        let mut buffer = SoundBuffer::default();
        let loud = |level: f32, length| std::iter::repeat_n([level; 2], length);
        buffer.add(loud(0.5, milliseconds(200)));
        buffer.add(loud(-0.5, milliseconds(150)));
        let mut out = vec![Frame::default(); milliseconds(60)];
        buffer.fill(&mut out);
        let steepest = out
            .windows(2)
            .map(|pair| (pair[1][0] - pair[0][0]).abs())
            .fold(0.0, f32::max);
        assert!(steepest < 0.01, "{steepest}");
        assert_eq!((out[0][0], out[BLEND][0]), (0.5, -0.5));
    }

    #[test]
    fn gaps_make_it_wait_longer_until_the_link_is_calm_again() {
        let mut listener = Listener::default();
        listener.stream(milliseconds(500), 0);
        for _ in 0..20 {
            listener.play(milliseconds(300));
            assert!(!listener.buffer.playing);
            listener.stream(milliseconds(300), 0);
            assert!(listener.buffer.playing);
        }
        assert_eq!(listener.buffer.spare, MOST_SPARE);
        listener.stream(milliseconds(70_000), 0);
        assert_eq!(listener.buffer.spare, SPARE);
        assert!(listener.buffer.waiting.len() < milliseconds(110));
    }

    #[test]
    fn the_volume_glides_to_a_new_level_without_a_click() {
        let mut buffer = SoundBuffer::default();
        buffer.add([[0.8; 2]; SENT * 4]);
        let mut play = |gain| {
            buffer.set_gain(gain);
            let mut out = vec![Frame::default(); TICK];
            buffer.fill(&mut out);
            out
        };
        assert!(play(0.5).iter().all(|frame| frame[0] == 0.4));
        let down = play(0.0);
        assert!(down[0][0] > 0.39 && down[TICK - 1] == [0.0; 2]);
        assert!(down.windows(2).all(|pair| pair[1][0] < pair[0][0]));
        assert!(play(0.0).iter().all(|frame| *frame == [0.0; 2]));
        let up = play(1.0);
        assert!(up[0][0] < 0.01 && up[TICK - 1] == [0.8; 2]);
    }

    #[test]
    fn sound_that_ends_in_silence_is_not_a_gap() {
        let mut buffer = SoundBuffer::default();
        buffer.add((0..SENT * 2).map(marked));
        buffer.add([[0.0; 2]; SENT]);
        let mut out = [Frame::default(); SENT * 4];
        buffer.fill(&mut out);
        assert!(!buffer.playing);
        assert_eq!(buffer.spare, SPARE);
        assert!(buffer.waiting.is_empty());
    }

    #[derive(Default)]
    struct Room {
        opened: usize,
        closed: usize,
        heard: Vec<f32>,
        sender: Option<SyncSender<SoundPackets>>,
        send_when_closed: Vec<SoundPackets>,
        works_for: usize,
    }

    struct Speaker(Rc<RefCell<Room>>);

    impl Output for Speaker {
        fn play(&mut self, sound: &mut SoundBuffer) -> bool {
            let mut out = [Frame::default(); TICK];
            sound.fill(&mut out);
            let mut room = self.0.borrow_mut();
            let heard = out.iter().map(|frame| frame[0]).filter(|side| *side != 0.0);
            room.heard.extend(heard);
            room.works_for -= 1;
            room.works_for > 0
        }
    }

    impl Drop for Speaker {
        fn drop(&mut self) {
            let mut room = self.0.borrow_mut();
            room.closed += 1;
            if let Some(sender) = room.sender.take() {
                for message in std::mem::take(&mut room.send_when_closed) {
                    sender.send(message).unwrap();
                }
            }
        }
    }

    fn message(level: u8) -> SoundPackets {
        vec![vec![level]; 2]
    }

    fn room(before: Vec<SoundPackets>, works_for: usize, after: Vec<SoundPackets>) -> Room {
        let (sender, packets) = sync_channel(before.len() + after.len());
        for message in before {
            sender.send(message).unwrap();
        }
        let room = Rc::new(RefCell::new(Room {
            sender: Some(sender),
            send_when_closed: after,
            works_for,
            ..Room::default()
        }));
        let open = || {
            let mut inside = room.borrow_mut();
            inside.opened += 1;
            if inside.opened > 1 {
                inside.works_for = usize::MAX;
            }
            Some(Speaker(room.clone()))
        };
        speak(
            &packets,
            |packet| vec![[f32::from(packet[0]) / 100.0; 2]; 1_024],
            open,
            || 1.0,
        );
        Rc::into_inner(room).unwrap().into_inner()
    }

    #[test]
    fn the_output_closes_when_sound_stops_and_opens_for_the_next_sound() {
        let sound = |level| vec![message(level); 4];
        let room = room(
            sound(10),
            usize::MAX,
            [sound(20), vec![message(20); 1]].concat(),
        );
        assert_eq!((room.opened, room.closed), (2, 2));
        assert_eq!(room.heard, vec![0.1; 4 * SENT]);
    }

    #[test]
    fn an_output_that_is_lost_is_opened_again_a_little_later() {
        let missed = vec![message(20); MISSED_AFTER_A_PROBLEM];
        let room = room(
            vec![message(10); 4],
            3,
            [missed, vec![message(30); 4]].concat(),
        );
        assert_eq!((room.opened, room.closed), (2, 2));
        assert_eq!(room.heard, vec![0.1; 3 * TICK]);
    }

    #[test]
    fn a_pc_without_an_output_drops_sound_until_the_phone_is_done() {
        let (sender, packets) = sync_channel(40);
        for _ in 0..40 {
            sender.send(message(10)).unwrap();
        }
        drop(sender);
        let mut tries = 0;
        speak(
            &packets,
            |_| vec![Frame::default(); 1_024],
            || {
                tries += 1;
                None::<Speaker>
            },
            || 1.0,
        );
        assert_eq!(tries, 4);
        assert!(packets.recv().is_err());
    }
}
