use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use reqwest::{header, Client, StatusCode};
use tokio::fs::{self, OpenOptions};
use tokio::io::{AsyncSeekExt, AsyncWriteExt, SeekFrom};
use tokio::sync::{watch, Semaphore};

use crate::error::MidmError;
use crate::hls;
use crate::http;
use crate::models::{DownloadItem, DownloadKind, ProbeResult};
use crate::throttle::RateLimiter;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlState {
    Running,
    Pause,
    Cancel,
}

pub struct EngineContext {
    pub client: Client,
    pub limiter: RateLimiter,
    pub max_retries: u32,
    pub control_rx: watch::Receiver<ControlState>,
}

pub async fn probe_url(client: &Client, raw_url: &str) -> Result<ProbeResult, MidmError> {
    let parsed = http::validate_video_url(raw_url)?;
    let url = parsed.to_string();

    if hls::is_hls_url(&url) {
        return probe_hls(client, &url).await;
    }

    // Önce HEAD dene; reddedilirse küçük bir Range GET ile devam et.
    let head_res = client.head(&url).send().await;
    match head_res {
        Ok(res) if res.status().is_success() => {
    let content_type = res
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);

    if content_type
        .as_deref()
        .map(|ct| ct.to_lowercase().contains("mpegurl"))
        .unwrap_or(false)
    {
        return probe_hls(client, &url).await;
    }

    let accept_ranges = res
        .headers()
        .get(header::ACCEPT_RANGES)
        .and_then(|v| v.to_str().ok())
        .map(|v| v.eq_ignore_ascii_case("bytes"))
        .unwrap_or(false);
    let total_bytes = res
        .headers()
        .get(header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok());
    let filename = http::extract_filename(&url, Some(&res), None);
    let title = filename.clone();

    return Ok(ProbeResult {
        url,
        title,
        filename,
        kind: DownloadKind::Direct,
        total_bytes,
        accept_ranges,
        content_type,
        is_drm: false,
        drm_reason: None,
        variants: Vec::new(),
        audio_tracks: Vec::new(),
        subtitle_tracks: Vec::new(),
    });
        }
        Err(e) if http::is_transient_reqwest_error(&e) => {
            return Err(MidmError::Network(e.to_string()));
        }
        _ => {}
    }

    // HEAD desteklenmeyen sunucular için Range: bytes=0-0 dene
    let get_res = client
        .get(&url)
        .header(header::RANGE, "bytes=0-0")
        .send()
        .await
        .map_err(|e| {
            if http::is_transient_reqwest_error(&e) {
                MidmError::Network(e.to_string())
            } else {
                MidmError::InvalidUrl(e.to_string())
            }
        })?;

    if !get_res.status().is_success() && get_res.status() != StatusCode::PARTIAL_CONTENT {
        return Err(MidmError::HttpStatus {
            status: get_res.status().as_u16(),
            message: "Bağlantı doğrulanamadı.".to_string(),
        });
    }

    let content_type = get_res
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);

    if content_type
        .as_deref()
        .map(|ct| ct.to_lowercase().contains("mpegurl"))
        .unwrap_or(false)
    {
        return probe_hls(client, &url).await;
    }

    let status = get_res.status();
    let accept_ranges = status == StatusCode::PARTIAL_CONTENT
        || get_res
            .headers()
            .get(header::ACCEPT_RANGES)
            .and_then(|v| v.to_str().ok())
            .map(|v| v.eq_ignore_ascii_case("bytes"))
            .unwrap_or(false);

    let total_bytes = if status == StatusCode::PARTIAL_CONTENT {
        get_res
            .headers()
            .get(header::CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            .and_then(parse_content_range_total)
    } else {
        get_res
            .headers()
            .get(header::CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.parse::<u64>().ok())
    };

    let filename = http::extract_filename(&url, Some(&get_res), None);
    let title = filename.clone();

    Ok(ProbeResult {
        url,
        title,
        filename,
        kind: DownloadKind::Direct,
        total_bytes,
        accept_ranges,
        content_type,
        is_drm: false,
        drm_reason: None,
        variants: Vec::new(),
        audio_tracks: Vec::new(),
        subtitle_tracks: Vec::new(),
    })
}

