use std::{
    collections::{HashSet, VecDeque},
    convert::Infallible,
    time::Duration,
};

use tether_core::{
    CALLS, COLORS, CallEntry, ClientRequest, DISMISS, ICONS, MAX_DISMISS, Message, MessageId,
    Notification, NotificationRef, PROTOCOL_VERSION, PendingPeer, Refusal, RelayEvent, Responder,
    Role, Session,
};
use tokio::sync::mpsc;

use crate::{
    LinkError, Pairing,
    socket::{Incoming, Socket},
};

const REMEMBERED: usize = 1000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    Connecting,
    WaitingForPhone,
    Secured,
    Offline { why: String },
    Refused(Refusal),
}

#[derive(Debug)]
pub enum Update {
    Status(Status),
    Paired(Box<Pairing>),
    Dismissals(mpsc::Sender<Vec<NotificationRef>>),
    Cleared(Vec<NotificationRef>),
    Posted(Notification),
    Removed { key: String },
    Icon { app: String, png: Vec<u8> },
    Call(CallEntry),
    Colors(Vec<u32>),
}

#[derive(Debug, Clone)]
pub struct Timing {
    pub first_retry: Duration,
    pub longest_retry: Duration,
    pub silence: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            first_retry: Duration::from_secs(1),
            longest_retry: Duration::from_secs(60),
            silence: Duration::from_secs(60),
        }
    }
}

#[derive(Default)]
struct Seen {
    set: HashSet<MessageId>,
    order: VecDeque<MessageId>,
}

impl Seen {
    fn insert(&mut self, id: &MessageId) -> bool {
        if !self.set.insert(id.clone()) {
            return false;
        }
        self.order.push_back(id.clone());
        if self.order.len() > REMEMBERED
            && let Some(oldest) = self.order.pop_front()
        {
            self.set.remove(&oldest);
        }
        true
    }
}

enum Phone {
    Absent,
    Pending(Box<PendingPeer>),
    Secured {
        session: Box<Session>,
        dismissals: mpsc::Receiver<Vec<NotificationRef>>,
    },
}

struct Desktop {
    pairing: Pairing,
    updates: mpsc::Sender<Update>,
    timing: Timing,
    seen: Seen,
}

pub async fn run(pairing: Pairing, updates: mpsc::Sender<Update>, timing: Timing) -> Infallible {
    let mut desktop = Desktop {
        pairing,
        updates,
        timing,
        seen: Seen::default(),
    };
    let mut wait = desktop.timing.first_retry;
    loop {
        desktop.tell(Update::Status(Status::Connecting)).await;
        let mut joined = false;
        let Err(error) = desktop.connection(&mut joined).await;
        if joined {
            wait = desktop.timing.first_retry;
        }
        let status = match error {
            LinkError::Refused(
                reason @ (Refusal::Refused | Refusal::Version | Refusal::Replaced),
            ) => {
                wait = desktop.timing.longest_retry;
                Status::Refused(reason)
            }
            other => Status::Offline {
                why: other.to_string(),
            },
        };
        desktop.tell(Update::Status(status)).await;
        tokio::time::sleep(wait).await;
        wait = (wait * 2).min(desktop.timing.longest_retry);
    }
}

impl Desktop {
    async fn tell(&self, update: Update) {
        let _ = self.updates.send(update).await;
    }

