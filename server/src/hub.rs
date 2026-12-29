use std::collections::HashMap;

use tether_core::{ChannelId, Refusal, RelayEvent, Role};
use tokio::sync::{mpsc, oneshot};

pub const QUEUE: usize = 512;

pub enum Outbound {
    Event(RelayEvent),
    Frame(Vec<u8>),
}

pub struct Member {
    pub id: u64,
    pub queue: mpsc::Sender<Outbound>,
    pub close: oneshot::Sender<Refusal>,
}

#[derive(Default)]
struct Channel {
    phone: Option<Member>,
    desktop: Option<Member>,
}

impl Channel {
    fn slots(&mut self, role: Role) -> (&mut Option<Member>, &mut Option<Member>) {
        match role {
            Role::Phone => (&mut self.phone, &mut self.desktop),
            Role::Desktop => (&mut self.desktop, &mut self.phone),
        }
    }
}

#[derive(Default)]
pub struct Hub {
    channels: HashMap<ChannelId, Channel>,
}

fn tell(member: &Member, event: RelayEvent) {
    let _ = member.queue.try_send(Outbound::Event(event));
}

impl Hub {
    pub fn join(&mut self, channel: ChannelId, role: Role, member: Member) {
        let (own, peer) = self.channels.entry(channel).or_default().slots(role);
        if let Some(old) = own.take() {
            let _ = old.close.send(Refusal::Replaced);
            if let Some(peer) = peer {
                tell(peer, RelayEvent::Peer { present: false });
            }
        }
        tell(
            &member,
            RelayEvent::Joined {
                peer_present: peer.is_some(),
            },
        );
        if let Some(peer) = peer {
            tell(peer, RelayEvent::Peer { present: true });
        }
        *own = Some(member);
    }

    pub fn forward(&mut self, channel: ChannelId, role: Role, id: u64, frame: Vec<u8>) {
        let Some(state) = self.channels.get_mut(&channel) else {
            return;
        };
        let (own, peer) = state.slots(role);
        if own.as_ref().is_none_or(|member| member.id != id) {
            return;
        }
        let Some(member) = peer else {
            return;
        };
        if member.queue.try_send(Outbound::Frame(frame)).is_err() {
            if let Some(slow) = peer.take() {
                let _ = slow.close.send(Refusal::TooSlow);
            }
            if let Some(own) = own {
                tell(own, RelayEvent::Peer { present: false });
            }
        }
    }

    pub fn leave(&mut self, channel: ChannelId, role: Role, id: u64) {
        let Some(state) = self.channels.get_mut(&channel) else {
            return;
        };
        let (own, peer) = state.slots(role);
        if own.as_ref().is_none_or(|member| member.id != id) {
            return;
        }
        *own = None;
        match peer {
            Some(peer) => tell(peer, RelayEvent::Peer { present: false }),
            None => {
                self.channels.remove(&channel);
            }
        }
    }

    pub fn presence(&self, channel: ChannelId) -> (bool, bool) {
        self.channels.get(&channel).map_or((false, false), |state| {
            (state.phone.is_some(), state.desktop.is_some())
        })
    }

    pub fn evict(&mut self, channel: ChannelId) {
        if let Some(state) = self.channels.remove(&channel) {
            for member in [state.phone, state.desktop].into_iter().flatten() {
                let _ = member.close.send(Refusal::Refused);
            }
        }
    }
}