async fn probe_hls(client: &Client, url: &str) -> Result<ProbeResult, MidmError> {
    let res = client.get(url).send().await.map_err(|e| {
        if http::is_transient_reqwest_error(&e) {
            MidmError::Network(e.to_string())
        } else {
            MidmError::Parse(e.to_string())
        }
    })?;

    if !res.status().is_success() {
        return Err(MidmError::HttpStatus {
            status: res.status().as_u16(),
            message: "HLS manifesti alınamadı.".to_string(),
        });
    }

    let content_type = res
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let body = res
        .text()
        .await
        .map_err(|e| MidmError::Network(e.to_string()))?;

    if !hls::is_hls_manifest(content_type.as_deref(), &body) {
        return Err(MidmError::Parse("Geçerli bir m3u8 manifesti bulunamadı.".to_string()));
    }

    let filename = http::extract_filename(url, None, Some("mp4"));
    let title = filename
        .rsplit_once('.')
        .map(|(s, _)| s.to_string())
        .unwrap_or_else(|| filename.clone());

    if let Some(reason) = hls::detect_drm(&body) {
        return Ok(ProbeResult {
            url: url.to_string(),
            title,
            filename,
            kind: DownloadKind::Hls,
            total_bytes: None,
            accept_ranges: false,
            content_type,
            is_drm: true,
            drm_reason: Some(reason),
            variants: Vec::new(),
            audio_tracks: Vec::new(),
            subtitle_tracks: Vec::new(),
        });
    }

    let (variants, audio_tracks, subtitle_tracks) = if body.contains("#EXT-X-STREAM-INF:") {
        let master = hls::parse_master_playlist_full(url, &body);
        (master.variants, master.audio_tracks, master.subtitle_tracks)
    } else {
        (
            vec![crate::models::HlsVariant {
                url: url.to_string(),
                label: "Varsayılan".to_string(),
                resolution: None,
                width: None,
                height: None,
                bandwidth: 0,
                codecs: None,
                audio_url: None,
            }],
            Vec::new(),
            Vec::new(),
        )
    };

    Ok(ProbeResult {
        url: url.to_string(),
        title,
        filename,
        kind: DownloadKind::Hls,
        total_bytes: None,
        accept_ranges: false,
        content_type,
        is_drm: false,
        drm_reason: None,
        variants,
        audio_tracks,
        subtitle_tracks,
    })
}

