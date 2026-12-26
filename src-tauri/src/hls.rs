use std::collections::HashMap;
use std::path::{Path, PathBuf};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;
use url::Url;

use crate::error::MidmError;
use crate::models::{HlsTrack, HlsVariant};

#[derive(Debug, Clone)]
pub struct MasterPlaylist {
    pub variants: Vec<HlsVariant>,
    pub audio_tracks: Vec<HlsTrack>,
    pub subtitle_tracks: Vec<HlsTrack>,
}

#[derive(Debug, Clone)]
pub struct MediaPlaylist {
    pub segments: Vec<String>,
    pub init_map_url: Option<String>,
    pub is_endlist: bool,
}

pub fn is_hls_url(url: &str) -> bool {
    let lower = url.split('?').next().unwrap_or(url).to_lowercase();
    lower.ends_with(".m3u8") || lower.ends_with(".m3u")
}

pub fn is_hls_manifest(content_type: Option<&str>, body_prefix: &str) -> bool {
    if body_prefix.trim_start().starts_with("#EXTM3U") {
        return true;
    }
    if let Some(ct) = content_type {
        let lower = ct.to_lowercase();
        if lower.contains("mpegurl") || lower.contains("vnd.apple.mpegurl") {
            return true;
        }
    }
    false
}

/// Şifreli / DRM korumalı HLS yayınlarını tespit eder.
/// Koruma atlatma yapılmaz; kullanıcıya açık Türkçe uyarı gösterilir.
pub fn detect_drm(manifest: &str) -> Option<String> {
    let lower_full = manifest.to_lowercase();
    if lower_full.contains("edef8ba9-79d6-4ace-a3c8-27dcd51d21ed") {
        return Some("Widevine DRM".to_string());
    }
    if lower_full.contains("com.apple.streamingkeydelivery") || lower_full.contains("skd://") {
        return Some("FairPlay DRM".to_string());
    }
    if lower_full.contains("com.microsoft.playready") {
        return Some("PlayReady DRM".to_string());
    }
    if lower_full.contains("#ext-x-content-protection") {
        return Some("İçerik koruması".to_string());
    }

    for raw_line in manifest.lines() {
        let line = raw_line.trim();
        if let Some(rest) = line
            .strip_prefix("#EXT-X-KEY:")
            .or_else(|| line.strip_prefix("#EXT-X-SESSION-KEY:"))
        {
            let attrs = parse_attributes(rest);
            let method = attrs
                .get("METHOD")
                .map(|s| s.to_uppercase())
                .unwrap_or_default();
            if !method.is_empty() && method != "NONE" {
                let fmt = attrs
                    .get("KEYFORMAT")
                    .map(|f| format!(" ({f})"))
                    .unwrap_or_default();
                return Some(format!("{method}{fmt}"));
            }
        }
    }
    None
}

pub fn parse_master_playlist(base_url: &str, content: &str) -> Vec<HlsVariant> {
    parse_master_playlist_full(base_url, content).variants
}

