use serde::{Serialize, de::DeserializeOwned};

pub struct Vault {
    service: String,
}

impl Vault {
    pub fn new(service: &str) -> Self {
        Self {
            service: service.into(),
        }
    }

    pub fn load<T: DeserializeOwned>(&self) -> Result<Option<T>, String> {
        self.read()?
            .map(|text| {
                serde_json::from_str(&text).map_err(|_| "the saved pairing is damaged".into())
            })
            .transpose()
    }

    pub fn save<T: Serialize>(&self, pairing: &T) -> Result<(), String> {
        self.write(&serde_json::to_string(pairing).map_err(|error| error.to_string())?)
    }

    fn entry(&self) -> Result<keyring_core::Entry, String> {
        if keyring_core::get_default_store().is_none() {
            let store =
                windows_native_keyring_store::Store::new().map_err(|error| error.to_string())?;
            keyring_core::set_default_store(store);
        }
        keyring_core::Entry::new(&self.service, "pairing").map_err(|error| error.to_string())
    }

    fn read(&self) -> Result<Option<String>, String> {
        match self.entry()?.get_password() {
            Ok(value) => Ok(Some(value)),
            Err(keyring_core::Error::NoEntry) => Ok(None),
            Err(error) => Err(error.to_string()),
        }
    }

    fn write(&self, value: &str) -> Result<(), String> {
        self.entry()?
            .set_password(value)
            .map_err(|error| error.to_string())
    }

    pub fn forget(&self) -> Result<(), String> {
        match self.entry()?.delete_credential() {
            Ok(()) | Err(keyring_core::Error::NoEntry) => Ok(()),
            Err(error) => Err(error.to_string()),
        }
    }
}
