use crate::{
    error::AppError,
    proxy::{self, LaunchReceipt, ProxyLogs, ProxySettings, ProxyStatus},
};

async fn worker<T: Send + 'static>(
    job: impl FnOnce() -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    tauri::async_runtime::spawn_blocking(job)
        .await
        .map_err(|e| {
            AppError::new(
                "WORKER_FAILED",
                "Proxy operation worker failed",
                e.to_string(),
            )
        })?
}
#[tauri::command]
pub async fn get_proxy_status() -> Result<ProxyStatus, AppError> {
    worker(proxy::status).await
}
#[tauri::command]
pub async fn save_proxy_settings(settings: ProxySettings) -> Result<ProxySettings, AppError> {
    worker(move || proxy::save_settings(settings)).await
}
#[tauri::command]
pub async fn launch_codex_proxy(
    administrator: bool,
    confirmed: bool,
) -> Result<LaunchReceipt, AppError> {
    worker(move || {
        if administrator {
            proxy::launch_admin(confirmed)
        } else {
            proxy::launch(confirmed)
        }
    })
    .await
}
#[tauri::command]
pub async fn stop_codex_proxy(confirmed: bool) -> Result<Vec<u32>, AppError> {
    worker(move || proxy::stop(confirmed)).await
}
#[tauri::command]
pub async fn get_proxy_logs() -> Result<ProxyLogs, AppError> {
    worker(proxy::get_logs).await
}
#[cfg(windows)]
#[tauri::command]
pub async fn install_proxy_shortcuts() -> Result<Vec<String>, AppError> {
    worker(proxy::install_shortcuts).await
}
#[tauri::command]
pub fn get_proxy_startup_intent() -> Option<String> {
    proxy::startup_intent()
}

#[cfg(target_os = "macos")]
#[tauri::command]
pub async fn choose_mac_path(
    app: tauri::AppHandle,
    directory: bool,
) -> Result<Option<String>, AppError> {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSModalResponseOK, NSOpenPanel};
    use objc2_foundation::NSString;
    let (send, receive) = std::sync::mpsc::channel();
    app.run_on_main_thread(move || {
        let panel = NSOpenPanel::openPanel(MainThreadMarker::new().expect("AppKit main thread"));
        panel.setCanChooseDirectories(directory);
        panel.setCanChooseFiles(!directory);
        panel.setAllowsMultipleSelection(false);
        panel.setShowsHiddenFiles(directory);
        panel.setTitle(Some(&NSString::from_str(if directory {
            "选择 Codex 配置目录"
        } else {
            "选择 Codex 桌面应用"
        })));
        panel.setPrompt(Some(&NSString::from_str("选择")));
        let path = if panel.runModal() == NSModalResponseOK {
            panel
                .URL()
                .and_then(|url| url.to_file_path())
                .map(|p| p.display().to_string())
        } else {
            None
        };
        let _ = send.send(path);
    })
    .map_err(|e| proxy::failure("PICKER", "无法打开文件选择器", e))?;
    worker(move || {
        receive
            .recv()
            .map_err(|e| proxy::failure("PICKER", "无法获取所选路径", e))
    })
    .await
}

#[cfg(target_os = "macos")]
#[tauri::command]
pub async fn check_proxy_ports(settings: ProxySettings) -> Result<[bool; 2], AppError> {
    worker(move || proxy::macos::check_ports(&settings)).await
}
