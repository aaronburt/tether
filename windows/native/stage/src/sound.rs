use std::{sync::OnceLock, time::Duration};

const RECORDING: &[u8] = include_bytes!("sound.aac");
const HEADER: usize = 7;
const PACKETS_PER_MESSAGE: usize = 2;
pub const MESSAGE_EVERY: Duration = Duration::from_micros(42_667);

fn messages() -> &'static [Vec<Vec<u8>>] {
    static MESSAGES: OnceLock<Vec<Vec<Vec<u8>>>> = OnceLock::new();
    MESSAGES.get_or_init(|| {
        let mut left = RECORDING;
        let mut packets = Vec::new();
        while let Some(header) = left.first_chunk::<HEADER>() {
            let [_, _, _, high, middle, low, _] = header.map(usize::from);
            let (packet, rest) = left.split_at((high & 3) << 11 | middle << 3 | low >> 5);
            packets.push(packet[HEADER..].to_vec());
            left = rest;
        }
        packets
            .chunks(PACKETS_PER_MESSAGE)
            .map(<[Vec<u8>]>::to_vec)
            .collect()
    })
}

pub fn message(at: usize) -> Vec<Vec<u8>> {
    messages()[at % messages().len()].clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_recording_repeats_in_whole_messages() {
        assert_eq!(messages().len(), 12);
        assert!(messages().iter().all(|message| message.len() == 2));
        let sound: usize = messages().iter().flatten().map(Vec::len).sum();
        assert_eq!(sound + 24 * HEADER, RECORDING.len());
        assert_eq!(message(3), message(15));
    }
}
