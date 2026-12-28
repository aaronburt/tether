//! `Noise_IKpsk2_25519_ChaChaPoly_BLAKE2s`. The phone starts, the desktop replies.
//!
//! In IKpsk2 the desktop cannot tell that the phone holds the pre-shared secret
//! until the phone's first encrypted frame decrypts. [`PendingPeer`] enforces
//! that: the phone's key is only handed out after that frame checks out.

use snow::{Builder, HandshakeState, TransportState, params::NoiseParams};

use crate::{ChannelId, Error, KeyPair, Message, PROTOCOL_VERSION, PublicKey, Secret};

const PATTERN: &str = "Noise_IKpsk2_25519_ChaChaPoly_BLAKE2s";
const TAG: usize = 16;
/// Largest frame Noise allows.
pub const MAX_FRAME: usize = 65_535;
/// Largest message that fits in one frame.
pub const MAX_PLAINTEXT: usize = MAX_FRAME - TAG;

pub(crate) fn params_builder() -> Builder<'static> {
    let params: NoiseParams = PATTERN.parse().expect("constant Noise pattern");
    Builder::new(params)
}

fn prologue(channel: &ChannelId) -> Vec<u8> {
    let mut bytes = b"tether".to_vec();
    bytes.push(PROTOCOL_VERSION);
    bytes.extend_from_slice(channel.as_bytes());
    bytes
}

struct Inputs<'a> {
    local_private: &'a [u8; 32],
    psk: &'a [u8; 32],
    prologue: &'a [u8],
    /// Set only by the published test vector.
    fixed_ephemeral: Option<&'a [u8]>,
}

fn build(inputs: Inputs<'_>, remote: Option<&[u8; 32]>) -> Result<HandshakeState, snow::Error> {
    let mut builder = params_builder()
        .local_private_key(inputs.local_private)?
        .prologue(inputs.prologue)?
        .psk(2, inputs.psk)?;
    if let Some(ephemeral) = inputs.fixed_ephemeral {
        builder = builder.fixed_ephemeral_key_for_testing_only(ephemeral);
    }
    match remote {
        Some(remote) => builder.remote_public_key(remote)?.build_initiator(),
        None => builder.build_responder(),
    }
}

/// Reads a handshake message, which must carry no payload.
fn read_empty(state: &mut HandshakeState, message: &[u8]) -> Result<(), Error> {
    if message.len() > MAX_FRAME {
        return Err(Error::Handshake);
    }
    let mut payload = vec![0u8; MAX_FRAME];
    match state.read_message(message, &mut payload) {
        Ok(0) => Ok(()),
        _ => Err(Error::Handshake),
    }
}

fn write_empty(state: &mut HandshakeState) -> Result<Vec<u8>, Error> {
    let mut out = vec![0u8; 1024];
    let len = state
        .write_message(&[], &mut out)
        .map_err(|_| Error::Handshake)?;
    out.truncate(len);
    Ok(out)
}

/// The phone's half of a handshake that is waiting for the reply.
pub struct Initiator {
    state: HandshakeState,
}

impl Initiator {
    /// Returns the first handshake message to send to the desktop.
    pub fn start(
        phone: &KeyPair,
        desktop: &PublicKey,
        psk: &Secret,
        channel: &ChannelId,
    ) -> Result<(Self, Vec<u8>), Error> {
        let mut state = build(
            Inputs {
                local_private: phone.private().as_bytes(),
                psk: psk.as_bytes(),
                prologue: &prologue(channel),
                fixed_ephemeral: None,
            },
            Some(desktop.as_bytes()),
        )
        .map_err(|_| Error::Handshake)?;
        let first = write_empty(&mut state)?;
        Ok((Self { state }, first))
    }

    pub fn finish(mut self, reply: &[u8]) -> Result<Session, Error> {
        read_empty(&mut self.state, reply)?;
        Session::new(self.state, Role::Phone)
    }
}

/// The desktop's half of a handshake.
pub struct Responder;

impl Responder {
    /// Handles the phone's first message and returns the reply to send.
    ///
    /// `pinned` is the phone this desktop already locked to, if any.
    pub fn accept(
        desktop: &KeyPair,
        psk: &Secret,
        channel: &ChannelId,
        pinned: Option<&PublicKey>,
        first: &[u8],
    ) -> Result<(PendingPeer, Vec<u8>), Error> {
        let mut state = build(
            Inputs {
                local_private: desktop.private().as_bytes(),
                psk: psk.as_bytes(),
                prologue: &prologue(channel),
                fixed_ephemeral: None,
            },
            None,
        )
        .map_err(|_| Error::Handshake)?;
        read_empty(&mut state, first)?;

        let peer: [u8; 32] = state
            .get_remote_static()
            .and_then(|key| key.try_into().ok())
            .ok_or(Error::Handshake)?;
        let peer = PublicKey::from_bytes(peer);
        if pinned.is_some_and(|pinned| *pinned != peer) {
            return Err(Error::UnknownPeer);
        }

        let reply = write_empty(&mut state)?;
        let session = Session::new(state, Role::Desktop)?;
        Ok((PendingPeer { session, peer }, reply))
    }
}

/// A phone that has not yet proved it holds the pre-shared secret.
pub struct PendingPeer {
    session: Session,
    peer: PublicKey,
}

