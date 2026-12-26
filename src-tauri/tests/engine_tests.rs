use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::watch;

use midm_lib::db::Database;
use midm_lib::engine::{self, ControlState, EngineContext};
use midm_lib::hls;
use midm_lib::http;
use midm_lib::models::{DownloadItem, DownloadKind, DownloadStatus, EnqueueRequest};
use midm_lib::queue::QueueManager;
use midm_lib::throttle::RateLimiter;

fn temp_test_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("midm-test-{name}-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn make_payload(size: usize) -> Vec<u8> {
    (0..size).map(|i| ((i * 37 + 13) % 251) as u8).collect()
}

fn parse_range_start(request: &str) -> Option<usize> {
    for line in request.lines() {
        let lower = line.to_lowercase();
        if let Some(rest) = lower.strip_prefix("range:") {
            let trimmed = rest.trim();
            if let Some(spec) = trimmed.strip_prefix("bytes=") {
                if let Some((start, _)) = spec.split_once('-') {
                    return start.trim().parse::<usize>().ok();
                }
            }
        }
    }
    None
}

async fn read_http_request(stream: &mut tokio::net::TcpStream) -> String {
    let mut buf = vec![0u8; 4096];
    let n = stream.read(&mut buf).await.unwrap_or(0);
    String::from_utf8_lossy(&buf[..n]).into_owned()
}

fn make_direct_item(url: String, dir: &std::path::Path, filename: &str) -> DownloadItem {
    let save_path = dir.join(filename);
    let temp_path = dir.join(format!("{filename}.part"));
    DownloadItem {
        id: uuid::Uuid::new_v4().to_string(),
        url,
        title: filename.to_string(),
        filename: filename.to_string(),
        save_path: save_path.to_string_lossy().to_string(),
        temp_path: temp_path.to_string_lossy().to_string(),
        kind: DownloadKind::Direct,
        status: DownloadStatus::Downloading,
        downloaded_bytes: 0,
        total_bytes: None,
        accept_ranges: false,
        etag: None,
        last_modified: None,
        hls_total_segments: 0,
        hls_done_segments: 0,
        hls_variant_label: None,
        hls_audio_url: None,
        hls_subtitles_json: None,
        error_message: None,
        retry_count: 0,
        speed_bps: 0,
        created_at: chrono::Utc::now().to_rfc3339(),
        updated_at: chrono::Utc::now().to_rfc3339(),
        completed_at: None,
    }
}

