pub mod agent;
pub mod commands;
pub mod config;
pub mod db;
pub mod error;
pub mod logging;
pub mod platform;
pub mod provider;
pub mod pty;
pub mod secrets;
pub mod session;
pub mod supervisor;
pub mod transport;
pub mod workflow;

use std::sync::Arc;
use std::time::{Duration, Instant};

use tauri::menu::{AboutMetadata, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager};

use commands::AppState;
use pty::PtyMultiplexer;
use secrets::SecretsManager;
use supervisor::detection::DetectionManager;
use supervisor::SupervisorManager;
use transport::paste::PasteHandler;
use transport::pty_bridge::{PtyBridge, ResizeCoalescer};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Initialize logging (best-effort — don't crash if log dir is unwritable)
    if let Err(e) = logging::init_logging() {
        eprintln!("Warning: failed to initialize logging: {e}");
    }

    // Create lazy-init cells for DB pool and shell — these will be
    // populated by background tasks inside .setup() so the window can
    // appear immediately without blocking on I/O.
    let db_pool_cell: Arc<tokio::sync::OnceCell<sqlx::SqlitePool>> =
        Arc::new(tokio::sync::OnceCell::new());
    let resolved_shell_cell: Arc<tokio::sync::OnceCell<String>> =
        Arc::new(tokio::sync::OnceCell::new());

    // Load configuration
    let config = config::schema::load(&config::schema::config_path()).unwrap_or_default();

    // Create platform services (provides SidecarDetector for detection)
    let platform::PlatformServices {
        pty,
        shell,
        secrets,
        sidecar,
        path_env: _path_env,
    } = platform::create_platform();

    // Create detection manager with platform's sidecar detector
    let cache_path = dirs::cache_dir().map(|d| d.join("kartix").join("sidecar_cache.json"));
    let detection_manager = DetectionManager::new(sidecar, cache_path);

    // Create supervisor manager
    let supervisor_manager = SupervisorManager::new();
    let agent_run_manager = agent::AgentRunManager::new();

    // Create secrets manager
    let secrets_manager = SecretsManager::new(Arc::from(secrets));

    // Set explicit paths from config and load cache in a tokio runtime
    {
        let rt = tokio::runtime::Runtime::new().expect("failed to create tokio runtime");
        rt.block_on(async {
            detection_manager
                .set_explicit_paths(config.agents.cli_paths.clone())
                .await;
            detection_manager
                .set_detected_paths(config.agents.detected_cli_paths.clone())
                .await;
            if let Err(e) = detection_manager.load_cache_file().await {
                tracing::warn!("failed to load detection cache: {e}");
            }
        });
    }

    // Check for crash state from previous session
    let recovered_crash_state = match logging::recovery::load_crash_state() {
        Ok(Some(crash_state)) => {
            tracing::info!(
                tabs = crash_state.tab_layouts.len(),
                timestamp = %crash_state.timestamp,
                "previous crash state detected"
            );
            Some(crash_state)
        }
        Ok(None) => None,
        Err(e) => {
            tracing::warn!("failed to load crash state: {e}");
            None
        }
    };

    // Create PTY multiplexer
    let multiplexer = Arc::new(PtyMultiplexer::new_with_backend(Arc::from(pty)));

    // Create resize coalescer
    let resize_coalescer = ResizeCoalescer::new(Arc::clone(&multiplexer));

    // Create paste handler
    let paste_handler = PasteHandler::new(Arc::clone(&multiplexer));

    // Clone multiplexer for setup closure
    let multiplexer_for_setup = Arc::clone(&multiplexer);
    let last_menu_event = Arc::new(parking_lot::Mutex::new(None::<(String, Instant)>));
    let last_menu_event_for_handler = Arc::clone(&last_menu_event);

    // Read overlay mode from config for setup closure
    let overlay_mode = !config.appearance.window_decorations;

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_window_state::Builder::new().build())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    use tauri_plugin_global_shortcut::ShortcutState;
                    if event.state == ShortcutState::Pressed
                        && shortcut.key == tauri_plugin_global_shortcut::Code::Backquote
                    {
                        if let Some(window) = app.get_webview_window("main") {
                            if window.is_visible().unwrap_or(false) {
                                let _ = window.hide();
                            } else {
                                let _ = window.show();
                                let _ = window.set_focus();
                            }
                        }
                    }
                })
                .build(),
        )
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_dialog::init())
        .on_menu_event(move |app, event| {
            let id = event.id().as_ref();
            tracing::info!(menu_id = id, "native menu event received");
            {
                let mut last = last_menu_event_for_handler.lock();
                if let Some((last_id, last_at)) = last.as_ref() {
                    if last_id == id && last_at.elapsed() < Duration::from_millis(300) {
                        tracing::warn!(menu_id = id, "ignored duplicate native menu event");
                        return;
                    }
                }
                *last = Some((id.to_string(), Instant::now()));
            }
            if let Err(e) = app.emit("menu-action", id) {
                tracing::warn!("failed to emit menu action {id}: {e}");
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::create_pty,
            commands::write_pty,
            commands::resize_pty,
            commands::close_pty,
            commands::paste_to_pty,
            commands::detect_agents,
            commands::get_agent_settings,
            commands::list_command_history,
            commands::search_command_history,
            commands::export_session_history,
            commands::start_agent_run,
            commands::cancel_agent_run,
            commands::list_agent_runs,
            commands::get_agent_run_events,
            commands::save_agent_settings,
            commands::get_general_config,
            commands::save_general_config,
            commands::start_workflow_run,
            commands::list_workflow_runs,
            commands::get_workflow_steps,
            commands::get_tab_sessions,
            commands::take_recovered_crash_state,
            commands::save_crash_state,
        ])
        .setup(move |app| {
            // Build and set custom application menu.
            // This overrides the default macOS menu to route Cmd+W, Cmd+T, etc.
            // through Tauri events instead of native window actions.
            let menu = build_app_menu(app)?;
            app.set_menu(menu)?;

            // --- System Tray ---
            let tray_menu = tauri::menu::MenuBuilder::new(app)
                .text("tray-new-terminal", "New Terminal")
                .text("tray-toggle-visibility", "Toggle Visibility")
                .separator()
                .text("tray-quit", "Quit")
                .build()?;

            let _tray_icon = if let Some(icon) = app.default_window_icon().cloned() {
                Some(
                    TrayIconBuilder::new()
                        .icon(icon)
                        .menu(&tray_menu)
                        .tooltip("Kartix")
                        .on_menu_event(|app, event| {
                            let id = event.id().as_ref();
                            match id {
                                "tray-new-terminal" => {
                                    if let Err(e) = app.emit("menu-action", "new-tab") {
                                        tracing::warn!("failed to emit tray new-tab: {e}");
                                    }
                                    // Also show and focus the window
                                    if let Some(window) = app.get_webview_window("main") {
                                        let _ = window.show();
                                        let _ = window.set_focus();
                                    }
                                }
                                "tray-toggle-visibility" => {
                                    if let Some(window) = app.get_webview_window("main") {
                                        if window.is_visible().unwrap_or(false) {
                                            let _ = window.hide();
                                        } else {
                                            let _ = window.show();
                                            let _ = window.set_focus();
                                        }
                                    }
                                }
                                "tray-quit" => {
                                    app.exit(0);
                                }
                                _ => {}
                            }
                        })
                        .on_tray_icon_event(|tray, event| {
                            if let TrayIconEvent::Click {
                                button: MouseButton::Left,
                                button_state: MouseButtonState::Up,
                                ..
                            } = event
                            {
                                let app = tray.app_handle();
                                if let Some(window) = app.get_webview_window("main") {
                                    let _ = window.show();
                                    let _ = window.set_focus();
                                }
                            }
                        })
                        .build(app)?,
                )
            } else {
                tracing::warn!("default window icon unavailable; skipping tray initialization");
                None
            };

            // --- Tabs-in-Titlebar (Overlay mode) ---
            // When window_decorations is false in config, set the titlebar style
            // to overlay so the frontend can render tabs inside the titlebar area.
            // Traffic light inset is set in tauri.conf.json or via CSS padding.
            if overlay_mode {
                if let Some(window) = app.get_webview_window("main") {
                    #[cfg(target_os = "macos")]
                    {
                        use tauri::TitleBarStyle;
                        let _ = window.set_title_bar_style(TitleBarStyle::Overlay);
                    }
                    let _ = window; // suppress unused warning on non-macOS
                }
            }

            // --- Global Hotkey: register Ctrl+` shortcut ---
            // The plugin + handler are already registered in the builder chain.
            // Here we just register the actual shortcut binding.
            {
                use tauri_plugin_global_shortcut::GlobalShortcutExt;
                let shortcut = tauri_plugin_global_shortcut::Shortcut::new(
                    Some(tauri_plugin_global_shortcut::Modifiers::CONTROL),
                    tauri_plugin_global_shortcut::Code::Backquote,
                );
                if let Err(e) = app.handle().global_shortcut().register(shortcut) {
                    tracing::warn!("failed to register global shortcut Ctrl+`: {e}");
                }
            }

            // Start the PTY bridge — connects multiplexer output to Tauri events
            let bridge = PtyBridge::start(app.handle().clone(), Arc::clone(&multiplexer_for_setup));

            // Build app state with bridge ownership (Drop runs on app exit).
            // db_pool and resolved_shell are lazy OnceCell — populated by
            // background tasks below so the window appears immediately.
            let app_state = AppState {
                multiplexer: multiplexer_for_setup,
                resize_coalescer,
                paste_handler,
                detection_manager,
                supervisor_manager,
                agent_run_manager,
                config: parking_lot::RwLock::new(config),
                resolved_shell: Arc::clone(&resolved_shell_cell),
                secrets_manager,
                db_pool: Arc::clone(&db_pool_cell),
                recovered_crash_state: parking_lot::Mutex::new(recovered_crash_state),
                last_frontend_crash_state: parking_lot::Mutex::new(None),
                agent_bootstrap_lock: tokio::sync::Mutex::new(()),
                bridge,
            };

            app.manage(app_state);

            // --- 3.1b: Startup parallelization ---
            // Spawn DB init and shell resolution as async tasks so the
            // window does not block waiting for them.
            // Use tauri::async_runtime::spawn (not tokio::spawn) because
            // .setup() runs before the Tokio reactor is available on the
            // main thread.
            {
                let db_cell = Arc::clone(&db_pool_cell);
                tauri::async_runtime::spawn(async move {
                    match db::init_db().await {
                        Ok(pool) => {
                            tracing::info!("database initialized (async)");
                            let _ = db_cell.set(pool);
                        }
                        Err(e) => {
                            tracing::warn!("failed to initialize database: {e}");
                        }
                    }
                });
            }
            {
                let shell_cell = Arc::clone(&resolved_shell_cell);
                tauri::async_runtime::spawn(async move {
                    let resolved = shell
                        .default_shell()
                        .await
                        .map(|info| info.path.to_string_lossy().to_string())
                        .unwrap_or_else(|_| "/bin/zsh".to_string());
                    let _ = shell_cell.set(resolved);
                    tracing::info!("default shell resolved (async)");
                });
            }

            // Start periodic health check for managed sidecars (every 10s).
            // Clone from managed state since supervisor_manager was moved.
            if let Some(state) = app.try_state::<AppState>() {
                state
                    .supervisor_manager
                    .start_health_check(Duration::from_secs(10));
            }

            // --- Focus main window on startup ---
            if let Some(main_window) = app.get_webview_window("main") {
                let _ = main_window.set_focus();
            }

            tracing::info!("Kartix started");
            Ok(())
        })
        .on_window_event(|_window, _event| {
            // Let the default close behaviour run so window-state plugin
            // can persist position/size and the app quits normally.
        })
        .build(tauri::generate_context!())
        .expect("error while building Kartix")
        .run(|app_handle, event| {
            if let tauri::RunEvent::Exit = event {
                if let Some(state) = app_handle.try_state::<AppState>() {
                    if let Ok(rt) = tokio::runtime::Runtime::new() {
                        rt.block_on(state.supervisor_manager.stop_all());
                    } else {
                        tracing::warn!("failed to create tokio runtime for supervisor shutdown");
                    }

                    // Save crash state from active sessions on shutdown
                    let session_ids = state.multiplexer.session_ids();

                    if !session_ids.is_empty() {
                        let crash_state = state
                            .last_frontend_crash_state
                            .lock()
                            .clone()
                            .unwrap_or_else(|| {
                                // Fallback: build crash state from backend-side session data.
                                // Recover working directories from the PTY sessions so they're
                                // not lost if the frontend didn't send a snapshot before exit.
                                let sessions_map = state.multiplexer.manager().sessions_map();
                                let sessions = sessions_map.read();
                                let mut working_dirs = std::collections::HashMap::new();
                                let tab_layouts: Vec<logging::recovery::TabLayout> = session_ids
                                    .iter()
                                    .enumerate()
                                    .map(|(i, id)| {
                                        if let Some(session) = sessions.get(id) {
                                            working_dirs.insert(
                                                id.clone(),
                                                session.working_dir.to_string_lossy().to_string(),
                                            );
                                        }
                                        logging::recovery::TabLayout {
                                            tab_id: id.clone(),
                                            title: Some(format!("Terminal {}", i + 1)),
                                            position: i as u32,
                                            split_layout: None,
                                            is_active: i == 0,
                                        }
                                    })
                                    .collect();

                                logging::recovery::CrashState {
                                    tab_layouts,
                                    working_dirs,
                                    active_pane_session_id: session_ids.first().cloned(),
                                    scrollback_by_session: std::collections::HashMap::new(),
                                    timestamp: chrono::Utc::now().to_rfc3339(),
                                }
                            });

                        if let Err(e) = logging::recovery::save_crash_state(&crash_state) {
                            tracing::warn!("failed to save crash state on exit: {e}");
                        } else {
                            tracing::info!(
                                sessions = session_ids.len(),
                                "crash state saved on exit"
                            );
                        }
                    } else {
                        // No active sessions — clean shutdown, clear any stale crash state
                        if let Err(e) = logging::recovery::clear_crash_state() {
                            tracing::warn!("failed to clear crash state on exit: {e}");
                        }
                    }
                }
            }
        });
}