pub async fn run_direct_download<F>(
    item: &mut DownloadItem,
    ctx: &EngineContext,
    mut on_progress: F,
) -> Result<(), MidmError>
where
    F: FnMut(&DownloadItem, Option<u64>) + Send,
{
    let part_path = PathBuf::from(&item.temp_path);
    if let Some(parent) = part_path.parent() {
        fs::create_dir_all(parent).await?;
    }

    // Diskteki gerçek boyutla senkronize et (uygulama kapanması / çökme durumu)
    let mut offset = match fs::metadata(&part_path).await {
        Ok(meta) => meta.len(),
        Err(_) => 0,
    };
    item.downloaded_bytes = offset;

    let mut attempt: u32 = 0;

    loop {
        check_control(&ctx.control_rx)?;

        let mut req = ctx.client.get(&item.url);
        if offset > 0 {
            req = req.header(header::RANGE, format!("bytes={offset}-"));
            if let Some(ref validator) = item.etag.as_ref().or(item.last_modified.as_ref()) {
                req = req.header(header::IF_RANGE, validator.as_str());
            }
        }

        let res = match req.send().await {
            Ok(r) => r,
            Err(e) => {
                if http::is_transient_reqwest_error(&e) {
                    return Err(MidmError::Network(e.to_string()));
                }
                return Err(MidmError::HttpStatus {
                    status: 0,
                    message: e.to_string(),
                });
            }
        };

        let status = res.status();
        if status == StatusCode::TOO_MANY_REQUESTS || status == StatusCode::SERVICE_UNAVAILABLE {
            if attempt >= ctx.max_retries {
                return Err(MidmError::MaxRetries(format!(
                    "Sunucu sürekli HTTP {} döndürdü.",
                    status.as_u16()
                )));
            }
            let retry_after = res
                .headers()
                .get(header::RETRY_AFTER)
                .and_then(|v| v.to_str().ok())
                .and_then(http::parse_retry_after);
            let wait = http::backoff_delay(attempt, retry_after);
            attempt += 1;
            item.retry_count = attempt;
            item.speed_bps = 0;
            on_progress(item, None);
            sleep_with_control(wait, &ctx.control_rx).await?;
            continue;
        }

        if status == StatusCode::RANGE_NOT_SATISFIABLE {
            if offset > 0 && item.total_bytes == Some(offset) {
                finalize_direct_file(&part_path, Path::new(&item.save_path)).await?;
                return Ok(());
            }
            // Sunucu range'i kabul etmediyse baştan başla
            offset = 0;
            item.downloaded_bytes = 0;
            attempt += 1;
            if attempt > ctx.max_retries {
                return Err(MidmError::HttpStatus {
                    status: 416,
                    message: "Geçersiz dosya aralığı.".to_string(),
                });
            }
            continue;
        }

        if status.is_server_error() {
            if attempt >= ctx.max_retries {
                return Err(MidmError::MaxRetries(format!(
                    "Sunucu hatası (HTTP {}).",
                    status.as_u16()
                )));
            }
            let wait = http::backoff_delay(attempt, None);
            attempt += 1;
            item.retry_count = attempt;
            item.speed_bps = 0;
            on_progress(item, None);
            sleep_with_control(wait, &ctx.control_rx).await?;
            continue;
        }

        if !status.is_success() && status != StatusCode::PARTIAL_CONTENT {
            return Err(MidmError::HttpStatus {
                status: status.as_u16(),
                message: "Dosya indirilemedi.".to_string(),
            });
        }

        // Metadata güncelle
        if let Some(etag) = res
            .headers()
            .get(header::ETAG)
            .and_then(|v| v.to_str().ok())
        {
            item.etag = Some(etag.to_string());
        }
        if let Some(lm) = res
            .headers()
            .get(header::LAST_MODIFIED)
            .and_then(|v| v.to_str().ok())
        {
            item.last_modified = Some(lm.to_string());
        }
        if status == StatusCode::PARTIAL_CONTENT {
            item.accept_ranges = true;
            if let Some(total) = res
                .headers()
                .get(header::CONTENT_RANGE)
                .and_then(|v| v.to_str().ok())
                .and_then(parse_content_range_total)
            {
                item.total_bytes = Some(total);
            }
        } else {
            item.accept_ranges = res
                .headers()
                .get(header::ACCEPT_RANGES)
                .and_then(|v| v.to_str().ok())
                .map(|v| v.eq_ignore_ascii_case("bytes"))
                .unwrap_or(false);
            if let Some(len) = res
                .headers()
                .get(header::CONTENT_LENGTH)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.parse::<u64>().ok())
            {
                item.total_bytes = Some(len);
            }
        }

        let mut file = if status == StatusCode::PARTIAL_CONTENT && offset > 0 {
            let mut f = OpenOptions::new()
                .create(true)
                .write(true)
                .open(&part_path)
                .await?;
            f.seek(SeekFrom::Start(offset)).await?;
            f
        } else {
            // Range istememize rağmen 200 döndüyse bozulmayı önlemek için sıfırdan yaz
            offset = 0;
            item.downloaded_bytes = 0;
            OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(true)
                .open(&part_path)
                .await?
        };

        let mut stream = res.bytes_stream();
        let mut last_tick = Instant::now();
        let mut speed_tracker = SpeedTracker::new(Duration::from_secs(5));

        loop {
            let next_chunk = {
                let mut rx = ctx.control_rx.clone();
                tokio::select! {
                    biased;
                    changed = rx.changed() => {
                        if changed.is_ok() {
                            let state = *rx.borrow();
                            match state {
                                ControlState::Pause => {
                                    file.flush().await?;
                                    item.downloaded_bytes = offset;
                                    item.speed_bps = 0;
                                    return Err(MidmError::Paused);
                                }
                                ControlState::Cancel => {
                                    drop(file);
                                    let _ = fs::remove_file(&part_path).await;
                                    return Err(MidmError::Cancelled);
                                }
                                ControlState::Running => continue,
                            }
                        }
                        continue;
                    }
                    chunk = stream.next() => chunk,
                }
            };

            match next_chunk {
                Some(Ok(chunk)) => {
                    ctx.limiter.acquire(chunk.len()).await;
                    file.write_all(&chunk).await?;
                    offset += chunk.len() as u64;
                    item.downloaded_bytes = offset;
                    speed_tracker.record(chunk.len() as u64);

                    if last_tick.elapsed() >= Duration::from_millis(300) {
                        item.speed_bps = speed_tracker.speed_bps();
                        let eta = compute_eta(item.downloaded_bytes, item.total_bytes, item.speed_bps);
                        on_progress(item, eta);
                        last_tick = Instant::now();
                    }
                }
                Some(Err(e)) => {
                    let _ = file.flush().await;
                    item.downloaded_bytes = offset;
                    item.speed_bps = 0;
                    if http::is_transient_reqwest_error(&e) {
                        return Err(MidmError::Network(e.to_string()));
                    }
                    return Err(MidmError::Network(format!("Akış kesildi: {e}")));
                }
                None => {
                    break;
                }
            }
        }

        file.flush().await?;
        drop(file);

        // Beklenen boyut biliniyorsa ve eksik geldiyse yarım kalmış akış say
        if let Some(total) = item.total_bytes {
            if offset < total {
                item.downloaded_bytes = offset;
                item.speed_bps = 0;
                return Err(MidmError::Network(
                    "Bağlantı dosya tamamlanmadan kapandı.".to_string(),
                ));
            }
        }

        finalize_direct_file(&part_path, Path::new(&item.save_path)).await?;
        item.downloaded_bytes = offset;
        item.total_bytes.get_or_insert(offset);
        item.speed_bps = 0;
        on_progress(item, Some(0));
        return Ok(());
    }
}

