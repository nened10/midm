use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DownloadKind {
    Direct,
    Hls,
}

impl DownloadKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            DownloadKind::Direct => "direct",
            DownloadKind::Hls => "hls",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s {
            "hls" => DownloadKind::Hls,
            _ => DownloadKind::Direct,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DownloadStatus {
    Queued,
    Downloading,
    Merging,
    Paused,
    WaitingNetwork,
    Completed,
    Failed,
    Cancelled,
}

impl DownloadStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            DownloadStatus::Queued => "queued",
            DownloadStatus::Downloading => "downloading",
            DownloadStatus::Merging => "merging",
            DownloadStatus::Paused => "paused",
            DownloadStatus::WaitingNetwork => "waiting_network",
            DownloadStatus::Completed => "completed",
            DownloadStatus::Failed => "failed",
            DownloadStatus::Cancelled => "cancelled",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s {
            "queued" => DownloadStatus::Queued,
            "downloading" => DownloadStatus::Downloading,
            "merging" => DownloadStatus::Merging,
            "paused" => DownloadStatus::Paused,
            "waiting_network" => DownloadStatus::WaitingNetwork,
            "completed" => DownloadStatus::Completed,
            "failed" => DownloadStatus::Failed,
            "cancelled" => DownloadStatus::Cancelled,
            _ => DownloadStatus::Paused,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadItem {
    pub id: String,
    pub url: String,
    pub title: String,
    pub filename: String,
    pub save_path: String,
    pub temp_path: String,
    pub kind: DownloadKind,
    pub status: DownloadStatus,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub accept_ranges: bool,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub hls_total_segments: u32,
    pub hls_done_segments: u32,
    pub hls_variant_label: Option<String>,
    pub hls_audio_url: Option<String>,
    pub hls_subtitles_json: Option<String>,
    pub error_message: Option<String>,
    pub retry_count: u32,
    pub speed_bps: u64,
    pub created_at: String,
    pub updated_at: String,
    pub completed_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HlsVariant {
    pub url: String,
    pub label: String,
    pub resolution: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub bandwidth: u64,
    pub codecs: Option<String>,
    pub audio_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HlsTrack {
    pub url: String,
    pub label: String,
    pub language: Option<String>,
    pub group_id: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbeResult {
    pub url: String,
    pub title: String,
    pub filename: String,
    pub kind: DownloadKind,
    pub total_bytes: Option<u64>,
    pub accept_ranges: bool,
    pub content_type: Option<String>,
    pub is_drm: bool,
    pub drm_reason: Option<String>,
    pub variants: Vec<HlsVariant>,
    pub audio_tracks: Vec<HlsTrack>,
    pub subtitle_tracks: Vec<HlsTrack>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub download_dir: String,
    pub max_concurrent: u32,
    pub speed_limit_kbps: u64,
    pub proxy_url: String,
    pub theme: String,
    pub max_retries: u32,
}

impl Settings {
    pub fn default_with_dir(download_dir: String) -> Self {
        Self {
            download_dir,
            max_concurrent: 1,
            speed_limit_kbps: 0,
            proxy_url: String::new(),
            theme: "system".to_string(),
            max_retries: 5,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnqueueRequest {
    pub url: String,
    pub title: Option<String>,
    pub filename: Option<String>,
    pub kind: DownloadKind,
    pub variant_url: Option<String>,
    pub variant_label: Option<String>,
    pub audio_url: Option<String>,
    #[serde(default)]
    pub subtitles: Vec<HlsTrack>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProxyTestResult {
    pub ok: bool,
    pub latency_ms: u64,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgressEvent {
    pub item: DownloadItem,
    pub eta_seconds: Option<u64>,
}
