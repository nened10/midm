import type { DownloadItem, DownloadStatus } from './types';

export function formatBytes(bytes: number | null | undefined): string {
  if (bytes == null || !Number.isFinite(bytes) || bytes < 0) return '—';
  if (bytes < 1024) return `${bytes} B`;
  const units = ['KB', 'MB', 'GB', 'TB'];
  let val = bytes / 1024;
  let idx = 0;
  while (val >= 1024 && idx < units.length - 1) {
    val /= 1024;
    idx++;
  }
  return `${val.toLocaleString('tr-TR', { maximumFractionDigits: val >= 100 ? 0 : 1 })} ${units[idx]}`;
}

export function formatSpeed(bps: number): string {
  if (!Number.isFinite(bps) || bps <= 0) return '0 B/sn';
  return `${formatBytes(bps)}/sn`;
}

export function formatEta(seconds: number | null | undefined): string {
  if (seconds == null || !Number.isFinite(seconds) || seconds < 0) return 'Hesaplanıyor…';
  if (seconds < 1) return '1 sn';
  const s = Math.floor(seconds);
  if (s < 60) return `${s} sn`;
  const m = Math.floor(s / 60);
  const remS = s % 60;
  if (m < 60) return remS > 0 ? `${m} dk ${remS} sn` : `${m} dk`;
  const h = Math.floor(m / 60);
  const remM = m % 60;
  return `${h} sa ${remM} dk`;
}

export function formatDate(iso: string | null | undefined): string {
  if (!iso) return '—';
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return '—';
  return new Intl.DateTimeFormat('tr-TR', {
    day: '2-digit',
    month: 'short',
    year: 'numeric',
    hour: '2-digit',
    minute: '2-digit',
  }).format(date);
}

export function statusLabel(status: DownloadStatus): string {
  switch (status) {
    case 'queued':
      return 'Kuyrukta';
    case 'downloading':
      return 'İndiriliyor';
    case 'merging':
      return 'Birleştiriliyor';
    case 'paused':
      return 'Duraklatıldı';
    case 'waiting_network':
      return 'Bağlantı bekleniyor';
    case 'completed':
      return 'Tamamlandı';
    case 'failed':
      return 'Başarısız';
    case 'cancelled':
      return 'İptal edildi';
  }
}

export function calcPercent(item: DownloadItem): number | null {
  if (item.status === 'completed') return 100;
  if (item.kind === 'hls' && item.hlsTotalSegments > 0) {
    return Math.min(100, Math.round((item.hlsDoneSegments / item.hlsTotalSegments) * 100));
  }
  if (item.totalBytes && item.totalBytes > 0) {
    return Math.min(100, Math.round((item.downloadedBytes / item.totalBytes) * 100));
  }
  return null;
}

export function isActiveStatus(status: DownloadStatus): boolean {
  return (
    status === 'queued' ||
    status === 'downloading' ||
    status === 'merging' ||
    status === 'paused' ||
    status === 'waiting_network' ||
    status === 'failed'
  );
}
