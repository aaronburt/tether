use std::path::Path;

use tauri::AppHandle;

#[cfg(windows)]
pub fn show(app: &AppHandle, title: &str, body: &str, logo: Option<&Path>) {
    use tauri_winrt_notification::{IconCrop, Toast};

    let development = tauri::utils::platform::current_exe().is_ok_and(|exe| {
        exe.parent()
            .is_some_and(|dir| dir.ends_with("target/debug") || dir.ends_with("target/release"))
    });
    let id = if development {
        Toast::POWERSHELL_APP_ID
    } else {
        app.config().identifier.as_str()
    };
    let mut toast = Toast::new(id).title(title).text1(body).sound(None);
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