pub fn parse_master_playlist_full(base_url: &str, content: &str) -> MasterPlaylist {
    let base = Url::parse(base_url).ok();
    let resolve = |raw: &str| -> String {
        if let Some(ref b) = base {
            b.join(raw).map(|u| u.to_string()).unwrap_or_else(|_| raw.to_string())
        } else {
            raw.to_string()
        }
    };

    // Ses ve altyazı akışlarını topla
    let mut audio_groups: HashMap<String, String> = HashMap::new();
    let mut audio_defaults: HashMap<String, bool> = HashMap::new();
    let mut audio_tracks: Vec<HlsTrack> = Vec::new();
    let mut subtitle_tracks: Vec<HlsTrack> = Vec::new();

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if let Some(rest) = line.strip_prefix("#EXT-X-MEDIA:") {
            let attrs = parse_attributes(rest);
            let media_type = attrs
                .get("TYPE")
                .map(|t| t.to_uppercase())
                .unwrap_or_default();
            let Some(uri) = attrs.get("URI") else {
                continue;
            };
            let group_id = attrs.get("GROUP-ID").cloned().unwrap_or_default();
            let language = attrs.get("LANGUAGE").cloned();
            let name = attrs.get("NAME").cloned();
            let is_default = attrs
                .get("DEFAULT")
                .map(|v| v.eq_ignore_ascii_case("YES"))
                .unwrap_or(false);
            let label = match (name, language.as_deref()) {
                (Some(n), Some(lang)) if !n.eq_ignore_ascii_case(lang) => format!("{n} ({lang})"),
                (Some(n), _) => n,
                (None, Some(lang)) => lang.to_string(),
                (None, None) => "Varsayılan".to_string(),
            };
            let resolved = resolve(uri);

            if media_type == "AUDIO" {
                let already_default = audio_defaults.get(&group_id).copied().unwrap_or(false);
                if !audio_groups.contains_key(&group_id) || (is_default && !already_default) {
                    audio_groups.insert(group_id.clone(), resolved.clone());
                    audio_defaults.insert(group_id.clone(), is_default);
                }
                audio_tracks.push(HlsTrack {
                    url: resolved,
                    label,
                    language,
                    group_id,
                    is_default,
                });
            } else if media_type == "SUBTITLES" {
                subtitle_tracks.push(HlsTrack {
                    url: resolved,
                    label,
                    language,
                    group_id,
                    is_default,
                });
            }
        }
    }

    let mut variants = Vec::new();
    let lines: Vec<&str> = content.lines().map(str::trim).collect();
    let mut i = 0;
    while i < lines.len() {
        if let Some(rest) = lines[i].strip_prefix("#EXT-X-STREAM-INF:") {
            let attrs = parse_attributes(rest);
            let mut j = i + 1;
            while j < lines.len() && (lines[j].is_empty() || lines[j].starts_with('#')) {
                j += 1;
            }
            if j < lines.len() {
                let url = resolve(lines[j]);
                let bandwidth = attrs
                    .get("AVERAGE-BANDWIDTH")
                    .or_else(|| attrs.get("BANDWIDTH"))
                    .and_then(|v| v.parse::<u64>().ok())
                    .unwrap_or(0);
                let resolution = attrs.get("RESOLUTION").cloned();
                let (width, height) = resolution
                    .as_deref()
                    .and_then(|r| r.split_once('x'))
                    .and_then(|(w, h)| Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?)))
                    .map(|(w, h)| (Some(w), Some(h)))
                    .unwrap_or((None, None));
                let codecs = attrs.get("CODECS").cloned();
                let audio_url = attrs
                    .get("AUDIO")
                    .and_then(|g| audio_groups.get(g).cloned());

                let label = match (height, bandwidth) {
                    (Some(h), bw) if bw > 0 => {
                        format!("{h}p ({:.1} Mbps)", bw as f64 / 1_000_000.0)
                    }
                    (Some(h), _) => format!("{h}p"),
                    (None, bw) if bw > 0 => format!("{:.1} Mbps", bw as f64 / 1_000_000.0),
                    _ => "Varsayılan".to_string(),
                };

                variants.push(HlsVariant {
                    url,
                    label,
                    resolution,
                    width,
                    height,
                    bandwidth,
                    codecs,
                    audio_url,
                });
                i = j;
            }
        }
        i += 1;
    }

    // Yüksek çözünürlük / bant genişliği en üstte olsun
    variants.sort_by(|a, b| {
        b.height
            .unwrap_or(0)
            .cmp(&a.height.unwrap_or(0))
            .then_with(|| b.bandwidth.cmp(&a.bandwidth))
    });
    MasterPlaylist {
        variants,
        audio_tracks,
        subtitle_tracks,
    }
}

/// Parçalı WebVTT segmentlerini tek bir temiz WebVTT dosyasına birleştirir.
pub fn merge_webvtt_segments(segments: &[String]) -> String {
    let mut out = String::from("WEBVTT\n\n");
    for seg in segments {
        let mut skipping_header = true;
        for raw_line in seg.lines() {
            let line = raw_line.trim_end_matches('\r');
            if skipping_header {
                let trimmed = line.trim();
                if trimmed.is_empty()
                    || trimmed.starts_with("WEBVTT")
                    || trimmed.starts_with("X-TIMESTAMP-MAP")
                    || trimmed.starts_with("NOTE")
                {
                    continue;
                }
                skipping_header = false;
            }
            out.push_str(line);
            out.push('\n');
        }
        if !out.ends_with("\n\n") {
            out.push('\n');
        }
    }
    out
}

