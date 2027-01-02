use std::{
    collections::HashMap,
    net::{IpAddr, SocketAddr},
    sync::{Arc, Mutex},
    time::Duration,
};

use serde::{Deserialize, Serialize};
use tether_core::{ChannelId, DirectCode, KeyPair, Message, PublicKey, Responder, Secret, Session};
use tokio::{
    net::{TcpListener, TcpStream},
    sync::mpsc,
    task::{JoinHandle, JoinSet},
    time::{sleep, timeout},
};

use crate::{LinkError, socket::Socket};

const PROVE: Duration = Duration::from_secs(10);
const PAUSE: Duration = Duration::from_millis(200);
const MOST_UNPROVEN: usize = 16;
const MOST_FROM_ONE_ADDRESS: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirectPairing {
    pub port: u16,
    pub channel: ChannelId,
    pub private_key: Secret,
    pub public_key: PublicKey,
    pub psk: Secret,
    pub addresses: Vec<SocketAddr>,
    pub phone: Option<PublicKey>,
}

impl DirectPairing {
    pub fn create(port: u16) -> Result<Self, LinkError> {
        let keys = KeyPair::generate()?;
        Ok(Self {
            port,
            channel: ChannelId::generate()?,
            private_key: keys.private().clone(),
            public_key: *keys.public(),
            psk: Secret::generate()?,
            addresses: Vec::new(),
            phone: None,
        })
    }

    pub fn code(&self) -> DirectCode {
        DirectCode {
            addresses: self.addresses.clone(),
            channel: self.channel,
            desktop_key: self.public_key,
            psk: self.psk.clone(),
        }
    }
}

pub(crate) struct Visitor {
    pub socket: Socket,
    pub session: Session,
    pub key: PublicKey,
    pub hello: Message,
}

struct Gate {
    keys: KeyPair,
    channel: ChannelId,
    psk: Secret,
    phone: Mutex<Option<PublicKey>>,
    unproven: Mutex<HashMap<IpAddr, usize>>,
}

struct Slot {
    gate: Arc<Gate>,
    address: IpAddr,
}

impl Drop for Slot {
    fn drop(&mut self) {
        let mut unproven = self.gate.unproven.lock().expect("unproven lock");
        if let Some(count) = unproven.get_mut(&self.address) {
            *count -= 1;
            if *count == 0 {
                unproven.remove(&self.address);
            }
        }
    }
}

impl Gate {
    fn slot(self: &Arc<Self>, address: IpAddr) -> Option<Slot> {
        let mut unproven = self.unproven.lock().expect("unproven lock");
        if unproven.values().sum::<usize>() >= MOST_UNPROVEN
            || unproven
                .get(&address)
                .is_some_and(|count| *count >= MOST_FROM_ONE_ADDRESS)
        {
            return None;
        }
        *unproven.entry(address).or_default() += 1;
        drop(unproven);
        Some(Slot {
            gate: self.clone(),
            address,
        })
    }

    fn known(&self) -> Option<PublicKey> {
        *self.phone.lock().expect("phone lock")
    }

    fn admit(&self, key: PublicKey) -> bool {
        *self.phone.lock().expect("phone lock").get_or_insert(key) == key
    }

    async fn prove(&self, stream: TcpStream) -> Result<Visitor, LinkError> {
        let mut socket = Socket::accept(stream).await?;
        let first = socket.frame().await?;
        let (pending, reply) = Responder::accept(
            &self.keys,
            &self.psk,
            &self.channel,
            self.known().as_ref(),
            &first,
        )?;
        socket.send(reply).await?;
        let (session, key, hello) = pending.confirm(&socket.frame().await?)?;
        if !self.admit(key) {
            return Err(LinkError::Core(tether_core::Error::UnknownPeer));
        }
        Ok(Visitor {
            socket,
            session,
            key,
            hello,
        })
    }
}

pub(crate) struct Door {
    visitors: mpsc::Receiver<Visitor>,
    listening: JoinHandle<()>,
}

impl Drop for Door {
    fn drop(&mut self) {
        self.listening.abort();
    }
}

impl Door {
    pub fn open(pairing: DirectPairing, listener: Arc<TcpListener>) -> Self {
        let gate = Arc::new(Gate {
            keys: KeyPair::from_parts(pairing.private_key, pairing.public_key),
            channel: pairing.channel,
            psk: pairing.psk,
            phone: Mutex::new(pairing.phone),
            unproven: Mutex::default(),
        });
        let (proven, visitors) = mpsc::channel(1);
        Self {
            visitors,
            listening: tokio::spawn(listen(gate, listener, proven)),
        }
    }

    pub async fn visitor(&mut self) -> Visitor {
        match self.visitors.recv().await {
            Some(visitor) => visitor,
            None => std::future::pending().await,
        }
    }
}

async fn listen(gate: Arc<Gate>, listener: Arc<TcpListener>, proven: mpsc::Sender<Visitor>) {
    let mut attempts = JoinSet::new();
    loop {
        while attempts.try_join_next().is_some() {}
        let (stream, from) = match listener.accept().await {
            Ok(accepted) => accepted,
            Err(_) => {
                sleep(PAUSE).await;
                continue;
            }
        };
        let Some(slot) = gate.slot(from.ip().to_canonical()) else {
            continue;
        };
        let (gate, proven) = (gate.clone(), proven.clone());
        attempts.spawn(async move {
            let visitor = timeout(PROVE, gate.prove(stream)).await;
            drop(slot);
            if let Ok(Ok(visitor)) = visitor {
                let _ = proven.send(visitor).await;
            }
        });
    }
}
