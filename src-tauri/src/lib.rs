pub mod accounts;
pub mod agent;
mod canvas_attach;
mod chat_commands;
pub mod chats;
mod checks;
mod commands;
mod costs;
pub mod files;
pub mod formats;
mod free;
mod git;
mod integrations;
mod lsp;
mod night;
mod repo;
mod review_commands;
mod rules;
mod search;
pub mod settings;
mod space;
mod vault;
mod process;
mod store;
pub mod studio;
mod terminal;
pub mod tools;
mod update;
mod watcher;
mod windows;
mod workspace;
pub mod yeet;

use agent::runtime::Runtime;
use chats::Chats;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::Manager;

pub fn run_hook(args: &[String]) -> i32 {
    match args.get(2).map(String::as_str) {
        Some("place-lock") => agent::placelock::run(args),
        _ => {
            eprintln!("Unknown hook");
            1
        }
    }
}

pub fn run_mcp(args: &[String]) -> i32 {
    match args.get(2) {
        Some(dir) => tools::mcp::run(dir),
        None => {
            eprintln!("--fluw-mcp needs the chat folder");
            2
        }
    }
}

pub(crate) fn shutdown(app: &tauri::AppHandle) {
    app.state::<Arc<night::Night>>().stop();
    app.state::<Runtime>().close_all();
    app.state::<terminal::Terminals>().close_all();
    app.state::<lsp::Lsps>().close_all();
    app.state::<agent::inline::Inlines>().close_all();
    app.state::<studio::Studios>().close_all();
    app.state::<Arc<yeet::runtime::Yeets>>().close_all();
    app.state::<Arc<free::Free>>().stop();
}

