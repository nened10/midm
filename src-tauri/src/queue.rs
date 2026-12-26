use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::Utc;
use tokio::fs;
use tokio::sync::{watch, Notify};
use uuid::Uuid;

use crate::db::Database;
use crate::engine::{self, ControlState, EngineContext};
use crate::error::MidmError;
use crate::http;
use crate::models::{
    DownloadItem, DownloadKind, DownloadStatus, EnqueueRequest, ProbeResult, ProgressEvent,
    Settings,
};
use crate::throttle::RateLimiter;

pub type EventCallback = Arc<dyn Fn(ProgressEvent) + Send + Sync>;

struct Inner {
    settings: Settings,
    controllers: HashMap<String, watch::Sender<ControlState>>,
    active_count: usize,
}

#[derive(Clone)]
pub struct QueueManager {
    db: Database,
    inner: Arc<Mutex<Inner>>,
    limiter: RateLimiter,
    wake: Arc<Notify>,
    emit: EventCallback,
    rt: tokio::runtime::Handle,
}

impl QueueManager {
    pub fn new(db: Database, default_download_dir: String, emit: EventCallback) -> Result<Self, MidmError> {
        let rt = tokio::runtime::Handle::current();
        db.recover_interrupted()?;
        let settings = db.load_settings(default_download_dir)?;
        let limiter = RateLimiter::new(settings.speed_limit_kbps);

        let manager = Self {
            db,
            inner: Arc::new(Mutex::new(Inner {
                settings,
                controllers: HashMap::new(),
                active_count: 0,
            })),
            limiter,
            wake: Arc::new(Notify::new()),
            emit,
            rt,
        };

        manager.spawn_scheduler();
        manager.spawn_network_watcher();
        Ok(manager)
    }

    pub fn settings(&self) -> Settings {
        self.inner.lock().expect("queue mutex poisoned").settings.clone()
    }

    pub fn update_settings(&self, mut next: Settings) -> Result<Settings, MidmError> {
        next.max_concurrent = next.max_concurrent.clamp(1, 3);
        next.max_retries = next.max_retries.clamp(1, 15);
        next.proxy_url = next.proxy_url.trim().to_string();
        if !matches!(next.theme.as_str(), "system" | "light" | "dark") {
            next.theme = "system".to_string();
        }
        self.db.save_settings(&next)?;
        self.limiter.set_limit_kbps(next.speed_limit_kbps);
        {
            let mut inner = self.inner.lock().expect("queue mutex poisoned");
            inner.settings = next.clone();
        }
        self.wake.notify_one();
        Ok(next)
    }

    pub async fn probe(&self, url: &str) -> Result<ProbeResult, MidmError> {
        let proxy = self.proxy_opt();
        let client = http::build_client(proxy.as_deref())?;
        engine::probe_url(&client, url).await
    }

    pub fn enqueue(&self, req: EnqueueRequest) -> Result<DownloadItem, MidmError> {
        let settings = self.settings();
        let download_dir = PathBuf::from(&settings.download_dir);
        std::fs::create_dir_all(&download_dir)?;

        let target_url = req
            .variant_url
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&req.url)
            .to_string();

        let _ = http::validate_video_url(&target_url)?;

        let default_name = match req.kind {
            DownloadKind::Hls => http::extract_filename(&req.url, None, Some("mp4")),
            DownloadKind::Direct => http::extract_filename(&target_url, None, None),
        };
        let filename = req
            .filename
            .as_deref()
            .map(http::sanitize_filename)
            .filter(|s| !s.is_empty())
            .unwrap_or(default_name);

        let save_path = http::unique_save_path(&download_dir, &filename);
        let id = Uuid::new_v4().to_string();
        let temp_path = match req.kind {
            DownloadKind::Direct => save_path.with_extension(format!(
                "{}.part",
                save_path
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("bin")
            )),
            DownloadKind::Hls => download_dir.join(".midm-tmp").join(&id),
        };

