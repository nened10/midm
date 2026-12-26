use std::time::{Duration, Instant, SystemTime};

use reqwest::{header, Client, Proxy, Response};
use url::Url;

use crate::error::MidmError;
use crate::models::ProxyTestResult;

const USER_AGENT: &str = "midm/0.1 (desktop video downloader)";

pub fn validate_video_url(raw: &str) -> Result<Url, MidmError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(MidmError::InvalidUrl("Bağlantı boş olamaz.".to_string()));
    }
    let parsed = Url::parse(trimmed)
        .map_err(|_| MidmError::InvalidUrl("Geçerli bir http/https bağlantısı girin.".to_string()))?;
    match parsed.scheme() {
        "http" | "https" => Ok(parsed),
        other => Err(MidmError::InvalidUrl(format!(
            "Desteklenmeyen protokol: {other}"
        ))),
    }
}

pub fn build_client(proxy_url: Option<&str>) -> Result<Client, MidmError> {
    let mut headers = header::HeaderMap::new();
    headers.insert(
        header::USER_AGENT,
        header::HeaderValue::from_static(USER_AGENT),
    );

    let mut builder = Client::builder()
        .default_headers(headers)
        .connect_timeout(Duration::from_secs(12))
        .read_timeout(Duration::from_secs(30))
        .pool_max_idle_per_host(3)
        .redirect(reqwest::redirect::Policy::limited(10));

    if let Some(raw_proxy) = proxy_url {
        let trimmed = raw_proxy.trim();
        if !trimmed.is_empty() {
            let proxy = Proxy::all(trimmed).map_err(|e| {
                MidmError::Proxy(format!("Geçersiz proxy adresi ({trimmed}): {e}"))
            })?;
            builder = builder.proxy(proxy);
        }
    }

    builder
        .build()
        .map_err(|e| MidmError::Network(format!("HTTP istemcisi oluşturulamadı: {e}")))
}

pub async fn test_proxy(proxy_url: &str) -> Result<ProxyTestResult, MidmError> {
    let trimmed = proxy_url.trim();
    if trimmed.is_empty() {
        return Err(MidmError::Proxy("Önce bir proxy adresi girin.".to_string()));
    }
    let parsed = Url::parse(trimmed).map_err(|_| {
        MidmError::Proxy(
            "Geçerli bir proxy adresi girin (ör. http://127.0.0.1:8080 veya socks5://127.0.0.1:1080)."
                .to_string(),
        )
    })?;
    if !matches!(parsed.scheme(), "http" | "https" | "socks5" | "socks5h") {
        return Err(MidmError::Proxy(format!(
            "Desteklenmeyen proxy türü: {}",
            parsed.scheme()
        )));
    }

    let client = build_client(Some(trimmed))?;
    let started = Instant::now();
    let res = tokio::time::timeout(
        Duration::from_secs(10),
        client.get("https://www.cloudflare.com/cdn-cgi/trace").send(),
    )
    .await
    .map_err(|_| MidmError::Proxy("Bağlantı zaman aşımına uğradı (10 sn).".to_string()))?
    .map_err(|e| MidmError::Proxy(format!("Proxy üzerinden bağlanılamadı: {e}")))?;

    let latency_ms = started.elapsed().as_millis() as u64;
    if res.status().is_success() {
        Ok(ProxyTestResult {
            ok: true,
            latency_ms,
            message: format!("Proxy bağlantısı başarılı ({latency_ms} ms)."),
        })
    } else {
        Ok(ProxyTestResult {
            ok: false,
            latency_ms,
            message: format!("Proxy yanıt verdi ancak HTTP {} döndü.", res.status().as_u16()),
        })
    }
}

pub async fn check_connectivity(target_url: &str, proxy_url: Option<&str>) -> bool {
    let Ok(client) = build_client(proxy_url) else {
        return false;
    };
    let check_url = Url::parse(target_url)
        .ok()
        .map(|u| {
            let mut origin = u.clone();
            origin.set_path("/");
            origin.set_query(None);
            origin.set_fragment(None);
            origin.to_string()
        })
        .unwrap_or_else(|| target_url.to_string());

    tokio::time::timeout(Duration::from_secs(4), client.head(&check_url).send())
        .await
        .map(|r| r.is_ok())
        .unwrap_or(false)
}

