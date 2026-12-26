use serde::Serialize;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum MidmError {
    #[error("Geçersiz video bağlantısı: {0}")]
    InvalidUrl(String),

    #[error("Bu yayın DRM veya şifreleme korumalı olduğu için desteklenmiyor ({0}). midm koruma atlatma işlemi yapmaz.")]
    DrmProtected(String),

    #[error("İnternet bağlantısı kesildi veya sunucuya ulaşılamadı: {0}")]
    Network(String),

    #[error("Sunucu hata döndürdü (HTTP {status}): {message}")]
    HttpStatus { status: u16, message: String },

    #[error("Maksimum deneme sayısına ulaşıldı: {0}")]
    MaxRetries(String),

    #[error("Proxy bağlantısı başarısız: {0}")]
    Proxy(String),

    #[error("ffmpeg bulunamadı veya birleştirme başarısız oldu: {0}")]
    Ffmpeg(String),

    #[error("Manifest okunamadı: {0}")]
    Parse(String),

    #[error("Dosya işlemi başarısız: {0}")]
    Io(#[from] std::io::Error),

    #[error("Veritabanı hatası: {0}")]
    Db(#[from] rusqlite::Error),

    #[error("İndirme kaydı bulunamadı: {0}")]
    NotFound(String),

    #[error("İndirme duraklatıldı")]
    Paused,

    #[error("İndirme iptal edildi")]
    Cancelled,
}

impl MidmError {
    pub fn is_network_error(&self) -> bool {
        matches!(self, MidmError::Network(_))
    }

    pub fn is_drm(&self) -> bool {
        matches!(self, MidmError::DrmProtected(_))
    }
}

impl Serialize for MidmError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}