async fn finalize_direct_file(part: &Path, dest: &Path) -> Result<(), MidmError> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).await?;
    }
    fs::rename(part, dest).await?;
    Ok(())
}

pub async fn run_hls_download<F>(
    item: &mut DownloadItem,
    ctx: &EngineContext,
    mut on_progress: F,
) -> Result<(), MidmError>
where
    F: FnMut(&DownloadItem, Option<u64>) + Send,
{
    let temp_dir = PathBuf::from(&item.temp_path);
    fs::create_dir_all(&temp_dir).await?;

    let video_text = fetch_text_polite(&ctx.client, &item.url, ctx.max_retries, &ctx.control_rx).await?;
    let video_playlist = hls::parse_media_playlist(&item.url, &video_text)?;

    let audio_playlist = if let Some(ref audio_url) = item.hls_audio_url {
        let a_text = fetch_text_polite(&ctx.client, audio_url, ctx.max_retries, &ctx.control_rx).await?;
        Some(hls::parse_media_playlist(audio_url, &a_text)?)
    } else {
        None
    };

    let total_segments = video_playlist.segments.len()
        + audio_playlist
            .as_ref()
            .map(|a| a.segments.len())
            .unwrap_or(0);
    item.hls_total_segments = total_segments as u32;

    // İsteğe bağlı init segmentlerini indir (fMP4 HLS)
    let init_video_path = if let Some(ref init_url) = video_playlist.init_map_url {
        let p = temp_dir.join("init_video.mp4");
        if !p.exists() {
            download_segment_to_file(&ctx.client, init_url, &p, ctx).await?;
        }
        Some(p)
    } else {
        None
    };

    let init_audio_path = if let Some(ref a_pl) = audio_playlist {
        if let Some(ref init_url) = a_pl.init_map_url {
            let p = temp_dir.join("init_audio.mp4");
            if !p.exists() {
                download_segment_to_file(&ctx.client, init_url, &p, ctx).await?;
            }
            Some(p)
        } else {
            None
        }
    } else {
        None
    };

    // Tüm segment görevlerini hazırla
    let mut video_paths = Vec::with_capacity(video_playlist.segments.len());
    let mut audio_paths = Vec::new();
    let mut tasks = Vec::with_capacity(total_segments);
    let mut already_done: u32 = 0;
    let mut downloaded_bytes: u64 = 0;

    for (idx, seg_url) in video_playlist.segments.iter().enumerate() {
        let ext = if init_video_path.is_some() { "m4s" } else { "ts" };
        let path = temp_dir.join(format!("v_{idx:06}.{ext}"));
        if let Ok(meta) = fs::metadata(&path).await {
            if meta.len() > 0 {
                already_done += 1;
                downloaded_bytes += meta.len();
            } else {
                tasks.push((seg_url.clone(), path.clone()));
            }
        } else {
            tasks.push((seg_url.clone(), path.clone()));
        }
        video_paths.push(path);
    }

    if let Some(ref a_pl) = audio_playlist {
        for (idx, seg_url) in a_pl.segments.iter().enumerate() {
            let ext = if init_audio_path.is_some() { "m4s" } else { "ts" };
            let path = temp_dir.join(format!("a_{idx:06}.{ext}"));
            if let Ok(meta) = fs::metadata(&path).await {
                if meta.len() > 0 {
                    already_done += 1;
                    downloaded_bytes += meta.len();
                } else {
                    tasks.push((seg_url.clone(), path.clone()));
                }
            } else {
                tasks.push((seg_url.clone(), path.clone()));
            }
            audio_paths.push(path);
        }
    }

    item.hls_done_segments = already_done;
    item.downloaded_bytes = downloaded_bytes;
    on_progress(item, None);

    // Sunucuya nazik davran: HLS için en fazla 2 eşzamanlı segment bağlantısı
    let sem = std::sync::Arc::new(Semaphore::new(2));
    let mut join_set = tokio::task::JoinSet::new();
    let mut speed_tracker = SpeedTracker::new(Duration::from_secs(6));

    for (seg_url, path) in tasks {
        check_control(&ctx.control_rx)?;
        let permit = sem.clone().acquire_owned().await.expect("semaphore closed");
        let client = ctx.client.clone();
        let limiter = ctx.limiter.clone();
        let max_retries = ctx.max_retries;
        let control_rx = ctx.control_rx.clone();

        join_set.spawn(async move {
            let _permit = permit;
            let seg_ctx = EngineContext {
                client,
                limiter,
                max_retries,
                control_rx,
            };
            download_segment_to_file(&seg_ctx.client, &seg_url, &path, &seg_ctx).await
        });

        // Kuyruktaki tamamlananları topla
        while let Some(res) = join_set.try_join_next() {
            let seg_bytes = res.map_err(|e| MidmError::Network(e.to_string()))??;
            item.hls_done_segments += 1;
            item.downloaded_bytes += seg_bytes;
            speed_tracker.record(seg_bytes);
            let eta = update_hls_metrics(item, &mut speed_tracker);
            on_progress(item, eta);
        }
    }

    while let Some(res) = join_set.join_next().await {
        let seg_bytes = res.map_err(|e| MidmError::Network(e.to_string()))??;
        item.hls_done_segments += 1;
        item.downloaded_bytes += seg_bytes;
        speed_tracker.record(seg_bytes);
        let eta = update_hls_metrics(item, &mut speed_tracker);
        on_progress(item, eta);
    }

    // Birleştirme aşaması (ffmpeg sidecar)
    let ffmpeg_path = hls::find_ffmpeg_path().ok_or_else(|| {
        MidmError::Ffmpeg(
            "Uygulama içinde veya sistem PATH üzerinde ffmpeg bulunamadı.".to_string(),
        )
    })?;

    item.status = crate::models::DownloadStatus::Merging;
    item.speed_bps = 0;
    on_progress(item, None);

    hls::merge_hls_segments(
        &ffmpeg_path,
        &temp_dir,
        &video_paths,
        &audio_paths,
        init_video_path.as_deref(),
        init_audio_path.as_deref(),
        Path::new(&item.save_path),
    )
    .await?;

    // Seçili HLS altyazılarını videonun yanına (.srt veya .vtt) indir
    if let Some(ref subs_json) = item.hls_subtitles_json {
        if let Ok(sub_tracks) = serde_json::from_str::<Vec<crate::models::HlsTrack>>(subs_json) {
            let video_path = PathBuf::from(&item.save_path);
            let parent = video_path.parent().unwrap_or_else(|| Path::new("."));
            let stem = video_path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("video");
            let multi = sub_tracks.len() > 1;

            for (idx, sub) in sub_tracks.iter().enumerate() {
                check_control(&ctx.control_rx)?;
                let lang_part = sub
                    .language
                    .as_deref()
                    .map(http::sanitize_filename)
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| {
                        let cleaned = http::sanitize_filename(&sub.label);
                        if cleaned.is_empty() {
                            format!("sub{}", idx + 1)
                        } else {
                            cleaned
                        }
                    });
                let base_name = if multi || !lang_part.is_empty() {
                    format!("{stem}.{lang_part}")
                } else {
                    stem.to_string()
                };

                if let Ok(content) =
                    download_subtitle_text(&ctx.client, &sub.url, ctx.max_retries, &ctx.control_rx).await
                {
                    let lower_url = sub.url.split('?').next().unwrap_or("").to_lowercase();
                    if lower_url.ends_with(".srt") {
                        let srt_path = parent.join(format!("{base_name}.srt"));
                        let _ = fs::write(&srt_path, content).await;
                    } else {
                        let vtt_path = temp_dir.join(format!("sub_{idx}.vtt"));
                        let srt_path = parent.join(format!("{base_name}.srt"));
                        if fs::write(&vtt_path, &content).await.is_ok() {
                            if hls::convert_vtt_to_srt(&ffmpeg_path, &vtt_path, &srt_path)
                                .await
                                .is_err()
                            {
                                let fallback_vtt = parent.join(format!("{base_name}.vtt"));
                                let _ = fs::write(&fallback_vtt, content).await;
                            }
                        }
                    }
                }
            }
        }
    }

    let final_size = fs::metadata(&item.save_path)
        .await
        .map(|m| m.len())
        .unwrap_or(item.downloaded_bytes);
    item.downloaded_bytes = final_size;
    item.total_bytes = Some(final_size);
    let _ = fs::remove_dir_all(&temp_dir).await;
    Ok(())
}

