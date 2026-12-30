use std::time::{Duration, Instant};

use tether_core::{
    MAX_SCREEN_CHUNKS, MAX_SCREEN_DIMENSION, MAX_SCREEN_FRAME_BYTES, Message, ScreenControl,
};

pub const FRAME_EXPIRY: Duration = Duration::from_secs(2);
const JPEG_SOI: &[u8] = b"\xff\xd8";

#[derive(Debug, Clone, PartialEq)]
pub enum ScreenCommand {
    Start,
    Stop,
    Refresh,
    Control(ScreenControl),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenFrame {
    pub frame_id: u32,
    pub width: u16,
    pub height: u16,
    pub jpeg: Vec<u8>,
}

pub struct IncomingChunk<'a> {
    pub frame_id: u32,
    pub chunk: u16,
    pub total: u16,
    pub width: u16,
    pub height: u16,
    pub data: &'a str,
}

struct PartialFrame {
    frame_id: u32,
    total: u16,
    width: u16,
    height: u16,
    chunks: Vec<Option<Vec<u8>>>,
    received: usize,
    bytes: usize,
    expires_at: Instant,
}

#[derive(Default)]
pub struct Reassembler {
    last_completed: Option<u32>,
    current: Option<PartialFrame>,
}

fn is_newer(candidate: u32, reference: u32) -> bool {
    candidate != reference && candidate.wrapping_sub(reference) < (1u32 << 31)
}

impl Reassembler {
    pub fn reset(&mut self) {
        self.last_completed = None;
        self.current = None;
    }