pub fn run() {
    let context = tauri::generate_context!();
    let fallback = dirs::data_dir().unwrap_or_else(std::env::temp_dir).join(store::folder(&context.config().identifier));
    let exe_dir = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_default();
    let root = store::locate(std::env::var_os("FLUW_DATA_DIR").map(PathBuf::from), &exe_dir, fallback);
    let data = store::DataDir::open(root).expect("Fluw can't create its data folder");
    let homes = accounts::Homes::detect().unwrap_or_else(|_| accounts::Homes::new(std::env::temp_dir(), std::env::temp_dir().join(".codex")));
    workspace::allow_external(rules::external_files(&homes));
    let accounts = Arc::new(accounts::Accounts::new(data.path(""), homes));
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            if let Err(e) = windows::open_initial(app, &argv) {
                eprintln!("Fluw couldn't open the request: {e}");
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(Arc::new(Chats::new(data.path("chats"))))
        .manage(Arc::new(night::Night::new(data.path(""))))
        .manage(data)
        .manage(accounts)
        .manage(watcher::Watchers::default())
        .manage(windows::Resting::default())
        .manage(terminal::Terminals::default())
        .manage(lsp::Lsps::default())
        .manage(agent::inline::Inlines::default())
        .manage(studio::Studios::default())
        .manage(Arc::new(yeet::runtime::Yeets::default()))
        .manage(update::Pending::default())
        .invoke_handler(tauri::generate_handler![
            commands::recent_list,
            windows::window_focus,
            formats::board_read,
            formats::board_write,
            formats::board_text,
            formats::canvas_text,
            formats::canvas_read,
            formats::canvas_write,
            canvas_attach::canvas_attach,
            commands::project_open,
            commands::layout_get,
            commands::layout_set,
            settings::settings_get,
            settings::settings_set,
            settings::git_installed,
            settings::git_identity_get,
            settings::git_identity_set,
            settings::gh_status,
            settings::shells_list,
            free::free_status,
            free::free_wake,
            free::free_restart,
            free::free_providers,
            free::free_keys,
            free::free_models,
            free::free_key_add,
            free::free_key_remove,
            accounts::clis_status,
            accounts::accounts_list,
            accounts::account_add,
            accounts::account_login,
            accounts::account_mcp_login,
            accounts::account_mcp_signed_in,
            accounts::account_rename,
            accounts::account_remove,
            accounts::accounts_reorder,
            accounts::usage_read,
            costs::cost_days,
            night::night_list,
            night::night_add,
            night::night_remove,
            night::night_send_now,
            night::night_report,
            night::night_clear,
            integrations::roblox_mcp_status,
            integrations::roblox_mcp_install,
            rules::rules_list,
            rules::rules_mirror,
            rules::rules_sync,
            integrations::mcp_list,
            integrations::mcp_test,
            integrations::mcp_set_on,
            integrations::mcp_preview,
            integrations::mcp_add,
            integrations::mcp_remove,
            integrations::mcp_copy,
            chat_commands::chat_list,
            chat_commands::chat_create,
            chat_commands::chat_rename,
            chat_commands::chat_delete,
            chat_commands::chat_transcript,
            chat_commands::chat_send,
            chat_commands::chat_reply,
            tools::present::present_file,
            tools::present::present_reply,
            chat_commands::chat_stop,
            chat_commands::chat_warm,
            chat_commands::chat_set,
            chat_commands::chat_seen,
            chat_commands::chat_mark_long,
            chat_commands::chat_set_auto,
            agent::auto::auto_rules,
            agent::auto::auto_rules_create,
            agent::role::role_list,
            chat_commands::chat_remote,
            chat_commands::chat_unlock_studio,
            chat_commands::chat_set_operator,
            chat_commands::codex_models,
            chat_commands::chat_catalog,
            chat_commands::attachment_add,
            chat_commands::project_files,
            chat_commands::open_path,
            chat_commands::open_url,
            chat_commands::fs_list_dir,
            chat_commands::fs_read_text,
            chat_commands::fs_write_text,
            files::project_writable,
            files::fs_save_as,
            chat_commands::fs_read_bytes,
            chat_commands::fs_write_bytes,
            chat_commands::fs_create_file,
            chat_commands::fs_create_dir,
            chat_commands::fs_rename,
            chat_commands::fs_trash,
            chat_commands::fs_reveal,
            chat_commands::fs_list_files,
            chat_commands::search_text,
            repo::repo_status,
            repo::repo_stage,
            repo::repo_unstage,
            repo::repo_discard,
            repo::repo_resolve,
            repo::repo_commit,
            repo::repo_diff,
            repo::repo_branches,
            repo::repo_switch,
            repo::repo_create_branch,
            repo::repo_pull,
            repo::repo_push,
            repo::repo_sync,
            repo::repo_continue,
            repo::repo_abort,
            repo::repo_log,
            repo::repo_commit_files,
            repo::repo_commit_diff,
            repo::repo_publish,
            repo::repo_clone,
            review_commands::git_ready,
            review_commands::git_init,
            review_commands::review_changes,
            review_commands::review_file,
            review_commands::review_discard,
            review_commands::review_checks,
            review_commands::review_commit,
            review_commands::chat_restore,
            review_commands::chat_touched_by_others,
            review_commands::review_point_time,
            terminal::term_open,
            terminal::term_write,
            terminal::term_resize,
            terminal::term_close,
            lsp::lsp_start,
            lsp::lsp_send,
            lsp::lsp_stop,
            agent::inline::inline_edit,
            agent::inline::inline_stop,
            studio::studio_running,
            studio::studio_place,
            studio::studio_places,
            studio::studio_link,
            studio::output::studio_output,
            studio::play::studio_mode,
            studio::play::studio_play,
            studio::play::studio_sources,
            studio::play::studio_mark,
            studio::play::studio_others,
            yeet::yeet_status,
            yeet::yeet_start,
            yeet::yeet_stop,
            yeet::yeet_sync,
            yeet::yeet_pair,
            yeet::yeet_plugin,
            yeet::yeet_plugin_installed,
            yeet::yeet_plugin_install,
            yeet::yeet_has_project,
            yeet::yeet_log,
            yeet::yeet_take_over,
            yeet::yeet_create,
            space::space_info,
            space::space_create,
            space::space_list,
            space::space_new,
            space::space_rename,
            space::space_trash,
            space::space_move,
            space::space_new_at,
            space::index::space_index,
            space::index::space_search,
            update::update_check,
            update::update_install
        ])
        .setup(|app| {
            let sink = Arc::new(chat_commands::TauriSink { app: app.handle().clone() });
            let chats = app.state::<Arc<Chats>>().inner().clone();
            let catalog_dir = app.state::<store::DataDir>().path("catalog");
            let chats_dir = app.state::<store::DataDir>().path("chats");
            app.asset_protocol_scope().allow_directory(&chats_dir, true).map_err(|e| e.to_string())?;
            app.manage(Runtime::new(chats, sink, catalog_dir));
            let free = free::make(&app.state::<store::DataDir>(), app.handle().clone());
            app.manage(free.clone());
            free::start_app(&free);
            let accounts = app.state::<Arc<accounts::Accounts>>().inner().clone();
            let router = free.clone();
            app.state::<Runtime>().attach_free(Arc::new(move || {
                free::launch_ctx(&router, || accounts.prepare_free())
            }));
            let router = free.clone();
            app.state::<Runtime>().attach_secrets(Arc::new(move || router.secrets()));
            let router = free.clone();
            app.state::<Runtime>().attach_free_names(Arc::new(move |id| router.models().ok()?.into_iter().find(|m| m.id == id).map(|m| m.name)));
            let settings_file = settings::path(&app.state::<store::DataDir>());
            app.state::<Runtime>().attach_accounts(app.state::<Arc<accounts::Accounts>>().inner().clone(), Arc::new(move || settings::load(&settings_file)));
            app.state::<Arc<accounts::Accounts>>().attach(app.handle().clone());
            let sleeper = app.state::<Runtime>().inner().clone();
            let router = free.clone();
            let handle = app.handle().clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(agent::runtime::IDLE_CHECK);
                sleeper.sleep_idle(agent::runtime::SLEEP_AFTER);
                handle.state::<studio::Studios>().close_idle(agent::runtime::SLEEP_AFTER);
                handle.state::<windows::Resting>().rest_idle(&handle);
                // AVISO: sem checar busy() o router morre no meio de um turno longo de um chat free.
                if sleeper.busy() == 0 {
                    router.sleep_idle(agent::runtime::SLEEP_AFTER);
                }
            });
            let watched = app.state::<Arc<accounts::Accounts>>().inner().clone();
            std::thread::spawn(move || loop {
                watched.refresh_all(false);
                std::thread::sleep(accounts::usage::WATCH_EVERY);
            });
            let host = Arc::new(tools::AppHost { runtime: app.state::<Runtime>().inner().clone(), app: app.handle().clone() });
            if let Err(e) = tools::start(host) {
                eprintln!("Fluw couldn't start the agent tools: {e}");
            }
            night::start(app.handle().clone());
            let args: Vec<String> = std::env::args().collect();
            windows::open_initial(app.handle(), &args).map_err(Into::into)
        })
        .build(context)
        .expect("Fluw failed to start");
    app.run(|app, event| {
        if let tauri::RunEvent::Exit = event {
            shutdown(app);
            return;
        }
        if let tauri::RunEvent::WindowEvent { label, event: tauri::WindowEvent::Destroyed, .. } = event {
            if !label.starts_with("p-") {
                return;
            }
            app.state::<Runtime>().close_label(&label);
            app.state::<watcher::Watchers>().stop(&label);
            app.state::<terminal::Terminals>().close_label(&label);
            app.state::<lsp::Lsps>().close_label(&label);
            app.state::<agent::inline::Inlines>().close_label(&label);
            app.state::<studio::Studios>().close_label(&label);
            app.state::<Arc<yeet::runtime::Yeets>>().close_label(&label);
            let windows = app.webview_windows();
            if !windows.keys().any(|l| l.starts_with("p-") || l == windows::HOME) {
                if let Err(e) = windows::open_home(app) {
                    eprintln!("Fluw couldn't open the home window: {e}");
                }
            }
        }
    });
}
