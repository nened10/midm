use std::path::Path;
use std::sync::{Arc, Mutex};

use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};

use crate::error::MidmError;
use crate::models::{DownloadItem, DownloadKind, DownloadStatus, Settings};

#[derive(Clone)]
pub struct Database {
    conn: Arc<Mutex<Connection>>,
}

impl Database {
    pub fn open(path: &Path) -> Result<Self, MidmError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        db.init_schema()?;
        Ok(db)
    }

    pub fn open_in_memory() -> Result<Self, MidmError> {
        let conn = Connection::open_in_memory()?;
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        db.init_schema()?;
        Ok(db)
    }

    fn init_schema(&self) -> Result<(), MidmError> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS downloads (
                id TEXT PRIMARY KEY,
                url TEXT NOT NULL,
                title TEXT NOT NULL,
                filename TEXT NOT NULL,
                save_path TEXT NOT NULL,
                temp_path TEXT NOT NULL,
                kind TEXT NOT NULL,
                status TEXT NOT NULL,
                downloaded_bytes INTEGER NOT NULL DEFAULT 0,
                total_bytes INTEGER,
                accept_ranges INTEGER NOT NULL DEFAULT 0,
                etag TEXT,
                last_modified TEXT,
                hls_total_segments INTEGER NOT NULL DEFAULT 0,
                hls_done_segments INTEGER NOT NULL DEFAULT 0,
                hls_variant_label TEXT,
                hls_audio_url TEXT,
                hls_subtitles_json TEXT,
                error_message TEXT,
                retry_count INTEGER NOT NULL DEFAULT 0,
                speed_bps INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                completed_at TEXT
            );

            CREATE INDEX IF NOT EXISTS idx_downloads_status ON downloads(status);
            CREATE INDEX IF NOT EXISTS idx_downloads_created ON downloads(created_at DESC);

            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            ",
        )?;
        // Eski veritabanları için güvenli sütun geçişi
        let _ = conn.execute("ALTER TABLE downloads ADD COLUMN hls_subtitles_json TEXT", []);
        Ok(())
    }

    pub fn recover_interrupted(&self) -> Result<(), MidmError> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "UPDATE downloads
             SET status = 'paused', speed_bps = 0, updated_at = ?1
             WHERE status IN ('downloading', 'merging')",
            params![now],
        )?;
        // Eski veritabanları için güvenli sütun geçişi
        let _ = conn.execute("ALTER TABLE downloads ADD COLUMN hls_subtitles_json TEXT", []);
        Ok(())
    }

    pub fn insert_download(&self, item: &DownloadItem) -> Result<(), MidmError> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.execute(
            "INSERT INTO downloads (
                id, url, title, filename, save_path, temp_path, kind, status,
                downloaded_bytes, total_bytes, accept_ranges, etag, last_modified,
                hls_total_segments, hls_done_segments, hls_variant_label, hls_audio_url, hls_subtitles_json,
                error_message, retry_count, speed_bps, created_at, updated_at, completed_at
            ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8,
                ?9, ?10, ?11, ?12, ?13,
                ?14, ?15, ?16, ?17, ?18,
                ?19, ?20, ?21, ?22, ?23, ?24
            )",
            params![
                item.id,
                item.url,
                item.title,
                item.filename,
                item.save_path,
                item.temp_path,
                item.kind.as_str(),
                item.status.as_str(),
                item.downloaded_bytes as i64,
                item.total_bytes.map(|v| v as i64),
                if item.accept_ranges { 1 } else { 0 },
                item.etag,
                item.last_modified,
                item.hls_total_segments as i64,
                item.hls_done_segments as i64,
                item.hls_variant_label,
                item.hls_audio_url,
                item.hls_subtitles_json,
                item.error_message,
                item.retry_count as i64,
                item.speed_bps as i64,
                item.created_at,
                item.updated_at,
                item.completed_at,
            ],
        )?;
        // Eski veritabanları için güvenli sütun geçişi
        let _ = conn.execute("ALTER TABLE downloads ADD COLUMN hls_subtitles_json TEXT", []);
        Ok(())
    }

    pub fn update_download(&self, item: &DownloadItem) -> Result<(), MidmError> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.execute(
            "UPDATE downloads SET
                url = ?2,
                title = ?3,
                filename = ?4,
                save_path = ?5,
                temp_path = ?6,
                kind = ?7,
                status = ?8,
                downloaded_bytes = ?9,
                total_bytes = ?10,
                accept_ranges = ?11,
                etag = ?12,
                last_modified = ?13,
                hls_total_segments = ?14,
                hls_done_segments = ?15,
                hls_variant_label = ?16,
                hls_audio_url = ?17,
                hls_subtitles_json = ?18,
                error_message = ?19,
                retry_count = ?20,
                speed_bps = ?21,
                updated_at = ?22,
                completed_at = ?23
             WHERE id = ?1",
            params![
                item.id,
                item.url,
                item.title,
                item.filename,
                item.save_path,
                item.temp_path,
                item.kind.as_str(),
                item.status.as_str(),
                item.downloaded_bytes as i64,
                item.total_bytes.map(|v| v as i64),
                if item.accept_ranges { 1 } else { 0 },
                item.etag,
                item.last_modified,
                item.hls_total_segments as i64,
                item.hls_done_segments as i64,
                item.hls_variant_label,
                item.hls_audio_url,
                item.hls_subtitles_json,
                item.error_message,
                item.retry_count as i64,
                item.speed_bps as i64,
                item.updated_at,
                item.completed_at,
            ],
        )?;
        // Eski veritabanları için güvenli sütun geçişi
        let _ = conn.execute("ALTER TABLE downloads ADD COLUMN hls_subtitles_json TEXT", []);
        Ok(())
    }

    pub fn get_download(&self, id: &str) -> Result<Option<DownloadItem>, MidmError> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.query_row(
            "SELECT * FROM downloads WHERE id = ?1",
            params![id],
            row_to_item,
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn list_downloads(&self) -> Result<Vec<DownloadItem>, MidmError> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let mut stmt = conn.prepare("SELECT * FROM downloads ORDER BY created_at DESC")?;
        let rows = stmt.query_map([], row_to_item)?;
        let mut items = Vec::new();
        for row in rows {
            items.push(row?);
        }
        Ok(items)
    }

    pub fn list_history(&self, query: Option<&str>) -> Result<Vec<DownloadItem>, MidmError> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let trimmed = query.map(str::trim).unwrap_or("");
        if trimmed.is_empty() {
            let mut stmt = conn.prepare(
                "SELECT * FROM downloads
                 WHERE status IN ('completed', 'failed', 'cancelled')
                 ORDER BY updated_at DESC",
            )?;
            let rows = stmt.query_map([], row_to_item)?;
            rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
        } else {
            let pattern = format!("%{}%", trimmed.to_lowercase());
            let mut stmt = conn.prepare(
                "SELECT * FROM downloads
                 WHERE status IN ('completed', 'failed', 'cancelled')
                   AND (LOWER(title) LIKE ?1 OR LOWER(filename) LIKE ?1 OR LOWER(url) LIKE ?1)
                 ORDER BY updated_at DESC",
            )?;
            let rows = stmt.query_map(params![pattern], row_to_item)?;
            rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
        }
    }

    pub fn clear_history(&self) -> Result<usize, MidmError> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let count = conn.execute(
            "DELETE FROM downloads WHERE status IN ('completed', 'failed', 'cancelled')",
            [],
        )?;
        Ok(count)
    }

    pub fn delete_download(&self, id: &str) -> Result<(), MidmError> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.execute("DELETE FROM downloads WHERE id = ?1", params![id])?;
        // Eski veritabanları için güvenli sütun geçişi
        let _ = conn.execute("ALTER TABLE downloads ADD COLUMN hls_subtitles_json TEXT", []);
        Ok(())
    }

    pub fn load_settings(&self, default_dir: String) -> Result<Settings, MidmError> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let mut settings = Settings::default_with_dir(default_dir);

        let mut stmt = conn.prepare("SELECT key, value FROM settings")?;
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;

        for row in rows {
            let (k, v) = row?;
            match k.as_str() {
                "download_dir" if !v.trim().is_empty() => settings.download_dir = v,
                "max_concurrent" => {
                    if let Ok(n) = v.parse::<u32>() {
                        settings.max_concurrent = n.clamp(1, 3);
                    }
                }
                "speed_limit_kbps" => {
                    if let Ok(n) = v.parse::<u64>() {
                        settings.speed_limit_kbps = n;
                    }
                }
                "proxy_url" => settings.proxy_url = v,
                "theme" if matches!(v.as_str(), "system" | "light" | "dark") => {
                    settings.theme = v
                }
                "max_retries" => {
                    if let Ok(n) = v.parse::<u32>() {
                        settings.max_retries = n.clamp(1, 15);
                    }
                }
                _ => {}
            }
        }
        Ok(settings)
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<(), MidmError> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let entries = [
            ("download_dir", settings.download_dir.clone()),
            ("max_concurrent", settings.max_concurrent.clamp(1, 3).to_string()),
            ("speed_limit_kbps", settings.speed_limit_kbps.to_string()),
            ("proxy_url", settings.proxy_url.trim().to_string()),
            ("theme", settings.theme.clone()),
            ("max_retries", settings.max_retries.clamp(1, 15).to_string()),
        ];
        for (k, v) in entries {
            conn.execute(
                "INSERT INTO settings (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![k, v],
            )?;
        }
        // Eski veritabanları için güvenli sütun geçişi
        let _ = conn.execute("ALTER TABLE downloads ADD COLUMN hls_subtitles_json TEXT", []);
        Ok(())
    }
}

