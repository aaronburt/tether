use tether_core::{ClipboardState, Message};

use crate::LinkError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipboardCommand {
    Allow(ClipboardState),
    Copied(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipboardUpdate {
    Phone(ClipboardState),
    Copied(String),
}

#[derive(Default)]
pub struct Clipboard {
    pc: ClipboardState,
    phone: ClipboardState,
}

impl Clipboard {
    pub fn command(&mut self, command: ClipboardCommand) -> Result<Option<Message>, LinkError> {
        match command {
            ClipboardCommand::Allow(pc) if pc != self.pc => {
                self.pc = pc;
                Ok(Some(Message::clipboard_state(pc)?))
            }
            ClipboardCommand::Copied(text) if self.pc.send && self.phone.receive => {
                Ok(Message::clipboard_text(&text).ok())
            }
            _ => Ok(None),
        }
    }

    pub fn receive(&mut self, message: Message) -> Option<ClipboardUpdate> {
        match message {
            Message::ClipboardState { send, receive, .. } => {
                self.phone = ClipboardState { send, receive };
                Some(ClipboardUpdate::Phone(self.phone))
            }
            Message::ClipboardText { data, .. } if self.pc.receive => {
                Message::clipboard_text_of(&data).map(ClipboardUpdate::Copied)
            }
            _ => None,
        }
    }
}
