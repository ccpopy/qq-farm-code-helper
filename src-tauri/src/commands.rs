use crate::{
    app_state::{AppCore, WeChatAccountsResponse},
    protocol_capture::ProtocolCaptureStats,
    qq_identity::{self, LocalQqIdentity},
    server_sync::{ConnectionInfo, ServerClient},
    settings::{AppSettings, SettingsView},
    status::StatusPayload,
    updater::{self, UpdateInfo},
};
use serde::Serialize;
use std::sync::Arc;
use tauri::{AppHandle, State};

#[derive(Serialize)]
pub struct BootstrapPayload {
    pub settings: AppSettings,
    pub token_configured: bool,
    pub status: StatusPayload,
    pub startup_warning: Option<String>,
    pub identity_mode: &'static str,
}

#[tauri::command]
pub async fn get_bootstrap(core: State<'_, Arc<AppCore>>) -> Result<BootstrapPayload, String> {
    let (settings, status, startup_warning) = core.bootstrap().await?;
    Ok(BootstrapPayload {
        settings: settings.settings,
        token_configured: settings.token_configured,
        status,
        startup_warning,
        identity_mode: qq_identity::identity_mode(),
    })
}

#[tauri::command]
pub async fn save_settings(
    core: State<'_, Arc<AppCore>>,
    app: AppHandle,
    settings: AppSettings,
    token: Option<String>,
) -> Result<SettingsView, String> {
    core.save_settings(&app, settings, token).await
}

#[tauri::command]
pub async fn save_sync_options(
    core: State<'_, Arc<AppCore>>,
    app: AppHandle,
    auto_sync: bool,
    sync_official_friends: bool,
) -> Result<SettingsView, String> {
    core.save_sync_options(&app, auto_sync, sync_official_friends)
        .await
}

#[tauri::command]
pub async fn set_protocol_capture(
    core: State<'_, Arc<AppCore>>,
    app: AppHandle,
    enabled: bool,
) -> Result<SettingsView, String> {
    core.set_protocol_capture(&app, enabled).await
}

#[tauri::command]
pub async fn test_connection(
    core: State<'_, Arc<AppCore>>,
    server_url: String,
    token: Option<String>,
) -> Result<ConnectionInfo, String> {
    let token = match token.filter(|value| !value.trim().is_empty()) {
        Some(token) => token,
        None => core
            .stored_token()?
            .ok_or_else(|| "请填写后台登录 Token".to_owned())?,
    };
    ServerClient::new()?
        .test_connection(&server_url, &token)
        .await
}

#[tauri::command]
pub async fn start_capture(
    core: State<'_, Arc<AppCore>>,
    app: AppHandle,
    windows_system_proxy: Option<bool>,
) -> Result<(), String> {
    core.inner()
        .clone()
        .start_capture(app, windows_system_proxy.unwrap_or_default())
        .await
}

#[tauri::command]
pub async fn stop_capture(core: State<'_, Arc<AppCore>>, app: AppHandle) -> Result<(), String> {
    core.stop_capture(&app).await
}

#[tauri::command]
pub async fn cleanup_network(core: State<'_, Arc<AppCore>>, app: AppHandle) -> Result<(), String> {
    core.cleanup_network(&app).await
}

#[tauri::command]
pub async fn get_captured_code(
    core: State<'_, Arc<AppCore>>,
    qq_number: Option<String>,
) -> Result<String, String> {
    core.captured_code(qq_number.as_deref()).await
}

#[tauri::command]
pub async fn open_capture_directory(core: State<'_, Arc<AppCore>>) -> Result<(), String> {
    core.open_capture_directory().await
}

#[tauri::command]
pub async fn get_protocol_capture_stats(
    core: State<'_, Arc<AppCore>>,
) -> Result<Option<ProtocolCaptureStats>, String> {
    Ok(core.protocol_capture_stats().await)
}

#[tauri::command]
pub async fn detect_local_qqs(
    core: State<'_, Arc<AppCore>>,
) -> Result<Vec<LocalQqIdentity>, String> {
    qq_identity::detect_stable_all_async(core.login_history()).await
}

#[tauri::command]
pub async fn sync_account(
    core: State<'_, Arc<AppCore>>,
    app: AppHandle,
    qq_number: String,
) -> Result<(), String> {
    let qq_number = qq_number.trim();
    if qq_number.is_empty() {
        return Err("请选择要同步的 QQ 账号".to_owned());
    }
    let identity = if qq_identity::is_manual_identity_mode() {
        qq_identity::manual_identity(qq_number, core.login_history().as_ref())?
    } else {
        qq_identity::detect_selected_fast_async(core.login_history(), qq_number).await?
    };
    core.inner().clone().sync_account(app, identity).await
}

#[tauri::command]
pub async fn list_wechat_accounts(
    core: State<'_, Arc<AppCore>>,
) -> Result<WeChatAccountsResponse, String> {
    core.list_wechat_accounts().await
}

#[tauri::command]
pub async fn sync_wechat_account(
    core: State<'_, Arc<AppCore>>,
    app: AppHandle,
    account_id: Option<String>,
    account_name: Option<String>,
    expected_gid: Option<String>,
    expected_open_id: Option<String>,
) -> Result<(), String> {
    core.inner()
        .clone()
        .sync_wechat_account(
            app,
            account_id,
            account_name,
            expected_gid,
            expected_open_id,
        )
        .await
}

#[tauri::command]
pub async fn confirm_account_sync(
    core: State<'_, Arc<AppCore>>,
    app: AppHandle,
    qq_number: String,
) -> Result<(), String> {
    core.inner()
        .clone()
        .confirm_account_sync(app, qq_number)
        .await
}

#[tauri::command]
pub async fn dismiss_account_sync(
    core: State<'_, Arc<AppCore>>,
    app: AppHandle,
    qq_number: String,
) -> Result<(), String> {
    core.dismiss_account_sync(app, qq_number).await
}

#[tauri::command]
pub async fn cancel_account_sync(
    core: State<'_, Arc<AppCore>>,
    app: AppHandle,
) -> Result<(), String> {
    core.cancel_account_sync(&app).await
}

#[tauri::command]
pub async fn check_for_update() -> Result<UpdateInfo, String> {
    updater::check_for_update().await
}

#[tauri::command]
pub fn save_update_proxy(
    core: State<'_, Arc<AppCore>>,
    enabled: bool,
    proxy_url: String,
) -> Result<String, String> {
    core.set_update_proxy(enabled, &proxy_url)
}

#[tauri::command]
pub async fn install_update(
    core: State<'_, Arc<AppCore>>,
    app: AppHandle,
    use_proxy: bool,
    proxy_url: String,
) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let _ = (core, app, use_proxy, proxy_url);
        let info = updater::check_for_update().await?;
        crate::platform::open_url(&info.release_url)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let prepared = updater::prepare_update(use_proxy, &proxy_url).await?;
        core.shutdown().await;
        updater::launch_prepared_update(prepared)?;
        core.mark_exiting();
        app.exit(0);
        Ok(())
    }
}