pub fn parse_retry_after(value: &str) -> Option<Duration> {
    let trimmed = value.trim();
    if let Ok(secs) = trimmed.parse::<u64>() {
        return Some(Duration::from_secs(secs.min(120)));
    }
    if let Ok(target) = httpdate::parse_http_date(trimmed) {
        if let Ok(delta) = target.duration_since(SystemTime::now()) {
            return Some(delta.min(Duration::from_secs(120)));
        }
    }
    None
}

pub fn is_transient_reqwest_error(err: &reqwest::Error) -> bool {
    err.is_connect() || err.is_timeout() || err.is_body() || err.is_request()
}

pub fn backoff_delay(attempt: u32, retry_after: Option<Duration>) -> Duration {
    if let Some(d) = retry_after {
        return d.max(Duration::from_millis(200));
    }
    let exp = 2u64.saturating_pow(attempt.min(5));
    Duration::from_millis((500 * exp).min(30_000))
}

pub fn extract_filename(url: &str, response: Option<&Response>, force_ext: Option<&str>) -> String {
    let mut name = response
        .and_then(|r| r.headers().get(header::CONTENT_DISPOSITION))
        .and_then(|v| v.to_str().ok())
        .and_then(parse_content_disposition_filename);

    if name.is_none() {
        if let Ok(parsed) = Url::parse(url) {
            if let Some(seg) = parsed.path_segments().and_then(|mut s| s.next_back()) {
                let decoded = percent_decode(seg);
                if !decoded.trim().is_empty() && decoded != "/" {
                    name = Some(decoded);
                }
            }
        }
    }

    let raw = name.unwrap_or_else(|| "video.mp4".to_string());
    let mut sanitized = sanitize_filename(&raw);
    if sanitized.is_empty() {
        sanitized = "video".to_string();
    }

    if let Some(ext) = force_ext {
        let lower = sanitized.to_lowercase();
        let dot_ext = format!(".{}", ext.trim_start_matches('.').to_lowercase());
        if lower.ends_with(".m3u8") || lower.ends_with(".m3u") {
            if let Some(stem) = sanitized.rsplit_once('.').map(|(s, _)| s) {
                sanitized = format!("{stem}{dot_ext}");
            }
        } else if !lower.ends_with(".mp4") && !lower.ends_with(".mkv") && !lower.ends_with(".webm") {
            sanitized = format!("{sanitized}{dot_ext}");
        }
    }

    sanitized
}

pub fn sanitize_filename(input: &str) -> String {
    let cleaned: String = input
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' | '\0'..='\x1f' => '_',
            _ => c,
        })
        .collect();
    cleaned.trim().trim_matches('.').to_string()
}

pub fn unique_save_path(dir: &std::path::Path, filename: &str) -> std::path::PathBuf {
    let candidate = dir.join(filename);
    if !candidate.exists() {
        return candidate;
    }
    let stem = candidate
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("video")
        .to_string();
    let ext = candidate
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| format!(".{e}"))
        .unwrap_or_default();

    for i in 1..1000 {
        let next = dir.join(format!("{stem} ({i}){ext}"));
        if !next.exists() {
            return next;
        }
    }
    dir.join(format!("{stem}-{}{ext}", uuid::Uuid::new_v4()))
}

fn parse_content_disposition_filename(header_val: &str) -> Option<String> {
    for part in header_val.split(';') {
        let p = part.trim();
        if let Some(rest) = p.strip_prefix("filename*=") {
            let trimmed = rest.trim().trim_matches('"');
            if let Some(idx) = trimmed.find("''") {
                return Some(percent_decode(&trimmed[idx + 2..]));
            }
            return Some(percent_decode(trimmed));
        }
    }
    for part in header_val.split(';') {
        let p = part.trim();
        if let Some(rest) = p.strip_prefix("filename=") {
            let trimmed = rest.trim().trim_matches('"');
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}
