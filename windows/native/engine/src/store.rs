use tether_link::Pairing;

use crate::host::Identity;

#[cfg(windows)]
fn vault(identity: &Identity) -> tether_link::Vault {
    tether_link::Vault::new(&identity.vault)
}

#[cfg(windows)]
pub fn load(identity: &Identity) -> Result<Option<Pairing>, String> {
    vault(identity).load()
}

#[cfg(windows)]
pub fn save(identity: &Identity, pairing: &Pairing) -> Result<(), String> {
    vault(identity).save(pairing)
}

#[cfg(windows)]
pub fn forget(identity: &Identity) -> Result<(), String> {
    vault(identity).forget()
}

#[cfg(not(windows))]
pub fn load(_: &Identity) -> Result<Option<Pairing>, String> {
    Ok(None)
}

#[cfg(not(windows))]
pub fn save(_: &Identity, _: &Pairing) -> Result<(), String> {
    Err("keys can only be stored on Windows".into())
}

#[cfg(not(windows))]
pub fn forget(_: &Identity) -> Result<(), String> {
    Ok(())
}
