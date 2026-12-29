use std::time::Duration;

use tauri::{AppHandle, Manager, async_runtime::spawn};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::{Shared, publish};

const EVERY: Duration = Duration::from_secs(6 * 60 * 60);

fn enabled(app: &AppHandle) -> bool {
    app.config()
        .plugins
        .0
        .get("updater")
        .and_then(|updater| updater.get("pubkey"))
        .and_then(|key| key.as_str())
        .is_some_and(|key| !key.is_empty())
}

async fn find(app: &AppHandle) -> tauri_plugin_updater::Result<Option<Update>> {
    app.updater()?.check().await
}

pub fn watch(app: &AppHandle) {
    if !enabled(app) {
        return;
    }
    let app = app.clone();
    spawn(async move {
        loop {
            if let Ok(Some(update)) = find(&app).await {
                announce(&app, update.version, true);
            }
            tokio::time::sleep(EVERY).await;
        }
    });
}

fn announce(app: &AppHandle, version: String, notify: bool) {
    let version = crate::short(&version).to_string();
    let previous = app
        .state::<Shared>()
        .0
        .lock()
        .expect("state lock")
        .update
        .replace(version.clone());
    if notify && previous.as_ref() != Some(&version) {
        let _ = app
            .notification()
            .builder()
            .title(format!("Tether {version} is available"))
            .body("Open Tether to install it.")
            .show();
    }
    publish(app);
}

#[tauri::command]
pub async fn check_for_updates(app: AppHandle) -> Result<Option<String>, String> {
    if !enabled(&app) {
        return Err("Update checks are not enabled in this build".into());
    }
    let failed =
        |error: tauri_plugin_updater::Error| format!("Could not check for updates: {error}");
    let Some(update) = find(&app).await.map_err(failed)? else {
        let had_update = app
            .state::<Shared>()
            .0
            .lock()
            .expect("state lock")
            .update
            .take()
            .is_some();
        if had_update {
            publish(&app);
        }
        return Ok(None);
    };
    let version = crate::short(&update.version).to_string();
    announce(&app, update.version, false);
    Ok(Some(version))
}

#[tauri::command]
pub async fn install_update(app: AppHandle) -> Result<(), String> {
    let failed =
        |error: tauri_plugin_updater::Error| format!("The update was not installed: {error}");
    let Some(update) = find(&app).await.map_err(failed)? else {
        return Err("There is no newer version to install".into());
    };
    update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(failed)?;
    app.restart()
}