pub async fn convert_vtt_to_srt(
    ffmpeg_path: &Path,
    vtt_path: &Path,
    srt_path: &Path,
) -> Result<(), MidmError> {
    let tmp = srt_path.with_extension("srt.tmp");
    let out = Command::new(ffmpeg_path)
        .arg("-y")
        .arg("-hide_banner")
        .arg("-loglevel")
        .arg("error")
        .arg("-i")
        .arg(vtt_path)
        .arg(&tmp)
        .output()
        .await
        .map_err(|e| MidmError::Ffmpeg(format!("Altyazı dönüştürülemedi: {e}")))?;

    if !out.status.success() {
        let _ = tokio::fs::remove_file(&tmp).await;
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(MidmError::Ffmpeg(stderr.trim().to_string()));
    }
    tokio::fs::rename(&tmp, srt_path).await?;
    Ok(())
}

pub fn parse_media_playlist(base_url: &str, content: &str) -> Result<MediaPlaylist, MidmError> {
    if let Some(reason) = detect_drm(content) {
        return Err(MidmError::DrmProtected(reason));
    }
    if !content.trim_start().starts_with("#EXTM3U") {
        return Err(MidmError::Parse("Geçerli bir m3u8 manifesti değil.".to_string()));
    }

    let base = Url::parse(base_url)
        .map_err(|_| MidmError::InvalidUrl(base_url.to_string()))?;

    let mut segments = Vec::new();
    let mut init_map_url = None;
    let mut is_endlist = false;

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if line == "#EXT-X-ENDLIST" {
            is_endlist = true;
            continue;
        }
        if let Some(rest) = line.strip_prefix("#EXT-X-MAP:") {
            let attrs = parse_attributes(rest);
            if let Some(uri) = attrs.get("URI") {
                init_map_url = Some(
                    base.join(uri)
                        .map(|u| u.to_string())
                        .unwrap_or_else(|_| uri.clone()),
                );
            }
            continue;
        }
        if line.starts_with('#') {
            continue;
        }
        let seg_url = base
            .join(line)
            .map(|u| u.to_string())
            .map_err(|e| MidmError::Parse(format!("Segment adresi çözülemedi: {e}")))?;
        segments.push(seg_url);
    }

    if segments.is_empty() {
        return Err(MidmError::Parse("HLS manifestinde indirilecek segment bulunamadı.".to_string()));
    }

    Ok(MediaPlaylist {
        segments,
        init_map_url,
        is_endlist,
    })
}

fn parse_attributes(input: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let mut chars = input.chars().peekable();

    while chars.peek().is_some() {
        while matches!(chars.peek(), Some(' ') | Some(',') | Some('\t')) {
            chars.next();
        }
        let mut key = String::new();
        while let Some(&c) = chars.peek() {
            if c == '=' {
                chars.next();
                break;
            }
            key.push(c);
            chars.next();
        }
        if key.is_empty() {
            break;
        }
        let mut val = String::new();
        if chars.peek() == Some(&'"') {
            chars.next();
            for c in chars.by_ref() {
                if c == '"' {
                    break;
                }
                val.push(c);
            }
        } else {
            while let Some(&c) = chars.peek() {
                if c == ',' {
                    chars.next();
                    break;
                }
                val.push(c);
                chars.next();
            }
        }
        map.insert(key.trim().to_uppercase(), val);
    }
    map
}

