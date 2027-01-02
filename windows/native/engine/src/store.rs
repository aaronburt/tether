#[cfg(windows)]
mod system {
    use serde::{Serialize, de::DeserializeOwned};
    use tether_link::{DirectPairing, Pairing, Vault};

    use crate::host::Identity;

    pub trait Kept {
        const BESIDE: &str;
    }

    impl Kept for Pairing {
        const BESIDE: &str = "";
    }

    impl Kept for DirectPairing {
        const BESIDE: &str = " Direct";
    }

    fn vault<T: Kept>(identity: &Identity) -> Vault {
        Vault::new(&format!("{}{}", identity.entry, T::BESIDE))
    }

    pub fn load<T: Kept + DeserializeOwned>(identity: &Identity) -> Result<Option<T>, String> {
        vault::<T>(identity).load()
    }

    pub fn save<T: Kept + Serialize>(identity: &Identity, pairing: &T) -> Result<(), String> {
        vault::<T>(identity).save(pairing)
    }

    pub fn forget(identity: &Identity) -> Result<(), String> {
        vault::<Pairing>(identity).forget()
    }
}

#[cfg(windows)]
pub use system::{forget, load, save};

#[cfg(not(windows))]
use crate::host::Identity;

#[cfg(not(windows))]
pub fn load<T>(_: &Identity) -> Result<Option<T>, String> {
    Ok(None)
}

#[cfg(not(windows))]
pub fn save<T>(_: &Identity, _: &T) -> Result<(), String> {
    Err("keys can only be stored on Windows".into())
}

#[cfg(not(windows))]
pub fn forget(_: &Identity) -> Result<(), String> {
    Ok(())
}