    pub fn push(&mut self, incoming: IncomingChunk<'_>, now: Instant) -> Option<ScreenFrame> {
        let IncomingChunk {
            frame_id,
            chunk,
            total,
            width,
            height,
            data,
        } = incoming;
        if let Some(partial) = &self.current
            && now >= partial.expires_at
        {
            self.current = None;
        }
        if !(1..=MAX_SCREEN_CHUNKS).contains(&total)
            || chunk >= total
            || !(2..=MAX_SCREEN_DIMENSION).contains(&width)
            || !(2..=MAX_SCREEN_DIMENSION).contains(&height)
        {
            return None;
        }
        if let Some(last) = self.last_completed
            && !is_newer(frame_id, last)
        {
            return None;
        }
        if let Some(partial) = &self.current
            && is_newer(partial.frame_id, frame_id)
        {
            return None;
        }
        let decoded = Message::screen_chunk_bytes(data, chunk)?;
        if self
            .current
            .as_ref()
            .is_none_or(|partial| is_newer(frame_id, partial.frame_id))
        {
            self.current = Some(PartialFrame {
                frame_id,
                total,
                width,
                height,
                chunks: vec![None; total as usize],
                received: 0,
                bytes: 0,
                expires_at: now + FRAME_EXPIRY,
            });
        }
        let partial = self.current.as_mut()?;
        if partial.total != total || partial.width != width || partial.height != height {
            self.current = None;
            return None;
        }
        let index = chunk as usize;
        if partial.chunks[index].is_some() {
            self.current = None;
            return None;
        }
        let next_bytes = partial.bytes.checked_add(decoded.len())?;
        if next_bytes > MAX_SCREEN_FRAME_BYTES {
            self.current = None;
            return None;
        }
        partial.bytes = next_bytes;
        partial.chunks[index] = Some(decoded);
        partial.received += 1;
        if partial.received < partial.total as usize {
            return None;
        }
        let partial = self.current.take()?;
        let mut jpeg = Vec::with_capacity(partial.bytes);
        for slot in partial.chunks {
            jpeg.extend_from_slice(&slot?);
        }
        if !jpeg.starts_with(JPEG_SOI) {
            return None;
        }
        self.last_completed = Some(partial.frame_id);
        Some(ScreenFrame {
            frame_id: partial.frame_id,
            width: partial.width,
            height: partial.height,
            jpeg,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tether_core::{MAX_SCREEN_CHUNK, ScreenFrameChunk};

    fn sample_jpeg(size: usize) -> Vec<u8> {
        let mut data = vec![0x42u8; size];
        data[0] = 0xff;
        data[1] = 0xd8;
        data
    }

    fn encoded_chunk(frame_id: u32, chunk: u16, total: u16, width: u16, data: &[u8]) -> String {
        let message = Message::screen_frame(ScreenFrameChunk {
            frame_id,
            chunk,
            total,
            width,
            height: 640,
            data: data.to_vec(),
        })
        .unwrap();
        let Message::ScreenFrame { data, .. } = message else {
            unreachable!();
        };
        data
    }

    fn chunk<'a>(
        frame_id: u32,
        chunk: u16,
        total: u16,
        width: u16,
        data: &'a str,
    ) -> IncomingChunk<'a> {
        IncomingChunk {
            frame_id,
            chunk,
            total,
            width,
            height: 640,
            data,
        }
    }

    #[test]
    fn reassembles_out_of_order_chunks_and_drops_stale_frames() {
        let mut reassembler = Reassembler::default();
        let now = Instant::now();
        let jpeg = sample_jpeg(MAX_SCREEN_CHUNK + 25);
        let c0 = encoded_chunk(10, 0, 2, 486, &jpeg[..MAX_SCREEN_CHUNK]);
        let c1 = encoded_chunk(10, 1, 2, 486, &jpeg[MAX_SCREEN_CHUNK..]);

        assert!(reassembler.push(chunk(10, 1, 2, 486, &c1), now).is_none());
        let frame = reassembler
            .push(chunk(10, 0, 2, 486, &c0), now)
            .expect("completed frame");
        assert_eq!(frame.frame_id, 10);
        assert_eq!((frame.width, frame.height), (486, 640));
        assert_eq!(frame.jpeg, jpeg);

        let small = encoded_chunk(10, 0, 1, 486, b"\xff\xd8\xff\xe0");
        assert!(
            reassembler
                .push(chunk(10, 0, 1, 486, &small), now)
                .is_none()
        );
        assert!(reassembler.push(chunk(9, 0, 1, 486, &small), now).is_none());
    }

    #[test]
    fn handles_wraparound_newer_replacement_and_expiry() {
        let mut reassembler = Reassembler::default();
        let now = Instant::now();
        let head = encoded_chunk(1, 0, 1, 320, b"\xff\xd8aa");
        let tail = encoded_chunk(1, 1, 2, 320, b"bb");

        assert!(
            reassembler
                .push(chunk(u32::MAX, 0, 1, 320, &head), now)
                .is_some()
        );
        assert!(
            reassembler
                .push(chunk(u32::MAX - 1, 0, 1, 320, &head), now)
                .is_none()
        );
        assert!(reassembler.push(chunk(0, 0, 2, 320, &head), now).is_none());
        assert!(reassembler.push(chunk(1, 0, 2, 320, &head), now).is_none());
        assert!(reassembler.push(chunk(0, 1, 2, 320, &tail), now).is_none());
        assert!(
            reassembler
                .push(chunk(1, 1, 2, 320, &tail), now + FRAME_EXPIRY)
                .is_none()
        );
        assert!(
            reassembler
                .push(chunk(2, 0, 1, 320, &head), now + FRAME_EXPIRY)
                .is_some()
        );
    }

    #[test]
    fn discards_duplicate_mismatched_and_invalid_chunks() {
        let mut reassembler = Reassembler::default();
        let now = Instant::now();
        let head = encoded_chunk(1, 0, 2, 320, b"\xff\xd8aa");
        let tail = encoded_chunk(1, 1, 2, 320, b"bb");

        assert!(reassembler.push(chunk(1, 0, 2, 320, &head), now).is_none());
        assert!(reassembler.push(chunk(1, 0, 2, 320, &head), now).is_none());
        assert!(reassembler.push(chunk(1, 1, 2, 320, &tail), now).is_none());

        assert!(reassembler.push(chunk(2, 0, 2, 320, &head), now).is_none());
        assert!(reassembler.push(chunk(2, 1, 2, 322, &tail), now).is_none());
        assert!(reassembler.push(chunk(2, 1, 2, 320, &tail), now).is_none());

        assert!(reassembler.push(chunk(3, 0, 2, 320, &head), now).is_none());
        assert!(reassembler.push(chunk(3, 1, 3, 320, &tail), now).is_none());

        assert!(
            reassembler
                .push(chunk(4, 0, 1, 320, "bm90anBlZw=="), now)
                .is_none()
        );
        assert!(reassembler.push(chunk(5, 1, 2, 320, &tail), now).is_none());
        assert!(reassembler.push(chunk(5, 0, 2, 320, &head), now).is_some());
    }
}