    async fn connection(&mut self, joined: &mut bool) -> Result<Infallible, LinkError> {
        let request = ClientRequest::Join {
            version: PROTOCOL_VERSION,
            role: Role::Desktop,
            channel: self.pairing.channel,
            token: self.pairing.token.clone(),
        };
        let mut socket = Socket::open(&self.pairing.relay, &request).await?;
        if !matches!(socket.event().await?, RelayEvent::Joined { .. }) {
            return Err(LinkError::Protocol);
        }
        *joined = true;
        self.tell(Update::Status(Status::WaitingForPhone)).await;

        let mut phone = Phone::Absent;
        loop {
            let incoming = match &mut phone {
                Phone::Secured {
                    session,
                    dismissals,
                } => tokio::select! {
                    incoming = socket.next(self.timing.silence) => incoming?,
                    Some(items) = dismissals.recv() => {
                        for batch in items.chunks(MAX_DISMISS) {
                            let message = Message::dismiss(batch.to_vec())?;
                            socket.send(session.send(&message)?).await?;
                        }
                        self.tell(Update::Cleared(items)).await;
                        continue;
                    }
                },
                _ => socket.next(self.timing.silence).await?,
            };
            match incoming {
                Incoming::Event(RelayEvent::Peer { .. }) => {
                    phone = Phone::Absent;
                    self.tell(Update::Status(Status::WaitingForPhone)).await;
                }
                Incoming::Event(_) => return Err(LinkError::Protocol),
                Incoming::Alive => {}
                Incoming::Frame(frame) => {
                    phone = self.frame(&mut socket, phone, &frame).await?;
                }
            }
        }
    }

    async fn frame(
        &mut self,
        socket: &mut Socket,
        phone: Phone,
        frame: &[u8],
    ) -> Result<Phone, LinkError> {
        match phone {
            Phone::Absent => {
                let accepted = Responder::accept(
                    &self.pairing.keys(),
                    &self.pairing.psk,
                    &self.pairing.channel,
                    self.pairing.phone.as_ref(),
                    frame,
                );
                let Ok((pending, reply)) = accepted else {
                    return Ok(Phone::Absent);
                };
                socket.send(reply).await?;
                Ok(Phone::Pending(Box::new(pending)))
            }
            Phone::Pending(pending) => {
                let (mut session, key, hello) = pending.confirm(frame)?;
                let (sender, dismissals) = mpsc::channel(1);
                if let Message::Hello { features, .. } = hello {
                    let supported: Vec<String> = [ICONS, CALLS, COLORS, DISMISS]
                        .into_iter()
                        .filter(|feature| features.iter().any(|offered| offered == feature))
                        .map(String::from)
                        .collect();
                    if !supported.is_empty() {
                        let can_dismiss = supported.iter().any(|feature| feature == DISMISS);
                        let welcome = Message::welcome(supported)?;
                        socket.send(session.send(&welcome)?).await?;
                        if can_dismiss {
                            self.tell(Update::Dismissals(sender)).await;
                        }
                    }
                }
                if self.pairing.phone.is_none() {
                    self.pairing.phone = Some(key);
                    self.tell(Update::Paired(Box::new(self.pairing.clone())))
                        .await;
                }
                self.tell(Update::Status(Status::Secured)).await;
                Ok(Phone::Secured {
                    session: Box::new(session),
                    dismissals,
                })
            }
            Phone::Secured {
                mut session,
                dismissals,
            } => {
                let message = session.receive(frame)?;
                let id = message.id().clone();
                let fresh = self.seen.insert(&id);
                match message {
                    Message::NotificationPosted {
                        key,
                        app,
                        title,
                        text,
                        time,
                        ..
                    } if fresh => {
                        let notification = Notification {
                            key,
                            app,
                            title,
                            text,
                            time,
                        };
                        self.tell(Update::Posted(notification)).await;
                    }
                    Message::NotificationRemoved { key, .. } if fresh => {
                        self.tell(Update::Removed { key }).await;
                    }
                    Message::AppIcon { app, png, .. } if fresh => {
                        if let Some(png) = Message::icon_bytes(&png) {
                            self.tell(Update::Icon { app, png }).await;
                        }
                    }
                    Message::CallLogged {
                        key,
                        number,
                        name,
                        kind,
                        time,
                        duration,
                        ..
                    } if fresh => {
                        self.tell(Update::Call(CallEntry {
                            key,
                            number,
                            name,
                            kind,
                            time,
                            duration,
                        }))
                        .await;
                    }
                    Message::PhoneColors { colors, .. } if fresh => {
                        self.tell(Update::Colors(colors)).await;
                    }
                    _ => {}
                }
                socket.send(session.send(&Message::ack(id)?)?).await?;
                Ok(Phone::Secured {
                    session,
                    dismissals,
                })
            }
        }
    }
}