        let now = Utc::now().to_rfc3339();
        let final_filename = save_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(&filename)
            .to_string();
        let title = req
            .title
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| final_filename.clone());

        let item = DownloadItem {
            id,
            url: target_url,
            title,
            filename: final_filename,
            save_path: save_path.to_string_lossy().to_string(),
            temp_path: temp_path.to_string_lossy().to_string(),
            kind: req.kind,
            status: DownloadStatus::Queued,
            downloaded_bytes: 0,
            total_bytes: None,
            accept_ranges: false,
            etag: None,
            last_modified: None,
            hls_total_segments: 0,
            hls_done_segments: 0,
            hls_variant_label: req.variant_label,
            hls_audio_url: req.audio_url,
            hls_subtitles_json: if req.subtitles.is_empty() {
                None
            } else {
                serde_json::to_string(&req.subtitles).ok()
            },
            error_message: None,
            retry_count: 0,
            speed_bps: 0,
            created_at: now.clone(),
            updated_at: now,
            completed_at: None,
        };

        self.db.insert_download(&item)?;
        self.emit_item(&item, None);
        self.wake.notify_one();
        Ok(item)
    }

    pub fn pause(&self, id: &str) -> Result<DownloadItem, MidmError> {
        let mut item = self
            .db
            .get_download(id)?
            .ok_or_else(|| MidmError::NotFound(id.to_string()))?;

        let tx_opt = self
            .inner
            .lock()
            .expect("queue mutex poisoned")
            .controllers
            .get(id)
            .cloned();

        if let Some(tx) = tx_opt {
            let _ = tx.send(ControlState::Pause);
        }

        item.status = DownloadStatus::Paused;
        item.speed_bps = 0;
        item.updated_at = Utc::now().to_rfc3339();
        self.db.update_download(&item)?;
        self.emit_item(&item, None);
        Ok(item)
    }

    pub fn resume(&self, id: &str) -> Result<DownloadItem, MidmError> {
        let mut item = self
            .db
            .get_download(id)?
            .ok_or_else(|| MidmError::NotFound(id.to_string()))?;

        if matches!(
            item.status,
            DownloadStatus::Completed | DownloadStatus::Cancelled
        ) {
            return Ok(item);
        }

        item.status = DownloadStatus::Queued;
        item.error_message = None;
        item.retry_count = 0;
        item.updated_at = Utc::now().to_rfc3339();
        self.db.update_download(&item)?;
        self.emit_item(&item, None);
        self.wake.notify_one();
        Ok(item)
    }

    pub fn retry(&self, id: &str) -> Result<DownloadItem, MidmError> {
        self.resume(id)
    }

    pub async fn cancel(&self, id: &str) -> Result<DownloadItem, MidmError> {
        let mut item = self
            .db
            .get_download(id)?
            .ok_or_else(|| MidmError::NotFound(id.to_string()))?;

        let tx_opt = self
            .inner
            .lock()
            .expect("queue mutex poisoned")
            .controllers
            .get(id)
            .cloned();

        if let Some(tx) = tx_opt {
            let _ = tx.send(ControlState::Cancel);
        } else {
            let temp = PathBuf::from(&item.temp_path);
            if item.kind == DownloadKind::Direct {
                let _ = fs::remove_file(&temp).await;
            } else {
                let _ = fs::remove_dir_all(&temp).await;
            }
        }

        item.status = DownloadStatus::Cancelled;
        item.speed_bps = 0;
        item.updated_at = Utc::now().to_rfc3339();
        self.db.update_download(&item)?;
        self.emit_item(&item, None);
        Ok(item)
    }

    pub fn list_all(&self) -> Result<Vec<DownloadItem>, MidmError> {
        self.db.list_downloads()
    }

    pub fn list_history(&self, query: Option<&str>) -> Result<Vec<DownloadItem>, MidmError> {
        self.db.list_history(query)
    }

    pub fn clear_history(&self) -> Result<usize, MidmError> {
        self.db.clear_history()
    }

    pub fn remove_item(&self, id: &str) -> Result<(), MidmError> {
        self.db.delete_download(id)
    }

    fn proxy_opt(&self) -> Option<String> {
        let s = self.settings().proxy_url;
        if s.trim().is_empty() {
            None
        } else {
            Some(s)
        }
    }

    fn emit_item(&self, item: &DownloadItem, eta_seconds: Option<u64>) {
        (self.emit)(ProgressEvent {
            item: item.clone(),
            eta_seconds,
        });
    }

    fn spawn_scheduler(&self) {
        let mgr = self.clone();
        self.rt.spawn(async move {
            loop {
                mgr.schedule_available().await;
                mgr.wake.notified().await;
            }
        });
    }

    async fn schedule_available(&self) {
        let (max_concurrent, active_count) = {
            let inner = self.inner.lock().expect("queue mutex poisoned");
            (inner.settings.max_concurrent.clamp(1, 3) as usize, inner.active_count)
        };

        if active_count >= max_concurrent {
            return;
        }

        let slots = max_concurrent - active_count;
        let Ok(items) = self.db.list_downloads() else {
            return;
        };

        // En eski kuyruk öğesini önce başlat
        let queued: Vec<DownloadItem> = items
            .into_iter()
            .rev()
            .filter(|i| i.status == DownloadStatus::Queued)
            .take(slots)
            .collect();

        for item in queued {
            self.start_job(item);
        }
    }

    fn start_job(&self, mut item: DownloadItem) {
        let (tx, rx) = watch::channel(ControlState::Running);
        let id = item.id.clone();

        {
            let mut inner = self.inner.lock().expect("queue mutex poisoned");
            if inner.controllers.contains_key(&id) {
                return;
            }
            inner.controllers.insert(id.clone(), tx);
            inner.active_count += 1;
        }

        item.status = DownloadStatus::Downloading;
        item.error_message = None;
        item.updated_at = Utc::now().to_rfc3339();
        let _ = self.db.update_download(&item);
        self.emit_item(&item, None);

        let mgr = self.clone();
        let settings = self.settings();

        self.rt.spawn(async move {
            let proxy = if settings.proxy_url.trim().is_empty() {
                None
            } else {
                Some(settings.proxy_url.as_str())
            };

            let result = match http::build_client(proxy) {
                Ok(client) => {
                    let ctx = EngineContext {
                        client,
                        limiter: mgr.limiter.clone(),
                        max_retries: settings.max_retries,
                        control_rx: rx,
                    };

                    let mut last_db_write = std::time::Instant::now();
                    let db = mgr.db.clone();
                    let emit = mgr.emit.clone();
                    let mut progress_cb = |curr: &DownloadItem, eta: Option<u64>| {
                        if last_db_write.elapsed() >= Duration::from_millis(500) {
                            let mut to_save = curr.clone();
                            to_save.updated_at = Utc::now().to_rfc3339();
                            let _ = db.update_download(&to_save);
                            last_db_write = std::time::Instant::now();
                        }
                        emit(ProgressEvent {
                            item: curr.clone(),
                            eta_seconds: eta,
                        });
                    };

                    match item.kind {
                        DownloadKind::Direct => {
                            engine::run_direct_download(&mut item, &ctx, &mut progress_cb).await
                        }
                        DownloadKind::Hls => {
                            engine::run_hls_download(&mut item, &ctx, &mut progress_cb).await
                        }
                    }
                }
                Err(e) => Err(e),
            };

            item.speed_bps = 0;
            item.updated_at = Utc::now().to_rfc3339();

            match result {
                Ok(()) => {
                    item.status = DownloadStatus::Completed;
                    item.completed_at = Some(Utc::now().to_rfc3339());
                    item.error_message = None;
                }
                Err(MidmError::Paused) => {
                    // Kullanıcı duraklattıktan hemen sonra yeniden devam ettirdiyse 'queued' durumunu ezme
                    if let Ok(Some(curr)) = mgr.db.get_download(&id) {
                        if curr.status == DownloadStatus::Queued {
                            item.status = DownloadStatus::Queued;
                        } else {
                            item.status = DownloadStatus::Paused;
                        }
                    } else {
                        item.status = DownloadStatus::Paused;
                    }
                }
                Err(MidmError::Cancelled) => {
                    item.status = DownloadStatus::Cancelled;
                    let temp = PathBuf::from(&item.temp_path);
                    if item.kind == DownloadKind::Direct {
                        let _ = fs::remove_file(&temp).await;
                    } else {
                        let _ = fs::remove_dir_all(&temp).await;
                    }
                }
                Err(err) if err.is_network_error() => {
                    item.status = DownloadStatus::WaitingNetwork;
                    item.error_message = Some("Bağlantı bekleniyor — internet geldiğinde devam edecek.".to_string());
                }
                Err(err) => {
                    item.status = DownloadStatus::Failed;
                    item.error_message = Some(err.to_string());
                }
            }

            let _ = mgr.db.update_download(&item);
            mgr.emit_item(&item, None);

            {
                let mut inner = mgr.inner.lock().expect("queue mutex poisoned");
                inner.controllers.remove(&id);
                inner.active_count = inner.active_count.saturating_sub(1);
            }
            mgr.wake.notify_one();
        });
    }

    fn spawn_network_watcher(&self) {
        let mgr = self.clone();
        self.rt.spawn(async move {
            let mut delay = Duration::from_secs(2);
            loop {
                tokio::time::sleep(delay).await;
                let waiting: Vec<DownloadItem> = mgr
                    .db
                    .list_downloads()
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|i| i.status == DownloadStatus::WaitingNetwork)
                    .collect();

                if waiting.is_empty() {
                    delay = Duration::from_secs(2);
                    continue;
                }

                let proxy = mgr.proxy_opt();
                let mut any_recovered = false;

                for mut item in waiting {
                    if http::check_connectivity(&item.url, proxy.as_deref()).await {
                        item.status = DownloadStatus::Queued;
                        item.error_message = None;
                        item.updated_at = Utc::now().to_rfc3339();
                        let _ = mgr.db.update_download(&item);
                        mgr.emit_item(&item, None);
                        any_recovered = true;
                    }
                }

                if any_recovered {
                    delay = Duration::from_secs(2);
                    mgr.wake.notify_one();
                } else {
                    delay = (delay * 2).min(Duration::from_secs(12));
                }
            }
        });
    }
}
