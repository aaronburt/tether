use std::sync::OnceLock;

pub const LENGTH: u32 = 30;
const RECORDING: &[u8] = include_bytes!("screen.h264");
const PICTURE_START: &[u8] = b"\0\0\0\x01\x09";

fn pictures() -> &'static [&'static [u8]] {
    static PICTURES: OnceLock<Vec<&[u8]>> = OnceLock::new();
    PICTURES.get_or_init(|| {
        let mut starts: Vec<usize> = RECORDING
            .windows(PICTURE_START.len())
            .enumerate()
            .filter(|(_, bytes)| *bytes == PICTURE_START)
            .map(|(at, _)| at)
            .collect();
        starts.push(RECORDING.len());
        starts
            .windows(2)
            .map(|ends| &RECORDING[ends[0]..ends[1]])
            .collect()
    })
}

pub fn picture(id: u32) -> (bool, &'static [u8]) {
    let at = id % LENGTH;
    (at == 0, pictures()[at as usize])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_recording_repeats_and_begins_with_a_key_picture() {
        assert_eq!(pictures().len(), LENGTH as usize);
        assert_eq!(pictures().concat(), RECORDING);
        let keys: Vec<u32> = (0..2 * LENGTH).filter(|id| picture(*id).0).collect();
        assert_eq!(keys, [0, LENGTH]);
        assert_eq!(picture(3), picture(3 + LENGTH));
    }
}
