use std::path::Path;

#[cfg(windows)]
use tether_core::CallAction;
use tether_core::IncomingCall;

use crate::AppHandle;
#[cfg(windows)]
use crate::{clipboard, host::Identity};

#[cfg(windows)]
const COPY: &str = "copy";

#[cfg(windows)]
pub fn register(identity: &Identity, icon: Option<&Path>) {
    let path = format!(r"Software\Classes\AppUserModelId\{}", identity.id);
    if let Ok(key) = windows_registry::CURRENT_USER.create(path) {
        let _ = key.set_string("DisplayName", &identity.name);
        if let Some(icon) = icon {
            let _ = key.set_string("IconUri", icon.display().to_string());
        }
    }
}

#[cfg(windows)]
pub fn ring(app: &AppHandle, caller: &str, incoming: &IncomingCall) {
    use tauri_winrt_notification::{Duration, Toast};

    let mut toast = Toast::new(&app.identity().id)
        .title("Incoming call")
        .text1(caller)
        .duration(Duration::Long)
        .sound(None);
    if incoming.permits(incoming.call, CallAction::Silence) {
        toast = toast.add_button("Silence", "silence");
    }
    if incoming.can_decline {
        toast = toast.add_button("Decline", "decline");
    }
    let (handle, call) = (app.clone(), incoming.call);
    let _ = toast
        .on_activated(move |action| {
            match action.as_deref() {
                Some("silence") => {
                    let _ = crate::send_call(&handle, call, CallAction::Silence);
                }
                Some("decline") => {
                    let _ = crate::send_call(&handle, call, CallAction::Decline);
                }
                _ => crate::show(&handle),
            }
            Ok(())
        })
        .show();
}

#[cfg(not(windows))]
pub fn ring(_: &AppHandle, _: &str, _: &IncomingCall) {}

#[cfg(windows)]
pub fn show(app: &AppHandle, title: &str, body: &str, logo: Option<&Path>, code: Option<String>) {
    use tauri_winrt_notification::{IconCrop, Toast};

    let handle = app.clone();
    let mut toast = Toast::new(&app.identity().id)
        .title(title)
        .text1(body)
        .sound(None);
    if let Some(code) = &code {
        toast = toast.add_button(&format!("Copy {code}"), COPY);
    }
    toast = toast.on_activated(move |action| {
        let wanted = code.as_ref().filter(|_| action.as_deref() == Some(COPY));
        if !wanted.is_some_and(|code| clipboard::copy(code).is_ok()) {
            crate::show(&handle);
        }
        Ok(())
    });
    if let Some(logo) = logo {
        toast = toast.icon(logo, IconCrop::Square, "");
    }
    let _ = toast.show();
}

#[cfg(not(windows))]
pub fn show(_: &AppHandle, _: &str, _: &str, _: Option<&Path>, _: Option<String>) {}