async fn download_subtitle_text(
    client: &Client,
    url: &str,
    max_retries: u32,
    control_rx: &watch::Receiver<ControlState>,
) -> Result<String, MidmError> {
    let body = fetch_text_polite(client, url, max_retries, control_rx).await?;
    if !hls::is_hls_manifest(None, &body) {
        return Ok(body);
    }
    let playlist = hls::parse_media_playlist(url, &body)?;
    let mut parts = Vec::with_capacity(playlist.segments.len());
    for seg_url in &playlist.segments {
        let seg_text = fetch_text_polite(client, seg_url, max_retries, control_rx).await?;
        parts.push(seg_text);
    }
    Ok(hls::merge_webvtt_segments(&parts))
}

async fn fetch_text_polite(
    client: &Client,
    url: &str,
    max_retries: u32,
    control_rx: &watch::Receiver<ControlState>,
) -> Result<String, MidmError> {
    let mut attempt = 0;
    loop {
        check_control(control_rx)?;
        let res = client.get(url).send().await.map_err(|e| {
            if http::is_transient_reqwest_error(&e) {
                MidmError::Network(e.to_string())
            } else {
                MidmError::Parse(e.to_string())
            }
        })?;
        let status = res.status();
        if (status == StatusCode::TOO_MANY_REQUESTS
            || status == StatusCode::SERVICE_UNAVAILABLE
            || status.is_server_error())
            && attempt < max_retries
        {
            let retry_after = res
                .headers()
                .get(header::RETRY_AFTER)
                .and_then(|v| v.to_str().ok())
                .and_then(http::parse_retry_after);
            let wait = http::backoff_delay(attempt, retry_after);
            attempt += 1;
            sleep_with_control(wait, control_rx).await?;
            continue;
        }
        if !status.is_success() {
            return Err(MidmError::HttpStatus {
                status: status.as_u16(),
                message: "Playlist alınamadı.".to_string(),
            });
        }
        return res.text().await.map_err(|e| MidmError::Network(e.to_string()));
    }
}