fn row_to_item(row: &rusqlite::Row<'_>) -> rusqlite::Result<DownloadItem> {
    let kind_str: String = row.get("kind")?;
    let status_str: String = row.get("status")?;
    Ok(DownloadItem {
        id: row.get("id")?,
        url: row.get("url")?,
        title: row.get("title")?,
        filename: row.get("filename")?,
        save_path: row.get("save_path")?,
        temp_path: row.get("temp_path")?,
        kind: DownloadKind::parse(&kind_str),
        status: DownloadStatus::parse(&status_str),
        downloaded_bytes: row.get::<_, i64>("downloaded_bytes")?.max(0) as u64,
        total_bytes: row
            .get::<_, Option<i64>>("total_bytes")?
            .map(|v| v.max(0) as u64),
        accept_ranges: row.get::<_, i64>("accept_ranges")? != 0,
        etag: row.get("etag")?,
        last_modified: row.get("last_modified")?,
        hls_total_segments: row.get::<_, i64>("hls_total_segments")?.max(0) as u32,
        hls_done_segments: row.get::<_, i64>("hls_done_segments")?.max(0) as u32,
        hls_variant_label: row.get("hls_variant_label")?,
        hls_audio_url: row.get("hls_audio_url")?,
        hls_subtitles_json: row.get("hls_subtitles_json").ok().flatten(),
        error_message: row.get("error_message")?,
        retry_count: row.get::<_, i64>("retry_count")?.max(0) as u32,
        speed_bps: row.get::<_, i64>("speed_bps")?.max(0) as u64,
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
        completed_at: row.get("completed_at")?,
    })
}
