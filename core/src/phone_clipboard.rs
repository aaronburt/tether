use crate::{ClipboardState, Error, Message, Session, Step};

#[derive(Default)]
pub struct PhoneClipboard {
    agreed: bool,
    phone: ClipboardState,
    desktop: ClipboardState,
}

fn seal(session: &mut Session, message: Result<Message, Error>) -> Step {
    message
        .and_then(|message| session.send(&message))
        .map_or(Step::Reconnect, |frame| Step::Send { frame })
}

impl PhoneClipboard {
    pub fn disconnected(&mut self) {
        self.agreed = false;
        self.desktop = ClipboardState::default();
    }

    pub fn is_agreed(&self) -> bool {
        self.agreed
    }

    pub fn agree(&mut self, session: &mut Session) -> Step {
        self.agreed = true;
        seal(session, Message::clipboard_state(self.phone))
    }

    pub fn set(&mut self, session: Option<&mut Session>, phone: ClipboardState) -> Option<Step> {
        if self.phone == phone {
            return None;
        }
        self.phone = phone;
        session.map(|session| seal(session, Message::clipboard_state(phone)))
    }

    pub fn share(&self, session: Option<&mut Session>, text: &str) -> Option<Step> {
        if !self.phone.send || !self.desktop.receive {
            return None;
        }
        let message = Message::clipboard_text(text).ok()?;
        session.map(|session| seal(session, Ok(message)))
    }

    pub fn receive(&mut self, message: Message) -> Option<Step> {
        match message {
            Message::ClipboardState { send, receive, .. } => {
                self.desktop = ClipboardState { send, receive };
                None
            }
            Message::ClipboardText { data, .. } if self.phone.receive => {
                Message::clipboard_text_of(&data).map(|text| Step::SetClipboard { text })
            }
            _ => None,
        }
    }
}
