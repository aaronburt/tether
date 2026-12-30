use std::{
    collections::VecDeque,
    time::{SystemTime, UNIX_EPOCH},
};

use serde::Serialize;
use tether_core::{MAX_SHARED_TEXT, shareable};
use tokio::sync::mpsc;

const KEPT: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TextStatus {
    Received,
    Sending,
    Delivered,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SharedText {
    pub id: u64,
    pub text: String,
    pub time: u64,
    pub status: TextStatus,
    pub link: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct SharingView {
    available: bool,
    receive: bool,
    items: Vec<SharedText>,
}

#[derive(Default)]
pub struct Sharing {
    pub commands: Option<mpsc::Sender<(u64, String)>>,
    pub receive: bool,
    items: VecDeque<SharedText>,
    last_id: u64,
}

pub fn web_link(text: &str) -> Option<&str> {
    let text = text.trim();
    let rest = ["https://", "http://"].iter().find_map(|scheme| {
        text.get(..scheme.len())
            .filter(|start| start.eq_ignore_ascii_case(scheme))
            .map(|_| &text[scheme.len()..])
    })?;
    let plain = !rest.is_empty()
        && !rest.starts_with('/')
        && !text.chars().any(|c| c.is_whitespace() || c.is_control());
    plain.then_some(text)
}

impl Sharing {
    fn keep(&mut self, text: String, status: TextStatus) -> u64 {
        self.last_id += 1;
        self.items.push_front(SharedText {
            id: self.last_id,
            link: web_link(&text).is_some(),
            text,
            time: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_millis() as u64),
            status,
        });
        self.items.truncate(KEPT);
        self.last_id
    }

    pub fn received(&mut self, text: String) {
        self.keep(text, TextStatus::Received);
    }

    pub fn send(&mut self, text: String) -> Result<(), String> {
        let commands = self
            .commands
            .clone()
            .ok_or("Connect your phone to send to it.")?;
        if !self.receive {
            return Err("Turn on Receive links and text on your phone.".into());
        }
        if text.len() > MAX_SHARED_TEXT {
            return Err("That is too long to send. Shorten it and try again.".into());
        }
        if !shareable(&text) {
            return Err("Type or paste something to send.".into());
        }
        let id = self.keep(text.clone(), TextStatus::Sending);
        commands.try_send((id, text)).map_err(|_| {
            self.settle(id, false);
            "Could not reach your phone. Try again.".into()
        })
    }

    pub fn settle(&mut self, id: u64, delivered: bool) {
        if let Some(item) = self.items.iter_mut().find(|item| item.id == id) {
            item.status = if delivered {
                TextStatus::Delivered
            } else {
                TextStatus::Failed
            };
        }
    }

    pub fn disconnected(&mut self) {
        self.commands = None;
        self.receive = false;
        for item in &mut self.items {
            if item.status == TextStatus::Sending {
                item.status = TextStatus::Failed;
            }
        }
    }

    pub fn link(&self, id: u64) -> Option<&str> {
        self.items
            .iter()
            .find(|item| item.id == id)
            .and_then(|item| web_link(&item.text))
    }

    pub fn view(&self, privacy: bool) -> SharingView {
        let mut items: Vec<SharedText> = self.items.iter().cloned().collect();
        if privacy {
            for item in &mut items {
                item.text = "Content hidden".into();
                item.link = false;
            }
        }
        SharingView {
            available: self.commands.is_some(),
            receive: self.receive,
            items,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn connected() -> (Sharing, mpsc::Receiver<(u64, String)>) {
        let (commands, sent) = mpsc::channel(1);
        let sharing = Sharing {
            commands: Some(commands),
            receive: true,
            ..Sharing::default()
        };
        (sharing, sent)
    }

    #[test]
    fn only_a_lone_web_address_counts_as_a_link() {
        for link in ["https://example.com/a?b=1", " HTTP://example.com "] {
            assert_eq!(web_link(link), Some(link.trim()));
        }
        for other in [
            "file:///c:/windows",
            "javascript:alert(1)",
            "https://",
            "https:///path",
            "see https://example.com",
            "https://example.com and more",
            "ms-settings:network",
            "é",
        ] {
            assert_eq!(web_link(other), None, "{other}");
        }
    }

    #[test]
    fn sending_needs_a_phone_that_allows_it() {
        assert!(Sharing::default().send("hi".into()).is_err());
        let (mut sharing, _sent) = connected();
        sharing.receive = false;
        assert!(sharing.send("hi".into()).is_err());
        sharing.receive = true;
        assert!(sharing.send(" ".into()).is_err());
        assert!(sharing.send("x".repeat(MAX_SHARED_TEXT + 1)).is_err());
        assert!(sharing.view(false).items.is_empty());
    }

    #[test]
    fn a_disconnect_fails_what_was_never_confirmed() {
        let (mut sharing, mut sent) = connected();
        sharing.send("first".into()).unwrap();
        let (id, _) = sent.try_recv().unwrap();
        sharing.settle(id, true);
        sharing.send("second".into()).unwrap();
        assert!(sharing.send("third".into()).is_err());
        sharing.disconnected();
        let statuses: Vec<TextStatus> = sharing
            .view(false)
            .items
            .iter()
            .map(|item| item.status)
            .collect();
        assert_eq!(
            statuses,
            [
                TextStatus::Failed,
                TextStatus::Failed,
                TextStatus::Delivered
            ]
        );
    }

    #[test]
    fn privacy_hides_text_and_the_list_is_bounded() {
        let mut sharing = Sharing::default();
        for number in 0..KEPT + 5 {
            sharing.received(format!("https://example.com/{number}"));
        }
        let hidden = sharing.view(true);
        assert_eq!(hidden.items.len(), KEPT);
        assert!(
            hidden
                .items
                .iter()
                .all(|item| item.text == "Content hidden" && !item.link)
        );
        assert!(sharing.view(false).items[0].link);
    }
}
