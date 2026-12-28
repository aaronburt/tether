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
                announce(&app, update.version);
            }
            tokio::time::sleep(EVERY).await;
        }
    });
}

fn announce(app: &AppHandle, version: String) {
    let version = version.strip_suffix(".0").unwrap_or(&version).to_string();
    let previous = app
        .state::<Shared>()
        .0
        .lock()
        .expect("state lock")
        .update
        .replace(version.clone());
    if previous.as_ref() != Some(&version) {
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
