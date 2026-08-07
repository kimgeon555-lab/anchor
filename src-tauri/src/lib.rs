mod commands;
pub mod cli;
mod compare;
mod config;
pub mod context;
pub mod db;
pub mod mcp;
mod git;
pub mod lanes;
pub mod proc;
pub mod project;
mod sessions;
pub mod state;
pub mod testing;
mod watcher;

use state::AppState;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let dir = app
                .path()
                .app_config_dir()
                .unwrap_or_else(|_| std::path::PathBuf::from("."));
            std::fs::create_dir_all(&dir).ok();
            app.manage(std::sync::Arc::new(AppState::new(dir)));
            commands::restart_watcher(app.handle());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            #[cfg(debug_assertions)]
            commands::seed_mock_data,
            #[cfg(debug_assertions)]
            commands::clear_all_data,
            commands::get_config,
            commands::get_project_info,
            commands::set_project_path,
            commands::update_config,
            commands::get_sync_status,
            commands::get_files,
            commands::get_edits_for_file,
            commands::get_edit_detail,
            commands::get_tasks,
            commands::get_attempts_for_task,
            commands::get_attempt_detail,
            commands::get_test_run,
            commands::sync_git_history,
            commands::discover_session_logs,
            commands::ingest_session_logs,
            commands::detect_test_command,
            commands::run_tests_for_branch,
            commands::cancel_test_run,
            commands::list_test_jobs,
            commands::search_prompts,
            commands::search_diffs,
            commands::group_attempts,
            commands::set_attempt_task,
            commands::merge_attempt,
            commands::build_context_block,
            commands::preview_context_write,
            commands::apply_context_write,
            commands::get_tool_calls,
            commands::get_mcp_info,
            commands::set_agent_tools_disabled,
            commands::get_setup_state,
            commands::complete_setup,
            commands::newest_complete_task,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Anchor");
}
