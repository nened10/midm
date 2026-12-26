pub mod db;
pub mod engine;
pub mod error;
pub mod hls;
pub mod http;
pub mod models;
pub mod queue;
pub mod throttle;

use std::sync::Arc;

use tauri::{AppHandle, Emitter, Manager, State};

use crate::db::Database;
use crate::error::MidmError;
use crate::models::{
    DownloadItem, EnqueueRequest, ProbeResult, ProgressEvent, ProxyTestResult, Settings,
};
use crate::queue::QueueManager;

const EVENT_PROGRESS: &str = "download-progress";

struct AppState {
    queue: QueueManager,
}

#[tauri::command]
async fn probe_url(state: State<'_, AppState>, url: String) -> Result<ProbeResult, MidmError> {
    state.queue.probe(&url).await
}

#[tauri::command]
fn enqueue_download(
    state: State<'_, AppState>,
    req: EnqueueRequest,
) -> Result<DownloadItem, MidmError> {
    state.queue.enqueue(req)
}

#[tauri::command]
fn pause_download(state: State<'_, AppState>, id: String) -> Result<DownloadItem, MidmError> {
    state.queue.pause(&id)
}

#[tauri::command]
fn resume_download(state: State<'_, AppState>, id: String) -> Result<DownloadItem, MidmError> {
    state.queue.resume(&id)
}

#[tauri::command]
fn retry_download(state: State<'_, AppState>, id: String) -> Result<DownloadItem, MidmError> {
    state.queue.retry(&id)
}

#[tauri::command]
async fn cancel_download(
    state: State<'_, AppState>,
    id: String,
) -> Result<DownloadItem, MidmError> {
    state.queue.cancel(&id).await
}

#[tauri::command]
fn list_downloads(state: State<'_, AppState>) -> Result<Vec<DownloadItem>, MidmError> {
    state.queue.list_all()
}

#[tauri::command]
fn list_history(
    state: State<'_, AppState>,
    query: Option<String>,
) -> Result<Vec<DownloadItem>, MidmError> {
    state.queue.list_history(query.as_deref())
}

#[tauri::command]
fn clear_history(state: State<'_, AppState>) -> Result<usize, MidmError> {
    state.queue.clear_history()
}

#[tauri::command]
fn delete_download(state: State<'_, AppState>, id: String) -> Result<(), MidmError> {
    state.queue.remove_item(&id)
}

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> Settings {
    state.queue.settings()
}

#[tauri::command]
fn save_settings(state: State<'_, AppState>, settings: Settings) -> Result<Settings, MidmError> {
    state.queue.update_settings(settings)
}

#[tauri::command]
async fn test_proxy(proxy_url: String) -> Result<ProxyTestResult, MidmError> {
    http::test_proxy(&proxy_url).await
}

#[tauri::command]
fn ffmpeg_available() -> bool {
    hls::find_ffmpeg_path().is_some()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let app_data_dir = app
                .path()
                .app_data_dir()
                .expect("app data dir unavailable");
            let db_path = app_data_dir.join("midm.db");
            let db = Database::open(&db_path).expect("failed to open sqlite db");

            let default_download_dir = app
                .path()
                .download_dir()
                .unwrap_or_else(|_| app_data_dir.join("downloads"))
                .join("midm")
                .to_string_lossy()
                .to_string();

            let handle: AppHandle = app.handle().clone();
            let emit = Arc::new(move |evt: ProgressEvent| {
                let _ = handle.emit(EVENT_PROGRESS, evt);
            });

            let queue = tauri::async_runtime::block_on(async move {
                QueueManager::new(db, default_download_dir, emit)
            })
            .expect("failed to initialize queue manager");
            app.manage(AppState { queue });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            probe_url,
            enqueue_download,
            pause_download,
            resume_download,
            retry_download,
            cancel_download,
            list_downloads,
            list_history,
            clear_history,
            delete_download,
            get_settings,
            save_settings,
            test_proxy,
            ffmpeg_available,
        ])
        .run(tauri::generate_context!())
        .expect("error while running midm");
}
