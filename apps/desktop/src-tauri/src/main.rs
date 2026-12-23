#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod capture;
mod lan;
mod presence;
mod trust;
mod service;
mod policy;
mod power_local;
mod runtime_check;
mod runtime_installer;
mod update;
mod server_profiles;
mod connection_check;
mod viewer_locale;
use tauri::Manager;

fn main() {
    if let Some(code)=runtime_check::installation_check_cli(){std::process::exit(code);}
    tauri::Builder::default()
        // Keep the existing login-launch entry identity across the display-name
        // change. Existing users may explicitly disable/re-enable it.
        .plugin(tauri_plugin_autostart::Builder::new().app_name("Remote EX").build())
        .plugin(tauri_plugin_opener::init())
        .setup(|app|{service::setup_tray(app.handle());Ok(())})
        .manage(lan::SessionManager::default())
        .manage(lan::RoutedManagers::default())
        .manage(presence::PresenceManager::default())
        .invoke_handler(tauri::generate_handler![
            service::platform_capabilities,
            runtime_check::runtime_check,
            runtime_installer::install_runtime,
            update::build_info,
            update::check_updates,
            update::open_help,
            update::open_release,
            update::verify_release_archive,
            update::open_release_asset,
            update::verify_release_set,
            update::verify_offline_release,
            viewer_locale::set_viewer_locale,
            viewer_locale::set_viewer_theme,
            connection_check::server_preflight,
            server_profiles::server_profiles_list,
            server_profiles::server_profile_save,
            server_profiles::server_profile_remove,
            server_profiles::server_profile_edit,
            server_profiles::server_profile_export,
            server_profiles::server_profile_import_preview,
            server_profiles::server_profile_import_apply,
            service::startup_status,
            service::startup_change,
            service::stop_all,
            service::wake_lan,
            policy::host_policy_list,
            policy::host_policy_save,
            policy::host_policy_revoke,
            lan::host_policy_activate,
            capture::capture_permission,
            capture::request_capture_permission,
            capture::list_displays,
            capture::capture_preview,
            lan::lan_prepare,
            lan::routed_prepare,
            lan::routed_password_prepare,
            lan::routed_password_forget,
            lan::routed_confirm,
            lan::routed_status,
            lan::routed_identity_info,
            lan::routed_disconnect,
            lan::routed_clear_finished,
            lan::routed_transfer_pause,
            lan::routed_audio_volume,
            lan::routed_catalog_select,
            lan::routed_catalog_batch_select,
            lan::routed_manage_submit,
            lan::routed_manage_approve,
            lan::routed_power_approve,
            lan::routed_privacy_change,
            lan::select_transfer_file,
            lan::inspect_transfer_checkpoint,
            lan::lan_status,
            lan::lan_clear_finished,
            lan::session_support_report,
            lan::lan_confirm,
            lan::lan_disconnect,
            presence::presence_start,
            presence::presence_status,
            presence::presence_stop,
            presence::presence_lookup,
            presence::persistent_identity_info,
            trust::trusted_list,
            trust::trusted_add,
            trust::trusted_remove,
            trust::trusted_metadata,
            trust::trusted_rename,
            trust::connection_history,
            trust::transfer_history,
            trust::clear_transfer_history,
            trust::clear_connection_history,
            trust::invitation_create,
            trust::invitation_parse,
        ])
        .on_window_event(|window, event| {
            if window.label() == "main" && matches!(event, tauri::WindowEvent::CloseRequested { .. }) {
                window.state::<presence::PresenceManager>().request_stop();
                window.state::<lan::RoutedManagers>().shutdown();
                window.state::<lan::SessionManager>().shutdown();
            }
        })
        .build(tauri::generate_context!())
        .expect("failed to build EX Remote")
        .run(|app, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                app.state::<presence::PresenceManager>().request_stop();
                app.state::<lan::RoutedManagers>().shutdown();
                app.state::<lan::SessionManager>().shutdown();
            }
        });
}