async fn download_segment_to_file(
    client: &Client,
    url: &str,
    dest: &Path,
    ctx: &EngineContext,
) -> Result<u64, MidmError> {
    let tmp_path = dest.with_extension("tmp");
    let mut attempt = 0;

    loop {
        check_control(&ctx.control_rx)?;
        let res = match client.get(url).send().await {
            Ok(r) => r,
            Err(e) => {
                if attempt < 2 && http::is_transient_reqwest_error(&e) {
                    attempt += 1;
                    sleep_with_control(http::backoff_delay(attempt, None), &ctx.control_rx).await?;
                    continue;
                }
                return Err(MidmError::Network(e.to_string()));
            }
        };

        let status = res.status();
        if status == StatusCode::TOO_MANY_REQUESTS
            || status == StatusCode::SERVICE_UNAVAILABLE
            || status.is_server_error()
        {
            if attempt >= ctx.max_retries {
                return Err(MidmError::MaxRetries(format!(
                    "Segment indirilemedi (HTTP {}).",
                    status.as_u16()
                )));
            }
            let retry_after = res
                .headers()
                .get(header::RETRY_AFTER)
                .and_then(|v| v.to_str().ok())
                .and_then(http::parse_retry_after);
            let wait = http::backoff_delay(attempt, retry_after);
            attempt += 1;
            sleep_with_control(wait, &ctx.control_rx).await?;
            continue;
        }

        if !status.is_success() {
            return Err(MidmError::HttpStatus {
                status: status.as_u16(),
                message: "HLS segmenti alınamadı.".to_string(),
            });
        }

        let mut file = fs::File::create(&tmp_path).await?;
        let mut stream = res.bytes_stream();
        let mut written: u64 = 0;

        while let Some(chunk_res) = stream.next().await {
            check_control(&ctx.control_rx)?;
            let chunk = match chunk_res {
                Ok(c) => c,
                Err(e) => {
                    let _ = fs::remove_file(&tmp_path).await;
                    return Err(MidmError::Network(e.to_string()));
                }
            };
            ctx.limiter.acquire(chunk.len()).await;
            file.write_all(&chunk).await?;
            written += chunk.len() as u64;
        }

        file.flush().await?;
        drop(file);
        fs::rename(&tmp_path, dest).await?;
        return Ok(written);
    }
}

