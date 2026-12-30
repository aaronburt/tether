use std::{sync::mpsc, time::Duration};

use windows::{
    ApplicationModel::Calls::{
        PhoneCallManager, PhoneLine, PhoneLineTransport, PhoneLineTransportDevice,
        PhoneLineWatcher, PhoneLineWatcherEventArgs,
    },
    Devices::Enumeration::{DeviceAccessStatus, DeviceInformation},
    Foundation::TypedEventHandler,
    core::{GUID, HSTRING, Result},
};

const LINE_WAIT: Duration = Duration::from_secs(20);

pub struct Paired {
    pub name: String,
    pub id: HSTRING,
}

pub fn paired() -> Result<Vec<Paired>> {
    let selector = PhoneLineTransportDevice::GetDeviceSelectorForPhoneLineTransport(
        PhoneLineTransport::Bluetooth,
    )?;
    let found = DeviceInformation::FindAllAsyncAqsFilter(&selector)?.join()?;
    found
        .into_iter()
        .map(|device| {
            Ok(Paired {
                name: device.Name()?.to_string(),
                id: device.Id()?,
            })
        })
        .collect()
}

pub fn access_name(status: DeviceAccessStatus) -> &'static str {
    match status {
        DeviceAccessStatus::Allowed => "allowed",
        DeviceAccessStatus::DeniedByUser => "denied in Windows settings",
        DeviceAccessStatus::DeniedBySystem => "denied by Windows",
        _ => "not decided",
    }
}

pub fn release_all() -> Result<()> {
    for phone in paired()? {
        let device = PhoneLineTransportDevice::FromId(&phone.id)?;
        if device.IsRegistered()? {
            device.UnregisterApp()?;
            println!("Let go of {}'s calls.", phone.name);
        }
    }
    Ok(())
}

pub struct Lines {
    watcher: PhoneLineWatcher,
    added: mpsc::Receiver<GUID>,
}

impl Lines {
    pub fn watch() -> Result<Self> {
        let watcher = PhoneCallManager::RequestStoreAsync()?
            .join()?
            .RequestLineWatcher()?;
        let (sender, added) = mpsc::channel();
        watcher.LineAdded(&TypedEventHandler::new(
            move |_, args: windows::core::Ref<PhoneLineWatcherEventArgs>| {
                let _ = sender.send(args.ok()?.LineId()?);
                Ok(())
            },
        ))?;
        watcher.Start()?;
        Ok(Self { watcher, added })
    }

    pub fn wait_for(&self, device: &HSTRING) -> Result<Option<PhoneLine>> {
        let wanted = device.to_string();
        while let Ok(id) = self.added.recv_timeout(LINE_WAIT) {
            let line = PhoneLine::FromIdAsync(id)?.join()?;
            if line
                .TransportDeviceId()?
                .to_string()
                .eq_ignore_ascii_case(&wanted)
            {
                return Ok(Some(line));
            }
        }
        Ok(None)
    }
}

impl Drop for Lines {
    fn drop(&mut self) {
        let _ = self.watcher.Stop();
    }
}
