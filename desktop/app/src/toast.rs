use std::path::Path;

use tauri::AppHandle;
#[cfg(windows)]
use tether_core::CallAction;
use tether_core::IncomingCall;

#[cfg(windows)]
fn app_id(app: &AppHandle) -> &str {
    use tauri_winrt_notification::Toast;

    let development = tauri::utils::platform::current_exe().is_ok_and(|exe| {
        exe.parent()
            .is_some_and(|dir| dir.ends_with("target/debug") || dir.ends_with("target/release"))
    });
    if development {
        Toast::POWERSHELL_APP_ID
    } else {
        app.config().identifier.as_str()
    }
}

#[cfg(windows)]
pub fn ring(app: &AppHandle, caller: &str, incoming: &IncomingCall) {
    use tauri_winrt_notification::{Duration, Toast};

    let mut toast = Toast::new(app_id(app))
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
pub fn ring(app: &AppHandle, caller: &str, _incoming: &IncomingCall) {
    show(app, "Incoming call", caller, None);
}

#[cfg(windows)]
pub fn show(app: &AppHandle, title: &str, body: &str, logo: Option<&Path>) {
    use tauri_winrt_notification::{IconCrop, Toast};

    let mut toast = Toast::new(app_id(app)).title(title).text1(body).sound(None);
    if let Some(logo) = logo {
        toast = toast.icon(logo, IconCrop::Square, "");
    }
    let _ = toast.show();
}

#[cfg(not(windows))]
pub fn show(app: &AppHandle, title: &str, body: &str, _logo: Option<&Path>) {
    use tauri_plugin_notification::NotificationExt;

    let _ = app.notification().builder().title(title).body(body).show();
}
