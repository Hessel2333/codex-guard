pub mod error;
pub mod model;
pub mod proxy;
pub mod desktop;
mod desktop_commands;
mod proxy_commands;
#[cfg(target_os = "macos")]
mod mac_update;
pub mod service;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
mod repair;

#[cfg(windows)]
use error::AppError;
#[cfg(windows)]
use model::CodexStatus;

#[cfg(windows)]
#[tauri::command]
async fn get_codex_status() -> Result<CodexStatus, AppError> {
    // AppX and file I/O must never block the WebView event loop.
    tauri::async_runtime::spawn_blocking(service::get_codex_status)
        .await
        .map_err(|e| AppError::new("WORKER_FAILED", "Detection worker failed", e.to_string()))?
}

#[cfg(windows)]
#[tauri::command]
async fn repair_cli_path(confirmed: bool, expected_path: String, previous_path: Option<String>) -> Result<repair::RepairResult, AppError> {
    tauri::async_runtime::spawn_blocking(move || repair::repair(confirmed, &expected_path, previous_path.as_deref()))
        .await
        .map_err(|e| AppError::new("WORKER_FAILED", "Repair worker failed", e.to_string()))?
}

#[cfg(target_os = "macos")]
#[tauri::command]
fn restart_guard_after_update(app: tauri::AppHandle) {
    app.request_restart();
}

pub fn run() {
    let builder = tauri::Builder::default();
    #[cfg(windows)]
    let builder = builder.plugin(tauri_plugin_updater::Builder::new().build());
    #[cfg(target_os = "macos")]
    let builder = {
        // The updater replaces the enclosing .app. Never point it at target/debug
        // or at an unpackaged executable's parent directory.
        let packaged = std::env::current_exe().is_ok_and(|exe| mac_update::bundle(&exe).is_some());
        let supported = packaged && cfg!(target_arch = "aarch64");
        let builder = if supported {
            builder.plugin(tauri_plugin_updater::Builder::new().build())
        } else {
            builder
        };
        builder.append_invoke_initialization_script(format!(
            ";Object.defineProperties(window, {{ __GUARD_MACOS__: {{value: true}}, __GUARD_CAN_UPDATE__: {{value: {supported}}} }});"
        ))
    };
    builder
        .setup(|_| {
            desktop::sidebar::start()?;
            #[cfg(target_os = "macos")]
            desktop::cursors::start()?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            desktop_commands::sidebar_sort,
            #[cfg(target_os = "macos")]
            desktop_commands::inspect_activity,
            #[cfg(target_os = "macos")]
            desktop_commands::stop_activity,
            #[cfg(target_os = "macos")]
            desktop_commands::inspect_cursors,
            #[cfg(target_os = "macos")]
            desktop_commands::clear_cursors,
            #[cfg(target_os = "macos")]
            desktop_commands::set_cursor_auto_cleanup,
            #[cfg(windows)]
            get_codex_status,
            #[cfg(windows)]
            repair_cli_path,
            desktop_commands::get_desktop_config_status,
            desktop_commands::preview_desktop_config,
            desktop_commands::preview_desktop_restore,
            desktop_commands::apply_desktop_config,
            desktop_commands::restore_desktop_config,
            desktop_commands::verify_desktop_config,
            desktop_commands::inspect_desktop_session,
            desktop_commands::launch_desktop_config,
            #[cfg(target_os = "macos")]
            proxy_commands::choose_mac_path,
            #[cfg(target_os = "macos")]
            proxy_commands::check_proxy_ports,
            #[cfg(target_os = "macos")]
            mac_update::mac_update_location,
            #[cfg(target_os = "macos")]
            mac_update::open_mac_install_help,
            #[cfg(target_os = "macos")]
            restart_guard_after_update,
            proxy_commands::get_proxy_status,
            proxy_commands::save_proxy_settings,
            proxy_commands::launch_codex_proxy,
            proxy_commands::stop_codex_proxy,
            proxy_commands::get_proxy_logs,
            #[cfg(windows)]
            proxy_commands::install_proxy_shortcuts,
            proxy_commands::get_proxy_startup_intent,
        ])
        .run(tauri::generate_context!())
        .expect("Unable to start Codex Guard");
}
