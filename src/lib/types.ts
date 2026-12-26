export type DownloadKind = 'direct' | 'hls';

export type DownloadStatus =
  | 'queued'
  | 'downloading'
  | 'merging'
  | 'paused'
  | 'waiting_network'
  | 'completed'
  | 'failed'
  | 'cancelled';

export interface DownloadItem {
  id: string;
  url: string;
  title: string;
  filename: string;
  savePath: string;
  tempPath: string;
  kind: DownloadKind;
  status: DownloadStatus;
  downloadedBytes: number;
  totalBytes: number | null;
  acceptRanges: boolean;
  etag: string | null;
  lastModified: string | null;
  hlsTotalSegments: number;
  hlsDoneSegments: number;
  hlsVariantLabel: string | null;
  hlsAudioUrl: string | null;
  errorMessage: string | null;
  retryCount: number;
  speedBps: number;
  createdAt: string;
  updatedAt: string;
  completedAt: string | null;
}

export interface HlsVariant {
  url: string;
  label: string;
  resolution: string | null;
  width: number | null;
  height: number | null;
  bandwidth: number;
  codecs: string | null;
  audioUrl: string | null;
}

export interface ProbeResult {
  url: string;
  title: string;
  filename: string;
  kind: DownloadKind;
  totalBytes: number | null;
  acceptRanges: boolean;
  contentType: string | null;
  isDrm: boolean;
  drmReason: string | null;
  variants: HlsVariant[];
}

export interface Settings {
  downloadDir: string;
  maxConcurrent: number;
  speedLimitKbps: number;
  proxyUrl: string;
  theme: 'system' | 'light' | 'dark';
  maxRetries: number;
}

export interface EnqueueRequest {
  url: string;
  title?: string;
  filename?: string;
  kind: DownloadKind;
  variantUrl?: string;
  variantLabel?: string;
  audioUrl?: string;
}

export interface ProxyTestResult {
  ok: boolean;
  latencyMs: number;
  message: string;
}

export interface ProgressEvent {
  item: DownloadItem;
  etaSeconds: number | null;
}