impl PendingPeer {
    /// Checks the phone's first frame, which must be `hello`.
    ///
    /// Only now may the caller save the returned public key.
    pub fn confirm(mut self, frame: &[u8]) -> Result<(Session, PublicKey, Message), Error> {
        let message = self.session.receive(frame)?;
        if !matches!(message, Message::Hello { .. }) {
            return Err(Error::InvalidMessage);
        }
        Ok((self.session, self.peer, message))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Phone,
    Desktop,
}

/// An established, encrypted link. Frames must arrive once and in order.
///
/// Any bad frame closes the session for good.
pub struct Session {
    transport: Option<TransportState>,
    role: Role,
}

impl Session {
    fn new(state: HandshakeState, role: Role) -> Result<Self, Error> {
        let transport = state.into_transport_mode().map_err(|_| Error::Handshake)?;
        Ok(Self {
            transport: Some(transport),
            role,
        })
    }

    pub fn role(&self) -> Role {
        self.role
    }

    pub fn is_open(&self) -> bool {
        self.transport.is_some()
    }

    /// Encrypts one message into one frame.
    pub fn send(&mut self, message: &Message) -> Result<Vec<u8>, Error> {
        if message.sender() != self.role {
            return Err(Error::InvalidMessage);
        }
        let plaintext = message.encode()?;
        let transport = self.transport.as_mut().ok_or(Error::SessionClosed)?;
        let mut frame = vec![0u8; plaintext.len() + TAG];
        let len = transport
            .write_message(&plaintext, &mut frame)
            .map_err(|_| Error::SessionClosed)?;
        frame.truncate(len);
        Ok(frame)
    }

    /// Decrypts one frame from the other side.
    pub fn receive(&mut self, frame: &[u8]) -> Result<Message, Error> {
        let result = self.open(frame);
        if result.is_err() {
            self.transport = None;
        }
        result
    }

    fn open(&mut self, frame: &[u8]) -> Result<Message, Error> {
        let transport = self.transport.as_mut().ok_or(Error::SessionClosed)?;
        if frame.len() > MAX_FRAME {
            return Err(Error::TooLarge);
        }
        let mut plaintext = vec![0u8; frame.len()];
        let len = transport
            .read_message(frame, &mut plaintext)
            .map_err(|_| Error::Decrypt)?;
        let message = Message::decode(&plaintext[..len])?;
        // A phone must never accept phone messages reflected back at it.
        if message.sender() == self.role {
            return Err(Error::InvalidMessage);
        }
        Ok(message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The `Noise_IKpsk2_25519_ChaChaPoly_BLAKE2s` vector published by the
    /// Cacophony project, run through the same builder the apps use.
    #[test]
    fn published_noise_vector_matches_byte_for_byte() {
        let vector: serde_json::Value =
            serde_json::from_str(include_str!("../tests/vectors/ikpsk2.json")).unwrap();
        assert_eq!(vector["protocol_name"], PATTERN);
        let bytes = |name: &str| hex::decode(vector[name].as_str().unwrap()).unwrap();
        let key = |bytes: Vec<u8>| -> [u8; 32] { bytes.try_into().unwrap() };
        let psk = |name: &str| key(hex::decode(vector[name][0].as_str().unwrap()).unwrap());

        let (init_static, resp_static) = (key(bytes("init_static")), key(bytes("resp_static")));
        let (init_eph, resp_eph) = (bytes("init_ephemeral"), bytes("resp_ephemeral"));
        let (init_prologue, resp_prologue) = (bytes("init_prologue"), bytes("resp_prologue"));
        let (init_psk, resp_psk) = (psk("init_psks"), psk("resp_psks"));

        let mut initiator = build(
            Inputs {
                local_private: &init_static,
                psk: &init_psk,
                prologue: &init_prologue,
                fixed_ephemeral: Some(&init_eph),
            },
            Some(&key(bytes("init_remote_static"))),
        )
        .unwrap();
        let mut responder = build(
            Inputs {
                local_private: &resp_static,
                psk: &resp_psk,
                prologue: &resp_prologue,
                fixed_ephemeral: Some(&resp_eph),
            },
            None,
        )
        .unwrap();

        let messages: Vec<(Vec<u8>, Vec<u8>)> = vector["messages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| {
                let field = |name: &str| hex::decode(m[name].as_str().unwrap()).unwrap();
                (field("payload"), field("ciphertext"))
            })
            .collect();
        assert_eq!(messages.len(), 6);

        let mut out = vec![0u8; MAX_FRAME];
        let mut back = vec![0u8; MAX_FRAME];
        for (i, (payload, expected)) in messages.iter().take(2).enumerate() {
            let (from, to) = if i == 0 {
                (&mut initiator, &mut responder)
            } else {
                (&mut responder, &mut initiator)
            };
            let len = from.write_message(payload, &mut out).unwrap();
            assert_eq!(&out[..len], expected.as_slice(), "handshake message {i}");
            let read = to.read_message(expected, &mut back).unwrap();
            assert_eq!(&back[..read], payload.as_slice());
        }
        assert_eq!(initiator.get_handshake_hash(), bytes("handshake_hash"));

        let mut initiator = initiator.into_transport_mode().unwrap();
        let mut responder = responder.into_transport_mode().unwrap();
        for (i, (payload, expected)) in messages.iter().enumerate().skip(2) {
            let (from, to) = if i % 2 == 0 {
                (&mut initiator, &mut responder)
            } else {
                (&mut responder, &mut initiator)
            };
            let len = from.write_message(payload, &mut out).unwrap();
            assert_eq!(&out[..len], expected.as_slice(), "transport message {i}");
            let read = to.read_message(expected, &mut back).unwrap();
            assert_eq!(&back[..read], payload.as_slice());
        }
    }
}
