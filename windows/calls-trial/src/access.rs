use windows::{
    ApplicationModel::{
        Calls::{PhoneCallManager, PhoneLineTransportDevice},
        Package,
    },
    Security::Authorization::AppCapabilityAccess::{AppCapability, AppCapabilityAccessStatus},
    core::{HSTRING, Result},
};

use crate::phone;

const CAPABILITIES: [&str; 2] = ["phoneLineTransportManagement", "phoneCall"];
const ABSENT_PHONE: &str = r"\\?\BTHENUM#{0000111f-0000-1000-8000-00805f9b34fb}_VID&0001000f_PID&1200#7&1&0&020000000001_C00000000#{0000111f-0000-1000-8000-00805f9b34fb}";

pub fn identity() -> Option<String> {
    let name = Package::Current().ok()?.Id().ok()?.FullName().ok()?;
    Some(name.to_string())
}

pub fn capability(name: &str) -> String {
    let status = AppCapability::Create(&HSTRING::from(name)).and_then(|c| c.CheckAccess());
    match status {
        Ok(AppCapabilityAccessStatus::Allowed) => "allowed".into(),
        Ok(AppCapabilityAccessStatus::DeniedBySystem) => "denied by Windows".into(),
        Ok(AppCapabilityAccessStatus::NotDeclaredByApp) => "not declared".into(),
        Ok(AppCapabilityAccessStatus::DeniedByUser) => "denied in Windows settings".into(),
        Ok(AppCapabilityAccessStatus::UserPromptRequired) => "needs a prompt".into(),
        Ok(other) => format!("unknown ({})", other.0),
        Err(error) => format!("error ({error})"),
    }
}

fn shown<T: std::fmt::Debug>(result: Result<T>) -> String {
    match result {
        Ok(value) => format!("{value:?}"),
        Err(error) => format!("error ({error})"),
    }
}

pub fn report() -> Result<()> {
    println!("identity={}", identity().unwrap_or("none".into()));
    for name in CAPABILITIES {
        println!("{name}={}", capability(name));
    }
    let store = PhoneCallManager::RequestStoreAsync().and_then(|s| s.join());
    println!("call-store={}", shown(store.map(|_| "opened")));
    println!("phones={}", shown(phone::paired().map(|p| p.len())));

    let absent = PhoneLineTransportDevice::FromId(&HSTRING::from(ABSENT_PHONE));
    println!(
        "absent-phone={}",
        shown(absent.as_ref().map(|_| "opened").map_err(Clone::clone))
    );
    if let Ok(device) = absent {
        println!(
            "absent-phone-access={}",
            shown(device.RequestAccessAsync().and_then(|a| a.join()))
        );
        println!("absent-phone-register={}", shown(device.RegisterApp()));
        println!("absent-phone-registered={}", shown(device.IsRegistered()));
        println!("absent-phone-unregister={}", shown(device.UnregisterApp()));
    }
    Ok(())
}