#[tokio::test]
async fn direct_download_resumes_from_partial_range() {
    let payload = Arc::new(make_payload(256 * 1024));
    let saw_range = Arc::new(AtomicUsize::new(usize::MAX));

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    let payload_srv = payload.clone();
    let saw_range_srv = saw_range.clone();
    tokio::spawn(async move {
        if let Ok((mut sock, _)) = listener.accept().await {
            let req = read_http_request(&mut sock).await;
            if let Some(start) = parse_range_start(&req) {
                saw_range_srv.store(start, Ordering::SeqCst);
                let end = payload_srv.len() - 1;
                let slice = &payload_srv[start..];
                let hdr = format!(
                    "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{end}/{}\r\nAccept-Ranges: bytes\r\nETag: \"v1\"\r\nConnection: close\r\n\r\n",
                    slice.len(),
                    payload_srv.len()
                );
                let _ = sock.write_all(hdr.as_bytes()).await;
                let _ = sock.write_all(slice).await;
            }
        }
    });

    let dir = temp_test_dir("range-resume");
    let mut item = make_direct_item(format!("http://{addr}/video.mp4"), &dir, "video.mp4");
    let initial_len = 90_000;
    std::fs::write(&item.temp_path, &payload[..initial_len]).unwrap();
    item.downloaded_bytes = initial_len as u64;
    item.accept_ranges = true;
    item.etag = Some("\"v1\"".to_string());

    let (_tx, rx) = watch::channel(ControlState::Running);
    let ctx = EngineContext {
        client: http::build_client(None).unwrap(),
        limiter: RateLimiter::new(0),
        max_retries: 3,
        control_rx: rx,
    };

    engine::run_direct_download(&mut item, &ctx, |_, _| {})
        .await
        .expect("range resume should succeed");

    assert_eq!(saw_range.load(Ordering::SeqCst), initial_len);
    let written = std::fs::read(&item.save_path).unwrap();
    assert_eq!(written.len(), payload.len());
    assert_eq!(written, *payload);

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn direct_download_restarts_cleanly_when_server_ignores_range() {
    let payload = Arc::new(make_payload(128 * 1024));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    let payload_srv = payload.clone();
    tokio::spawn(async move {
        if let Ok((mut sock, _)) = listener.accept().await {
            let _ = read_http_request(&mut sock).await;
            let hdr = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                payload_srv.len()
            );
            let _ = sock.write_all(hdr.as_bytes()).await;
            let _ = sock.write_all(&payload_srv).await;
        }
    });

    let dir = temp_test_dir("ignore-range");
    let mut item = make_direct_item(format!("http://{addr}/full.mp4"), &dir, "full.mp4");
    std::fs::write(&item.temp_path, vec![0xAA; 40_000]).unwrap();
    item.downloaded_bytes = 40_000;

    let (_tx, rx) = watch::channel(ControlState::Running);
    let ctx = EngineContext {
        client: http::build_client(None).unwrap(),
        limiter: RateLimiter::new(0),
        max_retries: 3,
        control_rx: rx,
    };

    engine::run_direct_download(&mut item, &ctx, |_, _| {})
        .await
        .expect("200 fallback should succeed");

    let written = std::fs::read(&item.save_path).unwrap();
    assert_eq!(written, *payload);

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn direct_download_detects_disconnect_and_queue_auto_resumes() {
    let payload = Arc::new(make_payload(200 * 1024));
    let first_drop_done = Arc::new(AtomicBool::new(false));

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    let payload_srv = payload.clone();
    let drop_flag = first_drop_done.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            let req = read_http_request(&mut sock).await;
            if req.starts_with("HEAD ") {
                let _ = sock
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                    .await;
                continue;
            }
            let start = parse_range_start(&req).unwrap_or(0);
            if !drop_flag.swap(true, Ordering::SeqCst) {
                // İlk istekte verinin yarısını gönderip bağlantıyı kes
                let half = 80 * 1024;
                let hdr = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                    payload_srv.len()
                );
                let _ = sock.write_all(hdr.as_bytes()).await;
                let _ = sock.write_all(&payload_srv[..half]).await;
                let _ = sock.flush().await;
                drop(sock);
                continue;
            }

            let end = payload_srv.len() - 1;
            let slice = &payload_srv[start..];
            let status = if start > 0 {
                format!(
                    "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {start}-{end}/{}\r\n",
                    payload_srv.len()
                )
            } else {
                "HTTP/1.1 200 OK\r\n".to_string()
            };
            let hdr = format!(
                "{status}Content-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                slice.len()
            );
            let _ = sock.write_all(hdr.as_bytes()).await;
            let _ = sock.write_all(slice).await;
        }
    });

    let dir = temp_test_dir("auto-resume");
    let db = Database::open_in_memory().unwrap();
    let seen_waiting = Arc::new(AtomicBool::new(false));
    let seen_waiting_cb = seen_waiting.clone();
    let emit = Arc::new(move |evt: midm_lib::models::ProgressEvent| {
        if evt.item.status == DownloadStatus::WaitingNetwork {
            seen_waiting_cb.store(true, Ordering::SeqCst);
        }
    });

    let queue = QueueManager::new(db, dir.to_string_lossy().to_string(), emit).unwrap();
    let item = queue
        .enqueue(EnqueueRequest {
            url: format!("http://{addr}/drop.mp4"),
            title: Some("Kopma Testi".to_string()),
            filename: Some("drop.mp4".to_string()),
            kind: DownloadKind::Direct,
            variant_url: None,
            variant_label: None,
            audio_url: None,
            subtitles: Vec::new(),
        })
        .unwrap();

    let mut completed = None;
    for _ in 0..80 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let all = queue.list_all().unwrap();
        if let Some(curr) = all.into_iter().find(|i| i.id == item.id) {
            if curr.status == DownloadStatus::Completed {
                completed = Some(curr);
                break;
            }
        }
    }

    let final_item = completed.expect("download should auto-resume and complete");
    assert!(
        seen_waiting.load(Ordering::SeqCst),
        "expected waiting_network transition on mid-stream drop"
    );
    let written = std::fs::read(&final_item.save_path).unwrap();
    assert_eq!(written, *payload);

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn direct_download_respects_429_retry_after() {
    let payload = Arc::new(make_payload(64 * 1024));
    let attempts = Arc::new(AtomicUsize::new(0));

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    let payload_srv = payload.clone();
    let attempts_srv = attempts.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            let _ = read_http_request(&mut sock).await;
            let n = attempts_srv.fetch_add(1, Ordering::SeqCst);
            if n == 0 {
                let _ = sock
                    .write_all(b"HTTP/1.1 429 Too Many Requests\r\nRetry-After: 1\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                    .await;
            } else {
                let hdr = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    payload_srv.len()
                );
                let _ = sock.write_all(hdr.as_bytes()).await;
                let _ = sock.write_all(&payload_srv).await;
                break;
            }
        }
    });

    let dir = temp_test_dir("retry-429");
    let mut item = make_direct_item(format!("http://{addr}/limited.mp4"), &dir, "limited.mp4");
    let (_tx, rx) = watch::channel(ControlState::Running);
    let ctx = EngineContext {
        client: http::build_client(None).unwrap(),
        limiter: RateLimiter::new(0),
        max_retries: 3,
        control_rx: rx,
    };

    let started = std::time::Instant::now();
    engine::run_direct_download(&mut item, &ctx, |_, _| {})
        .await
        .expect("should succeed after Retry-After");

    assert_eq!(attempts.load(Ordering::SeqCst), 2);
    assert!(started.elapsed() >= Duration::from_millis(900));
    assert_eq!(std::fs::read(&item.save_path).unwrap(), *payload);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn hls_drm_detection_and_master_parsing() {
    let aes_manifest = "#EXTM3U\n#EXT-X-KEY:METHOD=AES-128,URI=\"https://example.com/key\"\n#EXTINF:6.0,\nseg1.ts\n";
    assert!(hls::detect_drm(aes_manifest).is_some());

    let widevine_manifest = "#EXTM3U\n#EXT-X-KEY:METHOD=SAMPLE-AES,KEYFORMAT=\"urn:uuid:edef8ba9-79d6-4ace-a3c8-27dcd51d21ed\"\n";
    assert!(hls::detect_drm(widevine_manifest).unwrap().contains("Widevine"));

    let clear_manifest = "#EXTM3U\n#EXT-X-KEY:METHOD=NONE\n#EXTINF:4.0,\nseg1.ts\n#EXT-X-ENDLIST\n";
    assert!(hls::detect_drm(clear_manifest).is_none());

    let master = "\
#EXTM3U
#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"aud\",NAME=\"TR\",DEFAULT=YES,URI=\"audio/index.m3u8\"
#EXT-X-STREAM-INF:BANDWIDTH=800000,RESOLUTION=640x360,AUDIO=\"aud\"
360p/index.m3u8
#EXT-X-STREAM-INF:BANDWIDTH=3200000,RESOLUTION=1920x1080,AUDIO=\"aud\"
1080p/index.m3u8
";
    let variants = hls::parse_master_playlist("https://cdn.example.com/live/master.m3u8", master);
    assert_eq!(variants.len(), 2);
    assert_eq!(variants[0].height, Some(1080));
    assert_eq!(
        variants[0].url,
        "https://cdn.example.com/live/1080p/index.m3u8"
    );
    assert_eq!(
        variants[0].audio_url.as_deref(),
        Some("https://cdn.example.com/live/audio/index.m3u8")
    );
}

