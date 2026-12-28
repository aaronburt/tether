use tether_link::Pairing;

#[cfg(windows)]
fn vault() -> tether_link::Vault {
    tether_link::Vault::new("Tether")
}

#[cfg(windows)]
pub fn load() -> Result<Option<Pairing>, String> {
    vault().load()
}

#[cfg(windows)]
pub fn save(pairing: &Pairing) -> Result<(), String> {
    vault().save(pairing)
}

#[cfg(windows)]
pub fn forget() -> Result<(), String> {
    vault().forget()
}

#[cfg(not(windows))]
pub fn load() -> Result<Option<Pairing>, String> {
    Ok(None)
}

#[cfg(not(windows))]
pub fn save(_: &Pairing) -> Result<(), String> {
    Err("keys can only be stored on Windows".into())
}

#[cfg(not(windows))]
pub fn forget() -> Result<(), String> {
    Ok(())
}
