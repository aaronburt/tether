use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, MutexGuard},
};

use crate::{
    ClientRequest, Error, Initiator, KeyPair, Message, Notification, PROTOCOL_VERSION, PairingCode,
    PublicKey, Refusal, RelayEvent, Role, Secret, Session,
};

const UNACKNOWLEDGED: usize = 100;

#[derive(Debug, uniffi::Record)]
pub struct PhoneKeys {
    pub private_key: Vec<u8>,
    pub public_key: Vec<u8>,
}

#[derive(Debug, uniffi::Record)]
pub struct DesktopSummary {
    pub relay: String,
    pub fingerprint: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum LinkState {
    WaitingForDesktop,
    Secured,
    Refused,
}

#[derive(Debug, PartialEq, Eq, uniffi::Enum)]
pub enum Step {
    Send { frame: Vec<u8> },
    Changed { state: LinkState },
    Reconnect,
}

#[uniffi::export]
pub fn generate_phone_keys() -> Result<PhoneKeys, Error> {
    let keys = KeyPair::generate()?;
    Ok(PhoneKeys {
        private_key: keys.private().as_bytes().to_vec(),
        public_key: keys.public().as_bytes().to_vec(),
    })
}

#[uniffi::export]
pub fn read_pairing_code(code: String) -> Result<DesktopSummary, Error> {
    let code = PairingCode::parse(&code)?;
    Ok(DesktopSummary {
        relay: code.relay,
        fingerprint: code.desktop_key.as_bytes()[..4]
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect(),
    })
}

enum Link {
    Idle,
    Greeting(Box<Initiator>),
    Secured(Box<Session>),
}

struct State {
    link: Link,
    unacknowledged: VecDeque<Message>,
}

fn secure(
    initiator: Initiator,
    reply: &[u8],
    unacknowledged: &VecDeque<Message>,
) -> Result<(Session, Vec<Step>), Error> {
    let mut session = initiator.finish(reply)?;
    let hello = Message::hello(vec!["notifications".into()])?;
    let mut steps = vec![Step::Send {
        frame: session.send(&hello)?,
    }];
    for message in unacknowledged {
        steps.push(Step::Send {
            frame: session.send(message)?,
        });
    }
    steps.push(Step::Changed {
        state: LinkState::Secured,
    });
    Ok((session, steps))
}

#[derive(uniffi::Object)]
pub struct PhoneChannel {
    code: PairingCode,
    keys: KeyPair,
    state: Mutex<State>,
}

fn bytes(value: Vec<u8>) -> Result<[u8; 32], Error> {
    value.try_into().map_err(|_| Error::InvalidCode)
}

fn waiting() -> Vec<Step> {
    vec![Step::Changed {
        state: LinkState::WaitingForDesktop,
    }]
}

#[uniffi::export]
impl PhoneChannel {
    #[uniffi::constructor]
    pub fn new(
        code: String,
        private_key: Vec<u8>,
        public_key: Vec<u8>,
    ) -> Result<Arc<Self>, Error> {
        Ok(Arc::new(Self {
            code: PairingCode::parse(&code)?,
            keys: KeyPair::from_parts(
                Secret::from_bytes(bytes(private_key)?),
                PublicKey::from_bytes(bytes(public_key)?),
            ),
            state: Mutex::new(State {
                link: Link::Idle,
                unacknowledged: VecDeque::new(),
            }),
        }))
    }

    pub fn relay_url(&self) -> String {
        self.code.relay.clone()
    }

    pub fn join_request(&self) -> String {
        self.state().link = Link::Idle;
        serde_json::to_string(&ClientRequest::Join {
            version: PROTOCOL_VERSION,
            role: Role::Phone,
            channel: self.code.channel,
            token: self.code.token.clone(),
        })
        .expect("plain struct")
    }

    pub fn received_text(&self, text: String) -> Vec<Step> {
        match serde_json::from_str(&text) {
            Ok(RelayEvent::Joined { peer_present: true } | RelayEvent::Peer { present: true }) => {
                self.greet()
            }
            Ok(
                RelayEvent::Joined {
                    peer_present: false,
                }
                | RelayEvent::Peer { present: false },
            ) => {
                self.state().link = Link::Idle;
                waiting()
            }
            Ok(RelayEvent::Error {
                reason: Refusal::Refused | Refusal::Version | Refusal::Replaced,
            }) => vec![Step::Changed {
                state: LinkState::Refused,
            }],
            _ => vec![Step::Reconnect],
        }
    }

    pub fn received_frame(&self, frame: Vec<u8>) -> Vec<Step> {
        let mut state = self.state();
        match std::mem::replace(&mut state.link, Link::Idle) {
            Link::Idle => vec![Step::Reconnect],
            Link::Greeting(initiator) => match secure(*initiator, &frame, &state.unacknowledged) {
                Ok((session, steps)) => {
                    state.link = Link::Secured(Box::new(session));
                    steps
                }
                Err(_) => vec![Step::Reconnect],
            },
            Link::Secured(mut session) => match session.receive(&frame) {
                Ok(Message::Ack { of, .. }) => {
                    state.unacknowledged.retain(|message| *message.id() != of);
                    state.link = Link::Secured(session);
                    Vec::new()
                }
                _ => vec![Step::Reconnect],
            },
        }
    }

    pub fn notify(&self, notification: Notification) -> Vec<Step> {
        self.deliver(Message::notification_posted(notification))
    }

    pub fn remove(&self, key: String) -> Vec<Step> {
        self.deliver(Message::notification_removed(key))
    }

    pub fn unacknowledged(&self) -> u32 {
        self.state().unacknowledged.len() as u32
    }
}

impl PhoneChannel {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn greet(&self) -> Vec<Step> {
        let started = Initiator::start(
            &self.keys,
            &self.code.desktop_key,
            &self.code.psk,
            &self.code.channel,
        );
        match started {
            Ok((initiator, first)) => {
                self.state().link = Link::Greeting(Box::new(initiator));
                vec![Step::Send { frame: first }]
            }
            Err(_) => vec![Step::Reconnect],
        }
    }

    fn deliver(&self, message: Result<Message, Error>) -> Vec<Step> {
        let mut state = self.state();
        let Ok(message) = message else {
            return Vec::new();
        };
        let Link::Secured(session) = &mut state.link else {
            return Vec::new();
        };
        let Ok(frame) = session.send(&message) else {
            return Vec::new();
        };
        state.unacknowledged.push_back(message);
        if state.unacknowledged.len() > UNACKNOWLEDGED {
            state.unacknowledged.pop_front();
        }
        vec![Step::Send { frame }]
    }
}
