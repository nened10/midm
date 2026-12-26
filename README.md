# midm

**midm**, Windows ve macOS için sade, hızlı ve tek amaca yönelik bir masaüstü video indirme yöneticisidir. Tauri 2 (Rust), Svelte 5 + TypeScript, gömülü SQLite ve sidecar `ffmpeg` ile geliştirilmiştir.

## Özellikler

- **Doğrudan video ve HLS desteği:** `.mp4`, `.mkv`, `.webm` bağlantıları veya `.m3u8` (HLS) yayınları. HLS yayınlarda kalite (ve varsa ayrı ses akışı) seçilebilir.
- **DRM ve şifreleme uyarısı:** DRM korumalı veya şifrelenmiş yayınlar (`AES-128`, `SAMPLE-AES`, Widevine, FairPlay, PlayReady) desteklenmez; açık bir Türkçe uyarı gösterilir. Siteye özel kazıyıcı veya koruma atlatma içermez.
- **Diske akış ve kaldığı yerden devam:** Dosyanın tamamı belleğe alınmaz; doğrudan diske parça parça yazılır. HTTP `Range` (+ `If-Range`) desteği varsa kaldığı bayttan, HLS'te kaldığı segmentten devam eder. Sunucu `Range` isteğini yok sayıp `200` dönerse dosya bozulmasını önlemek için temiz şekilde baştan yazar.
- **Otomatik duraklatma ve yeniden bağlanma:** İnternet koparsa indirme *Bağlantı bekleniyor* durumuna geçer, bağlantı geldiğinde otomatik devam eder. Uygulama kapatılıp açılsa bile ilerleme SQLite'ta korunur.
- **Kuyruk yönetimi:** Varsayılan aynı anda 1 indirme (Ayarlar'dan en fazla 3). Duraklat, devam et, iptal et, yeniden dene.
- **Sunucuya nazik davranış:** Sınırlı eşzamanlı bağlantı (HLS segment başına en fazla 2), dinamik hız limiti (KB/sn), `429`/`503` yanıtlarında `Retry-After` başlığına uyma ve artan aralıklarla bekleme, sınırlı deneme sayısı.
- **İndirme geçmişi:** Ad, bağlantı, boyut, tarih ve durum bilgileri; arama, klasörde gösterme ve onaylı temizleme.
- **Proxy desteği:** HTTP / HTTPS / SOCKS5 proxy ayarı ve tek tıkla **Bağlantıyı test et** butonu.
- **Arayüz:** Türkçe, tek pencere, açık/koyu/sistem tema, uygulamaya gömülü **Fredoka** (başlıklar) ve **Nunito** (metin) fontları.

## Kurulum ve Geliştirme

### Gereksinimler

- [Node.js](https://nodejs.org/) 20+ (önerilen 22)
- [Rust](https://rustup.rs/) (stable)
- Platforma uygun `ffmpeg` ikili dosyası (HLS segment birleştirme için)
- **Windows:** Visual Studio C++ Build Tools ve WebView2 (Windows 10/11'de varsayılan olarak gelir)
- **macOS:** Xcode Command Line Tools (`xcode-select --install`)

### 1. Bağımlılıkları yükle

```bash
npm install
```

### 2. `ffmpeg` sidecar dosyasını yerleştir

Tauri 2 paketleme sırasında `src-tauri/binaries/` altında hedef platform adına (target triple) göre adlandırılmış `ffmpeg` dosyasını arar:

- **macOS Apple Silicon:** `src-tauri/binaries/ffmpeg-aarch64-apple-darwin`
- **macOS Intel:** `src-tauri/binaries/ffmpeg-x86_64-apple-darwin`
- **Windows (x64):** `src-tauri/binaries/ffmpeg-x86_64-pc-windows-msvc.exe`

macOS'ta hızlı geliştirme/test için:

```bash
mkdir -p src-tauri/binaries
ln -sf "$(which ffmpeg)" src-tauri/binaries/ffmpeg-$(rustc -vV | awk '/host:/ {print $2}')
```

> Not: Dağıtılacak `.dmg` paketleri için dinamik Homebrew kopyası yerine statik `ffmpeg` ikili dosyası kullanın (bkz. `.github/workflows/release.yml`).

### 3. Testleri çalıştır

```bash
npm run check
cargo test --manifest-path src-tauri/Cargo.toml
```

### 4. Uygulamayı geliştirme modunda başlat

```bash
npx tauri dev
```

## Paketleme (Build)

### Windows (NSIS kurulum sihirbazı `.exe`)

```bash
npx tauri build --target x86_64-pc-windows-msvc --bundles nsis
```

Çıktı: `src-tauri/target/x86_64-pc-windows-msvc/release/bundle/nsis/`

### macOS (`.dmg`)

Apple Silicon:

```bash
npx tauri build --target aarch64-apple-darwin --bundles dmg
```

Intel:

```bash
npx tauri build --target x86_64-apple-darwin --bundles dmg
```

Çıktı: `src-tauri/target/<hedef>/release/bundle/dmg/`

### GitHub Actions ile Otomatik Derleme

`.github/workflows/release.yml` dosyası her `main` push'unda, PR'da ve `v*` etiketinde üç hedefi otomatik derler:

- Windows x64 (NSIS `.exe`)
- macOS Apple Silicon (`.dmg`)
- macOS Intel (`.dmg`)

Bir sürüm yayınlamak için:

```bash
git tag v0.1.0
git push origin v0.1.0
```

## Klasör Yapısı

```text
midm/
├── .github/workflows/release.yml
├── src/                         # Svelte 5 + TypeScript arayüz
│   ├── main.ts
│   ├── app.css
│   ├── App.svelte
│   └── lib/
│       ├── api.ts
│       ├── format.ts
│       ├── types.ts
│       ├── Icons.svelte
│       ├── ProgressBar.svelte
│       ├── ActiveDownloads.svelte
│       ├── HistoryPanel.svelte
│       ├── SettingsPanel.svelte
│       └── QualityModal.svelte
└── src-tauri/                   # Rust arka uç (Tauri 2)
    ├── Cargo.toml
    ├── tauri.conf.json
    ├── capabilities/default.json
    ├── binaries/                # ffmpeg sidecar
    ├── icons/
    ├── src/
    │   ├── main.rs
    │   ├── lib.rs
    │   ├── error.rs
    │   ├── models.rs
    │   ├── db.rs
    │   ├── http.rs
    │   ├── throttle.rs
    │   ├── hls.rs
    │   ├── engine.rs
    │   └── queue.rs
    └── tests/
        └── engine_tests.rs
```
