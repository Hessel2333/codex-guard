use crate::{
    desktop::{self, ApplyRequest, LaunchRequest, RestoreRequest, Selection},
    error::AppError,
};

async fn worker<T: Send + 'static>(
    job: impl FnOnce() -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    tauri::async_runtime::spawn_blocking(job)
        .await
        .map_err(|e| AppError::new("WORKER_FAILED", "桌面配置操作未完成", e.to_string()))?
}

#[cfg(target_os = "macos")]
#[tauri::command]
pub async fn inspect_cursors() -> Result<desktop::cursors::Status, AppError> {
    worker(desktop::cursors::inspect).await
}

#[cfg(target_os = "macos")]
#[tauri::command]
pub async fn clear_cursors(
    revision: String,
    confirmed: bool,
) -> Result<desktop::cursors::Status, AppError> {
    worker(move || desktop::cursors::clear(&revision, confirmed)).await
}

#[cfg(target_os = "macos")]
#[tauri::command]
pub async fn set_cursor_auto_cleanup(enabled: bool) -> Result<(), AppError> {
    worker(move || desktop::cursors::set_automatic(enabled)).await
}
#[tauri::command]
pub async fn launch_desktop_config(
    request: LaunchRequest,
) -> Result<crate::proxy::LaunchReceipt, AppError> {
    worker(move || desktop::launch(request)).await
}
#[tauri::command]
pub async fn get_desktop_config_status(selection: Selection) -> Result<desktop::Status, AppError> {
    worker(move || desktop::status(selection)).await
}
#[tauri::command]
pub async fn preview_desktop_config(
    selection: Selection,
    revision: String,
    target_identity: String,
    edits: Vec<desktop::config::Edit>,
) -> Result<desktop::Preview, AppError> {
    worker(move || desktop::preview(selection, revision, target_identity, edits)).await
}
#[tauri::command]
pub async fn preview_desktop_restore(
    selection: Selection,
    revision: String,
    target_identity: String,
    snapshot_id: String,
) -> Result<desktop::Preview, AppError> {
    worker(move || desktop::preview_restore(selection, revision, target_identity, snapshot_id))
        .await
}
#[tauri::command]
pub async fn apply_desktop_config(
    request: ApplyRequest,
) -> Result<desktop::OperationResult, AppError> {
    worker(move || desktop::apply(request)).await
}
#[tauri::command]
pub async fn restore_desktop_config(
    request: RestoreRequest,
) -> Result<desktop::OperationResult, AppError> {
    worker(move || desktop::restore(request)).await
}
#[tauri::command]
pub async fn inspect_desktop_session(
    selection: Selection,
    revision: String,
    target_identity: String,
    thread_id: Option<String>,
) -> Result<desktop::sessions::Report, AppError> {
    worker(move || {
        desktop::sessions::inspect(selection, &revision, &target_identity, thread_id.as_deref())
    })
    .await
}
#[tauri::command]
pub async fn verify_desktop_config(
    selection: Selection,
    revision: String,
    target_identity: String,
) -> Result<desktop::Probe, AppError> {
    worker(move || desktop::verify(selection, revision, target_identity)).await
}

#[tauri::command]
pub async fn sidebar_sort(
    selection: Selection,
    action: desktop::sidebar::Action,
) -> Result<desktop::sidebar::Status, AppError> {
    worker(move || desktop::sidebar::run(selection, action)).await
}

#[cfg(target_os = "macos")]
#[tauri::command]
pub async fn inspect_activity(selection: Selection) -> Result<desktop::activity::Report, AppError> {
    worker(move || desktop::activity::inspect(&selection)).await
}

#[cfg(target_os = "macos")]
#[tauri::command]
pub async fn stop_activity(
    selection: Selection,
    revision: String,
    confirmed: bool,
) -> Result<(), AppError> {
    worker(move || desktop::activity::stop(&selection, &revision, confirmed)).await
}