#[test]
fn db_recovers_interrupted_and_searches_history() {
    let db = Database::open_in_memory().unwrap();
    let dir = temp_test_dir("db-test");

    let mut active = make_direct_item("https://example.com/a.mp4".into(), &dir, "Ders Video.mp4");
    active.status = DownloadStatus::Downloading;
    active.downloaded_bytes = 5000;
    db.insert_download(&active).unwrap();

    let mut done = make_direct_item("https://example.com/b.mp4".into(), &dir, "Belgesel.mp4");
    done.status = DownloadStatus::Completed;
    done.completed_at = Some(chrono::Utc::now().to_rfc3339());
    db.insert_download(&done).unwrap();

    db.recover_interrupted().unwrap();
    let recovered = db.get_download(&active.id).unwrap().unwrap();
    assert_eq!(recovered.status, DownloadStatus::Paused);
    assert_eq!(recovered.downloaded_bytes, 5000);

    let search = db.list_history(Some("belge")).unwrap();
    assert_eq!(search.len(), 1);
    assert_eq!(search[0].id, done.id);

    let removed = db.clear_history().unwrap();
    assert_eq!(removed, 1);
    assert!(db.list_history(None).unwrap().is_empty());
    // Aktif/duraklatılmış kayıt silinmemeli
    assert!(db.get_download(&active.id).unwrap().is_some());

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn hls_download_skips_existing_segments_on_resume() {
    let seg1_hits = Arc::new(AtomicUsize::new(0));
    let seg2_hits = Arc::new(AtomicUsize::new(0));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    let s1 = seg1_hits.clone();
    let s2 = seg2_hits.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            let req = read_http_request(&mut sock).await;
            if req.contains("GET /list.m3u8 ") {
                let body = "#EXTM3U\n#EXT-X-TARGETDURATION:2\n#EXTINF:2.0,\nseg0.ts\n#EXTINF:2.0,\nseg1.ts\n#EXT-X-ENDLIST\n";
                let hdr = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/vnd.apple.mpegurl\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = sock.write_all(hdr.as_bytes()).await;
                let _ = sock.write_all(body.as_bytes()).await;
            } else if req.contains("GET /seg0.ts ") {
                s1.fetch_add(1, Ordering::SeqCst);
                let _ = sock
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\nConnection: close\r\n\r\nDATA")
                    .await;
            } else if req.contains("GET /seg1.ts ") {
                s2.fetch_add(1, Ordering::SeqCst);
                let _ = sock
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\nConnection: close\r\n\r\nMORE")
                    .await;
            }
        }
    });

    let dir = temp_test_dir("hls-resume");
    let hls_tmp = dir.join("hls_tmp");
    std::fs::create_dir_all(&hls_tmp).unwrap();
    // İlk segment zaten indirilmiş olsun
    std::fs::write(hls_tmp.join("v_000000.ts"), b"DATA").unwrap();

    let mut item = make_direct_item(format!("http://{addr}/list.m3u8"), &dir, "out.mp4");
    item.kind = DownloadKind::Hls;
    item.temp_path = hls_tmp.to_string_lossy().to_string();

    let (_tx, rx) = watch::channel(ControlState::Running);
    let ctx = EngineContext {
        client: http::build_client(None).unwrap(),
        limiter: RateLimiter::new(0),
        max_retries: 2,
        control_rx: rx,
    };

    // Sahte TS baytları ffmpeg birleştirmesinde hata verecektir; segment atlama davranışını doğruluyoruz
    let _ = engine::run_hls_download(&mut item, &ctx, |_, _| {}).await;
    assert_eq!(seg1_hits.load(Ordering::SeqCst), 0, "existing segment must be skipped");
    assert_eq!(seg2_hits.load(Ordering::SeqCst), 1, "missing segment must be downloaded");
    assert_eq!(item.hls_done_segments, 2);

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn pause_and_resume_preserves_progress() {
    let payload = Arc::new(make_payload(256 * 1024));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    let payload_srv = payload.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            let req = read_http_request(&mut sock).await;
            let start = parse_range_start(&req).unwrap_or(0);
            let end = payload_srv.len() - 1;
            let slice = &payload_srv[start..];
            let status = if start > 0 {
                format!(
                    "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {start}-{end}/{}\r\n",
                    payload_srv.len()
                )
            } else {
                "HTTP/1.1 200 OK\r\n".to_string()
            };
            let hdr = format!(
                "{status}Content-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                slice.len()
            );
            let _ = sock.write_all(hdr.as_bytes()).await;
            for chunk in slice.chunks(8192) {
                if sock.write_all(chunk).await.is_err() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
        }
    });

    let dir = temp_test_dir("pause-resume");
    let mut item = make_direct_item(format!("http://{addr}/slow.mp4"), &dir, "slow.mp4");
    let (tx, rx) = watch::channel(ControlState::Running);
    let ctx = EngineContext {
        client: http::build_client(None).unwrap(),
        limiter: RateLimiter::new(0),
        max_retries: 3,
        control_rx: rx,
    };

    let pause_tx = tx.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(120)).await;
        let _ = pause_tx.send(ControlState::Pause);
    });

    let res = engine::run_direct_download(&mut item, &ctx, |_, _| {}).await;
    assert!(matches!(res, Err(midm_lib::error::MidmError::Paused)));
    let saved_bytes = item.downloaded_bytes;
    assert!(saved_bytes > 0 && saved_bytes < payload.len() as u64);

    // Şimdi kaldığı yerden devam et
    let (_tx2, rx2) = watch::channel(ControlState::Running);
    let ctx2 = EngineContext {
        client: http::build_client(None).unwrap(),
        limiter: RateLimiter::new(0),
        max_retries: 3,
        control_rx: rx2,
    };
    engine::run_direct_download(&mut item, &ctx2, |_, _| {})
        .await
        .expect("resume after pause should complete");

    assert_eq!(std::fs::read(&item.save_path).unwrap(), *payload);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn queue_enforces_default_concurrency_of_one() {
    let payload = Arc::new(make_payload(64 * 1024));
    let active_now = Arc::new(AtomicUsize::new(0));
    let max_seen = Arc::new(AtomicUsize::new(0));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    let payload_srv = payload.clone();
    let active_srv = active_now.clone();
    let max_srv = max_seen.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            let p = payload_srv.clone();
            let a = active_srv.clone();
            let m = max_srv.clone();
            tokio::spawn(async move {
                let cur = a.fetch_add(1, Ordering::SeqCst) + 1;
                m.fetch_max(cur, Ordering::SeqCst);
                let _ = read_http_request(&mut sock).await;
                let hdr = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    p.len()
                );
                let _ = sock.write_all(hdr.as_bytes()).await;
                tokio::time::sleep(Duration::from_millis(120)).await;
                let _ = sock.write_all(&p).await;
                a.fetch_sub(1, Ordering::SeqCst);
            });
        }
    });

    let dir = temp_test_dir("concurrency");
    let db = Database::open_in_memory().unwrap();
    let emit = Arc::new(|_| {});
    let queue = QueueManager::new(db, dir.to_string_lossy().to_string(), emit).unwrap();
    assert_eq!(queue.settings().max_concurrent, 1);

    for i in 0..2 {
        queue
            .enqueue(EnqueueRequest {
                url: format!("http://{addr}/f{i}.mp4"),
                title: Some(format!("Dosya {i}")),
                filename: Some(format!("f{i}.mp4")),
                kind: DownloadKind::Direct,
                variant_url: None,
                variant_label: None,
                audio_url: None,
                subtitles: Vec::new(),
            })
            .unwrap();
    }

    for _ in 0..60 {
        tokio::time::sleep(Duration::from_millis(80)).await;
        let done = queue
            .list_all()
            .unwrap()
            .iter()
            .filter(|i| i.status == DownloadStatus::Completed)
            .count();
        if done == 2 {
            break;
        }
    }

    assert_eq!(max_seen.load(Ordering::SeqCst), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn hls_download_merges_real_segments_with_ffmpeg() {
    let Some(ffmpeg) = hls::find_ffmpeg_path() else {
        eprintln!("ffmpeg not available, skipping merge test");
        return;
    };

    let dir = temp_test_dir("hls-ffmpeg-merge");
    let seg_dir = dir.join("srv");
    std::fs::create_dir_all(&seg_dir).unwrap();

    // 2 gerçek MPEG-TS segmenti üret
    let seg0_path = seg_dir.join("seg0.ts");
    let seg1_path = seg_dir.join("seg1.ts");
    for (idx, path) in [&seg0_path, &seg1_path].iter().enumerate() {
        let status = std::process::Command::new(&ffmpeg)
            .args([
                "-y",
                "-hide_banner",
                "-loglevel",
                "error",
                "-f",
                "lavfi",
                "-i",
                &format!("color=c=0x208c87:s=160x90:d=0.5:r=10,format=yuv420p"),
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-f",
                "mpegts",
            ])
            .arg(path)
            .status()
            .expect("ffmpeg should run");
        assert!(status.success(), "segment {idx} generation failed");
    }

    let seg0 = Arc::new(std::fs::read(&seg0_path).unwrap());
    let seg1 = Arc::new(std::fs::read(&seg1_path).unwrap());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    let s0 = seg0.clone();
    let s1 = seg1.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            let req = read_http_request(&mut sock).await;
            if req.contains("GET /real.m3u8 ") {
                let body = "#EXTM3U\n#EXT-X-TARGETDURATION:1\n#EXTINF:0.5,\nseg0.ts\n#EXTINF:0.5,\nseg1.ts\n#EXT-X-ENDLIST\n";
                let hdr = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/vnd.apple.mpegurl\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = sock.write_all(hdr.as_bytes()).await;
                let _ = sock.write_all(body.as_bytes()).await;
            } else if req.contains("GET /seg0.ts ") {
                let hdr = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    s0.len()
                );
                let _ = sock.write_all(hdr.as_bytes()).await;
                let _ = sock.write_all(&s0).await;
            } else if req.contains("GET /seg1.ts ") {
                let hdr = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    s1.len()
                );
                let _ = sock.write_all(hdr.as_bytes()).await;
                let _ = sock.write_all(&s1).await;
            }
        }
    });

    let out_dir = dir.join("out");
    std::fs::create_dir_all(&out_dir).unwrap();
    let mut item = make_direct_item(format!("http://{addr}/real.m3u8"), &out_dir, "merged.mp4");
    item.kind = DownloadKind::Hls;
    item.temp_path = out_dir.join(".tmp_hls").to_string_lossy().to_string();

    let (_tx, rx) = watch::channel(ControlState::Running);
    let ctx = EngineContext {
        client: http::build_client(None).unwrap(),
        limiter: RateLimiter::new(0),
        max_retries: 2,
        control_rx: rx,
    };

    engine::run_hls_download(&mut item, &ctx, |_, _| {})
        .await
        .expect("real HLS download and ffmpeg merge should succeed");

    let out_meta = std::fs::metadata(&item.save_path).expect("merged mp4 should exist");
    assert!(out_meta.len() > 0, "merged mp4 should be non-empty");
    assert!(
        !std::path::Path::new(&item.temp_path).exists(),
        "temp HLS folder should be cleaned up after merge"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn speed_tracker_and_eta_are_realistic() {
    let mut tracker = engine::SpeedTracker::new(Duration::from_secs(5));
    // İlk 350ms dolmadan sahte yüksek hız dönmemeli
    tracker.record(100_000);
    assert_eq!(tracker.speed_bps(), 0);

    std::thread::sleep(Duration::from_millis(450));
    tracker.record(100_000);
    let bps = tracker.speed_bps();
    assert!(bps > 200_000 && bps < 700_000, "unexpected bps: {bps}");

    // Kalan 1 MB @ ~250 KB/s ≈ 4 sn
    let eta = engine::compute_eta(0, Some(1_000_000), 250_000);
    assert_eq!(eta, Some(4));
    assert_eq!(engine::compute_eta(1_000_000, Some(1_000_000), 250_000), None);
    assert_eq!(engine::compute_eta(500, Some(1_000), 0), None);
}

#[test]
fn hls_parses_audio_subtitles_and_merges_webvtt() {
    let master = "\
#EXTM3U
#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"aud\",NAME=\"Türkçe\",LANGUAGE=\"tr\",DEFAULT=YES,URI=\"audio/tr.m3u8\"
#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"aud\",NAME=\"English\",LANGUAGE=\"en\",DEFAULT=NO,URI=\"audio/en.m3u8\"
#EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID=\"subs\",NAME=\"Türkçe\",LANGUAGE=\"tr\",DEFAULT=YES,URI=\"subs/tr.m3u8\"
#EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID=\"subs\",NAME=\"English\",LANGUAGE=\"en\",DEFAULT=NO,URI=\"subs/en.m3u8\"
#EXT-X-STREAM-INF:BANDWIDTH=3200000,RESOLUTION=1920x1080,AUDIO=\"aud\",SUBTITLES=\"subs\"
1080p/index.m3u8
";
    let parsed = hls::parse_master_playlist_full("https://cdn.example.com/film/master.m3u8", master);
    assert_eq!(parsed.audio_tracks.len(), 2);
    assert_eq!(parsed.audio_tracks[0].language.as_deref(), Some("tr"));
    assert_eq!(parsed.subtitle_tracks.len(), 2);
    assert_eq!(
        parsed.subtitle_tracks[0].url,
        "https://cdn.example.com/film/subs/tr.m3u8"
    );
    assert_eq!(parsed.subtitle_tracks[1].language.as_deref(), Some("en"));

    let seg1 = "WEBVTT\nX-TIMESTAMP-MAP=MPEGTS:0,LOCAL:00:00:00.000\n\n00:00:01.000 --> 00:00:03.000\nMerhaba dünya\n";
    let seg2 = "WEBVTT\nX-TIMESTAMP-MAP=MPEGTS:180000,LOCAL:00:00:02.000\n\n00:00:04.000 --> 00:00:06.000\nİkinci satır\n";
    let merged = hls::merge_webvtt_segments(&[seg1.to_string(), seg2.to_string()]);
    assert_eq!(merged.matches("WEBVTT").count(), 1);
    assert!(!merged.contains("X-TIMESTAMP-MAP"));
    assert!(merged.contains("Merhaba dünya"));
    assert!(merged.contains("İkinci satır"));
}
