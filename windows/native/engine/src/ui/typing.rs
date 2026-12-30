use std::collections::VecDeque;

use tether_core::{MAX_KEY_PRESSES, MAX_TYPED_TEXT, ScreenControl, ScreenKey, typeable};

const WAITING: usize = 64;

#[derive(Default)]
pub struct Typing {
    waiting: VecDeque<ScreenControl>,
    first_half: Option<u16>,
}

impl Typing {
    pub fn unit(&mut self, unit: u16) {
        let first_half = self.first_half.take();
        if (0xd800..0xdc00).contains(&unit) {
            self.first_half = Some(unit);
            return;
        }
        for c in char::decode_utf16(first_half.into_iter().chain([unit])).flatten() {
            if !c.is_control() {
                self.append(c);
            }
        }
    }

    pub fn paste(&mut self, text: &str) {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        for c in text.chars().filter(|c| typeable(*c)) {
            self.append(c);
        }
    }

    pub fn press(&mut self, pressed: ScreenKey) {
        self.first_half = None;
        if let Some(ScreenControl::Key { key, count }) = self.waiting.back_mut()
            && *key == pressed
            && *count < MAX_KEY_PRESSES
        {
            *count += 1;
            return;
        }
        self.push(ScreenControl::Key {
            key: pressed,
            count: 1,
        });
    }

    pub fn take(&mut self) -> Option<ScreenControl> {
        self.waiting.pop_front()
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    fn append(&mut self, c: char) {
        if let Some(ScreenControl::Text { text }) = self.waiting.back_mut()
            && text.len() + c.len_utf8() <= MAX_TYPED_TEXT
        {
            text.push(c);
            return;
        }
        self.push(ScreenControl::Text { text: c.into() });
    }

    fn push(&mut self, control: ScreenControl) {
        if self.waiting.len() < WAITING {
            self.waiting.push_back(control);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(text: &str) -> ScreenControl {
        ScreenControl::Text { text: text.into() }
    }

    fn key(key: ScreenKey, count: u8) -> ScreenControl {
        ScreenControl::Key { key, count }
    }

    fn all(typing: &mut Typing) -> Vec<ScreenControl> {
        std::iter::from_fn(|| typing.take()).collect()
    }

    fn write(typing: &mut Typing, text: &str) {
        for unit in text.encode_utf16() {
            typing.unit(unit);
        }
    }

    #[test]
    fn quick_typing_is_joined_and_keeps_its_order() {
        let mut typing = Typing::default();
        write(&mut typing, "helo");
        typing.press(ScreenKey::Backspace);
        typing.press(ScreenKey::Backspace);
        write(&mut typing, "lo 👋é");
        typing.press(ScreenKey::Enter);
        assert_eq!(
            all(&mut typing),
            [
                text("helo"),
                key(ScreenKey::Backspace, 2),
                text("lo 👋é"),
                key(ScreenKey::Enter, 1)
            ]
        );
        assert_eq!(typing.take(), None);
    }

    #[test]
    fn control_characters_and_halves_of_characters_are_left_out() {
        let mut typing = Typing::default();
        for unit in [0x08, 0x0d, 0x1b, 0x7f, 0xd83d, 0x61, 0xdc4b, 0x62] {
            typing.unit(unit);
        }
        assert_eq!(all(&mut typing), [text("ab")]);
        typing.unit(0xd83d);
        typing.press(ScreenKey::Left);
        typing.unit(0xdc4b);
        assert_eq!(all(&mut typing), [key(ScreenKey::Left, 1)]);
    }

    #[test]
    fn a_long_paste_is_split_into_valid_parts() {
        let mut typing = Typing::default();
        typing.paste("one\r\ntwo\rthree\u{7}\tend");
        assert_eq!(all(&mut typing), [text("one\ntwo\nthree\tend")]);

        let long = "é".repeat(MAX_TYPED_TEXT);
        typing.paste(&long);
        let parts = all(&mut typing);
        assert!(parts.len() > 1 && parts.iter().all(ScreenControl::is_valid));
        let joined: String = parts
            .into_iter()
            .map(|part| match part {
                ScreenControl::Text { text } => text,
                other => panic!("not text: {other:?}"),
            })
            .collect();
        assert_eq!(joined, long);
    }

    #[test]
    fn what_waits_is_bounded_and_always_valid() {
        let mut typing = Typing::default();
        for _ in 0..WAITING {
            for _ in 0..=MAX_KEY_PRESSES {
                typing.press(ScreenKey::Backspace);
            }
            typing.press(ScreenKey::Left);
        }
        let waiting = all(&mut typing);
        assert_eq!(waiting.len(), WAITING);
        assert!(waiting.iter().all(ScreenControl::is_valid));
    }
}
