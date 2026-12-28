use std::fmt;

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

use crate::Error;

fn random<const N: usize>() -> Result<[u8; N], Error> {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).map_err(|_| Error::Random)?;
    Ok(bytes)
}

fn decode<const N: usize>(text: &str) -> Option<[u8; N]> {
    let bytes = Zeroizing::new(URL_SAFE_NO_PAD.decode(text).ok()?);
    bytes.as_slice().try_into().ok()
}

macro_rules! base64_serde {
    ($name:ident) => {
        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(&Zeroizing::new(URL_SAFE_NO_PAD.encode(self.0)))
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let text = Zeroizing::new(String::deserialize(deserializer)?);
                decode(&text)
                    .map(Self)
                    .ok_or_else(|| de::Error::custom("wrong length or encoding"))
            }
        }
    };
}

/// An X25519 public key.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct PublicKey([u8; 32]);
base64_serde!(PublicKey);

impl PublicKey {
    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

impl fmt::Debug for PublicKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PublicKey({})", URL_SAFE_NO_PAD.encode(self.0))
    }
}

/// 32 secret bytes: a pre-shared secret, a channel token or a relay key.
///
/// Wiped from memory when dropped and never printed. Comparison takes the same
/// time whether or not the values match.
#[derive(Clone, Zeroize, ZeroizeOnDrop)]
pub struct Secret([u8; 32]);
base64_serde!(Secret);

impl Secret {
    pub fn generate() -> Result<Self, Error> {
        random().map(Self)
    }

    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

impl PartialEq for Secret {
    fn eq(&self, other: &Self) -> bool {
        let difference = self
            .0
            .iter()
            .zip(other.0.iter())
            .fold(0u8, |acc, (a, b)| acc | (a ^ b));
        std::hint::black_box(difference) == 0
    }
}
impl Eq for Secret {}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(..)")
    }
}

/// A long-term X25519 keypair. Each pairing gets its own.
pub struct KeyPair {
    private: Secret,
    public: PublicKey,
}

impl KeyPair {
    pub fn generate() -> Result<Self, Error> {
        let pair = crate::handshake::params_builder()
            .generate_keypair()
            .map_err(|_| Error::Random)?;
        let private = Zeroizing::new(pair.private);
        Ok(Self {
            private: Secret::from_bytes(private.as_slice().try_into().map_err(|_| Error::Random)?),
            public: PublicKey::from_bytes(pair.public.try_into().map_err(|_| Error::Random)?),
        })
    }

    /// Rebuilds a keypair from the bytes a platform keystore gave back.
    pub fn from_parts(private: Secret, public: PublicKey) -> Self {
        Self { private, public }
    }

    pub fn private(&self) -> &Secret {
        &self.private
    }

    pub fn public(&self) -> &PublicKey {
        &self.public
    }
}

/// The relay's routing label for one pairing. Not secret from the relay.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ChannelId([u8; 16]);
base64_serde!(ChannelId);

impl ChannelId {
    pub fn generate() -> Result<Self, Error> {
        random().map(Self)
    }

    pub fn from_bytes(bytes: [u8; 16]) -> Self {
        Self(bytes)
    }

    pub fn as_bytes(&self) -> &[u8; 16] {
        &self.0
    }
}