pub fn find_ffmpeg_path() -> Option<PathBuf> {
    let bin_name = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };

    // 1. Tauri sidecar: executable ile aynı klasör
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let direct = dir.join(bin_name);
            if direct.is_file() {
                return Some(direct);
            }
            // Geliştirme ortamında target-triple adlı binary kontrolü
            let target_triple = if cfg!(target_os = "windows") {
                "ffmpeg-x86_64-pc-windows-msvc.exe"
            } else if cfg!(target_arch = "aarch64") {
                "ffmpeg-aarch64-apple-darwin"
            } else {
                "ffmpeg-x86_64-apple-darwin"
            };
            let dev_candidate = dir.join(target_triple);
            if dev_candidate.is_file() {
                return Some(dev_candidate);
            }
        }
    }

    // 2. Repo içi src-tauri/binaries (geliştirme ve testler)
    if let Ok(cwd) = std::env::current_dir() {
        for base in [cwd.join("binaries"), cwd.join("src-tauri/binaries")] {
            if let Ok(entries) = std::fs::read_dir(base) {
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().to_lowercase();
                    if name.starts_with("ffmpeg") && entry.path().is_file() {
                        return Some(entry.path());
                    }
                }
            }
        }
    }

    // 3. Sistem PATH'inde ffmpeg
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(bin_name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

pub async fn merge_hls_segments(
    ffmpeg_path: &Path,
    temp_dir: &Path,
    video_files: &[PathBuf],
    audio_files: &[PathBuf],
    init_video: Option<&Path>,
    init_audio: Option<&Path>,
    output_path: &Path,
) -> Result<(), MidmError> {
    if video_files.is_empty() {
        return Err(MidmError::Ffmpeg("Birleştirilecek segment bulunamadı.".to_string()));
    }

    let tmp_output = output_path.with_extension("merging.mp4");
    let mut cmd = Command::new(ffmpeg_path);
    cmd.arg("-y").arg("-hide_banner").arg("-loglevel").arg("error");

    if init_video.is_some() {
        let merged_v = temp_dir.join("merged_video.mp4");
        concat_binary_files(init_video, video_files, &merged_v).await?;
        cmd.arg("-i").arg(&merged_v);

        if !audio_files.is_empty() {
            let merged_a = temp_dir.join("merged_audio.mp4");
            concat_binary_files(init_audio, audio_files, &merged_a).await?;
            cmd.arg("-i").arg(&merged_a);
        }
    } else {
        let v_list = temp_dir.join("video_list.txt");
        write_concat_list(&v_list, video_files).await?;
        cmd.arg("-f").arg("concat").arg("-safe").arg("0").arg("-i").arg(&v_list);

        if !audio_files.is_empty() {
            let a_list = temp_dir.join("audio_list.txt");
            write_concat_list(&a_list, audio_files).await?;
            cmd.arg("-f").arg("concat").arg("-safe").arg("0").arg("-i").arg(&a_list);
        }
    }

    if !audio_files.is_empty() {
        cmd.arg("-map").arg("0:v:0").arg("-map").arg("1:a:0");
    }
    cmd.arg("-c").arg("copy");
    if output_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("mp4"))
        .unwrap_or(true)
    {
        cmd.arg("-movflags").arg("+faststart");
    }
    cmd.arg(&tmp_output);

    let out = cmd
        .output()
        .await
        .map_err(|e| MidmError::Ffmpeg(format!("ffmpeg çalıştırılamadı: {e}")))?;

    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let _ = tokio::fs::remove_file(&tmp_output).await;
        return Err(MidmError::Ffmpeg(stderr.trim().to_string()));
    }

    if let Some(parent) = output_path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    tokio::fs::rename(&tmp_output, output_path).await?;
    Ok(())
}

async fn write_concat_list(list_path: &Path, files: &[PathBuf]) -> Result<(), MidmError> {
    let mut content = String::with_capacity(files.len() * 64);
    for f in files {
        let abs = f
            .to_string_lossy()
            .replace('\\', "/")
            .replace('\'', "'\\''");
        content.push_str(&format!("file '{abs}'\n"));
    }
    tokio::fs::write(list_path, content).await?;
    Ok(())
}

async fn concat_binary_files(
    init: Option<&Path>,
    files: &[PathBuf],
    dest: &Path,
) -> Result<(), MidmError> {
    let mut out = tokio::fs::File::create(dest).await?;
    let mut buf = vec![0u8; 64 * 1024];

    let all_paths = init
        .into_iter()
        .map(Path::to_path_buf)
        .chain(files.iter().cloned());

    for path in all_paths {
        let mut f = tokio::fs::File::open(&path).await?;
        loop {
            let n = f.read(&mut buf).await?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n]).await?;
        }
    }
    out.flush().await?;
    Ok(())
}