fn check_control(rx: &watch::Receiver<ControlState>) -> Result<(), MidmError> {
    match *rx.borrow() {
        ControlState::Running => Ok(()),
        ControlState::Pause => Err(MidmError::Paused),
        ControlState::Cancel => Err(MidmError::Cancelled),
    }
}

async fn sleep_with_control(
    duration: Duration,
    rx: &watch::Receiver<ControlState>,
) -> Result<(), MidmError> {
    let mut rx_clone = rx.clone();
    tokio::select! {
        biased;
        _ = rx_clone.changed() => check_control(&rx_clone),
        _ = tokio::time::sleep(duration) => Ok(()),
    }
}

fn parse_content_range_total(header_val: &str) -> Option<u64> {
    let (_, total) = header_val.rsplit_once('/')?;
    let trimmed = total.trim();
    if trimmed == "*" {
        return None;
    }
    trimmed.parse::<u64>().ok()
}

/// Gerçekçi ve dalgalanmasız hız / kalan süre ölçümü için kayan pencere (sliding window).
pub struct SpeedTracker {
    window: Duration,
    started_at: Instant,
    samples: VecDeque<(Instant, u64)>,
}

impl SpeedTracker {
    pub fn new(window: Duration) -> Self {
        Self {
            window,
            started_at: Instant::now(),
            samples: VecDeque::new(),
        }
    }

    pub fn record(&mut self, bytes: u64) {
        if bytes == 0 {
            return;
        }
        let now = Instant::now();
        self.samples.push_back((now, bytes));
        self.prune(now);
    }

    pub fn speed_bps(&mut self) -> u64 {
        let now = Instant::now();
        let had_prune = self.prune(now);
        if self.samples.is_empty() {
            return 0;
        }
        // İlk 350 ms içinde sahte sıçrama göstermemek için yeterli veri bekle
        let since_start = now.duration_since(self.started_at);
        if since_start < Duration::from_millis(350) {
            return 0;
        }
        let span = if had_prune {
            let first_at = self.samples.front().map(|(t, _)| *t).unwrap_or(self.started_at);
            now.duration_since(first_at).max(Duration::from_millis(350))
        } else {
            since_start
        };
        let total_bytes: u64 = self.samples.iter().map(|(_, b)| *b).sum();
        (total_bytes as f64 / span.as_secs_f64()).round() as u64
    }

    fn prune(&mut self, now: Instant) -> bool {
        let mut pruned = false;
        while let Some(&(t, _)) = self.samples.front() {
            if now.duration_since(t) > self.window {
                self.samples.pop_front();
                pruned = true;
            } else {
                break;
            }
        }
        pruned
    }
}

pub fn compute_eta(downloaded: u64, total: Option<u64>, speed_bps: u64) -> Option<u64> {
    let total = total?;
    if speed_bps == 0 || downloaded >= total {
        return None;
    }
    let remaining = total - downloaded;
    Some(((remaining as f64) / (speed_bps as f64)).ceil() as u64)
}

fn update_hls_metrics(item: &mut DownloadItem, tracker: &mut SpeedTracker) -> Option<u64> {
    if item.hls_done_segments > 0 && item.hls_total_segments > 0 {
        let avg_seg_bytes = item.downloaded_bytes as f64 / item.hls_done_segments as f64;
        item.total_bytes = Some((avg_seg_bytes * item.hls_total_segments as f64) as u64);
    }
    item.speed_bps = tracker.speed_bps();
    compute_eta(item.downloaded_bytes, item.total_bytes, item.speed_bps)
}