/// Build the custom application menu with keyboard accelerators routed
/// through Tauri events instead of native macOS window actions.
///
/// This fixes BUG-1 (Cmd+W closing the whole window) and BUG-2 (keyboard
/// shortcuts not reaching the WKWebView from external input).
fn build_app_menu(app: &tauri::App) -> tauri::Result<Menu<tauri::Wry>> {
    // --- Kartix (app) menu ---
    let app_menu = Submenu::with_items(
        app,
        "Kartix",
        true,
        &[
            &PredefinedMenuItem::about(app, Some("About Kartix"), Some(AboutMetadata::default()))?,
            &MenuItem::with_id(
                app,
                "show-settings",
                "Settings...",
                true,
                Some("CmdOrCtrl+,"),
            )?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::hide(app, None)?,
            &PredefinedMenuItem::hide_others(app, None)?,
            &PredefinedMenuItem::show_all(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::quit(app, None)?,
        ],
    )?;

    // --- File menu ---
    // Cmd+W is "Close Tab" (not "Close Window") — this is the BUG-1 fix.
    let file_menu = Submenu::with_items(
        app,
        "File",
        true,
        &[
            &MenuItem::with_id(app, "new-tab", "New Tab", true, Some("CmdOrCtrl+T"))?,
            &MenuItem::with_id(app, "close-tab", "Close Tab", true, Some("CmdOrCtrl+W"))?,
        ],
    )?;

    // --- Edit menu ---
    let edit_menu = Submenu::with_items(
        app,
        "Edit",
        true,
        &[
            &PredefinedMenuItem::undo(app, None)?,
            &PredefinedMenuItem::redo(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::cut(app, None)?,
            &PredefinedMenuItem::copy(app, None)?,
            &PredefinedMenuItem::paste(app, None)?,
            &PredefinedMenuItem::select_all(app, None)?,
        ],
    )?;

    // --- View menu ---
    let view_menu = Submenu::with_items(
        app,
        "View",
        true,
        &[
            &MenuItem::with_id(
                app,
                "toggle-sidebar",
                "Toggle Sidebar",
                true,
                Some("CmdOrCtrl+B"),
            )?,
            &MenuItem::with_id(
                app,
                "toggle-operator-panel",
                "Toggle Operator Panel",
                true,
                Some("CmdOrCtrl+Shift+O"),
            )?,
            &MenuItem::with_id(
                app,
                "show-settings",
                "Open Settings",
                true,
                Some("CmdOrCtrl+,"),
            )?,
            &MenuItem::with_id(
                app,
                "show-sessions",
                "Terminal Workspace",
                true,
                Some("CmdOrCtrl+0"),
            )?,
            &MenuItem::with_id(app, "show-history", "Open History", true, None::<&str>)?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, "find", "Find", true, Some("CmdOrCtrl+F"))?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, "split-right", "Split Right", true, Some("CmdOrCtrl+D"))?,
            &MenuItem::with_id(
                app,
                "split-down",
                "Split Down",
                true,
                Some("CmdOrCtrl+Shift+D"),
            )?,
        ],
    )?;

    // --- Window menu (includes tab switching: Cmd+1–9) ---
    let window_menu = Submenu::with_items(
        app,
        "Window",
        true,
        &[
            &PredefinedMenuItem::minimize(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, "tab-1", "Select Tab 1", true, Some("CmdOrCtrl+1"))?,
            &MenuItem::with_id(app, "tab-2", "Select Tab 2", true, Some("CmdOrCtrl+2"))?,
            &MenuItem::with_id(app, "tab-3", "Select Tab 3", true, Some("CmdOrCtrl+3"))?,
            &MenuItem::with_id(app, "tab-4", "Select Tab 4", true, Some("CmdOrCtrl+4"))?,
            &MenuItem::with_id(app, "tab-5", "Select Tab 5", true, Some("CmdOrCtrl+5"))?,
            &MenuItem::with_id(app, "tab-6", "Select Tab 6", true, Some("CmdOrCtrl+6"))?,
            &MenuItem::with_id(app, "tab-7", "Select Tab 7", true, Some("CmdOrCtrl+7"))?,
            &MenuItem::with_id(app, "tab-8", "Select Tab 8", true, Some("CmdOrCtrl+8"))?,
            &MenuItem::with_id(app, "tab-9", "Select Tab 9", true, Some("CmdOrCtrl+9"))?,
        ],
    )?;

    // --- Help menu ---
    let help_menu = Submenu::with_items(
        app,
        "Help",
        true,
        &[&MenuItem::with_id(
            app,
            "kartix-help",
            "Kartix Help",
            true,
            None::<&str>,
        )?],
    )?;

    Menu::with_items(
        app,
        &[
            &app_menu,
            &file_menu,
            &edit_menu,
            &view_menu,
            &window_menu,
            &help_menu,
        ],
    )
}
