mod commands;
mod state;
mod updater;

use phantom_storage::Storage;
use state::AppState;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

pub fn run() {
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .init();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if event.state() == ShortcutState::Pressed {
                        if let Some(state) = app.try_state::<AppState>() {
                            let stopped = state.runner.emergency_stop_all();
                            let msg = format!("急停热键 ({shortcut}) 触发 · 已中止 {stopped} 个任务");
                            tracing::warn!("{msg}");
                            let _ = app.emit("failsafe:triggered", msg);
                        }
                    }
                })
                .build(),
        )
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| std::env::temp_dir().join("PhantomInput"));
            let db_path = data_dir.join("phantom_input.db");
            let storage = Storage::open(&db_path)?;
            app.manage(AppState::new(storage));

            let emergency_shortcut =
                Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::F12);
            if let Err(e) = app.global_shortcut().register(emergency_shortcut) {
                tracing::warn!("注册全局急停热键失败: {e}");
            }

            // 系统托盘
            let show_item = MenuItem::with_id(app, "tray_show", "打开面板", true, None::<&str>)?;
            let stop_item = MenuItem::with_id(app, "tray_stop", "紧急急停", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "tray_quit", "退出", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_item, &stop_item, &quit_item])?;

            let mut tray_builder = TrayIconBuilder::new()
                .menu(&menu)
                .tooltip("PhantomInput")
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "tray_show" => {
                        if let Some(w) = app.get_webview_window("main") {
                            let _ = w.show();
                            let _ = w.set_focus();
                        }
                    }
                    "tray_stop" => {
                        if let Some(state) = app.try_state::<AppState>() {
                            let n = state.runner.emergency_stop_all();
                            let _ = app.emit("failsafe:triggered", format!("托盘急停 · 已中止 {n} 个任务"));
                        }
                    }
                    "tray_quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        let app = tray.app_handle();
                        if let Some(w) = app.get_webview_window("main") {
                            let _ = w.show();
                            let _ = w.set_focus();
                        }
                    }
                });
            if let Some(icon) = app.default_window_icon() {
                tray_builder = tray_builder.icon(icon.clone());
            }
            let _ = tray_builder.build(app)?;

            // 启动 GitHub Release 监听轮询（启动 5 秒后首次检查，之后每 30 分钟轮询）
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                loop {
                    if let Ok(info) = updater::check_github_release().await {
                        if info.has_update {
                            let _ = handle.emit("updater:available", &info);
                        }
                    }
                    tokio::time::sleep(std::time::Duration::from_secs(1800)).await;
                }
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_system_status,
            commands::list_windows,
            commands::inspect_window,
            commands::pick_window_at_cursor,
            commands::send_probe_input,
            commands::list_macros,
            commands::save_macro,
            commands::delete_macro,
            commands::scan_local_ghub_macros,
            commands::preview_import_file,
            commands::confirm_import_macros,
            commands::export_macro_file,
            commands::list_window_profiles,
            commands::save_window_profile,
            commands::delete_window_profile,
            commands::start_macro_task,
            commands::stop_macro_task,
            commands::emergency_stop_all,
            commands::list_active_tasks,
            commands::list_recent_logs,
            commands::relaunch_as_admin,
            commands::check_for_updates,
            commands::download_and_install_update,
        ])
        .run(tauri::generate_context!())
        .expect("error while running PhantomInput tauri application");
}
