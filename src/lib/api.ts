import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { open } from '@tauri-apps/plugin-dialog';
import { revealItemInDir, openPath } from '@tauri-apps/plugin-opener';
import type {
  DownloadItem,
  EnqueueRequest,
  ProbeResult,
  ProgressEvent,
  ProxyTestResult,
  Settings,
} from './types';

export const api = {
  probeUrl: (url: string) => invoke<ProbeResult>('probe_url', { url }),
  enqueueDownload: (req: EnqueueRequest) => invoke<DownloadItem>('enqueue_download', { req }),
  pauseDownload: (id: string) => invoke<DownloadItem>('pause_download', { id }),
  resumeDownload: (id: string) => invoke<DownloadItem>('resume_download', { id }),
  retryDownload: (id: string) => invoke<DownloadItem>('retry_download', { id }),
  cancelDownload: (id: string) => invoke<DownloadItem>('cancel_download', { id }),
  listDownloads: () => invoke<DownloadItem[]>('list_downloads'),
  listHistory: (query?: string) => invoke<DownloadItem[]>('list_history', { query: query ?? null }),
  clearHistory: () => invoke<number>('clear_history'),
  deleteDownload: (id: string) => invoke<void>('delete_download', { id }),
  getSettings: () => invoke<Settings>('get_settings'),
  saveSettings: (settings: Settings) => invoke<Settings>('save_settings', { settings }),
  testProxy: (proxyUrl: string) => invoke<ProxyTestResult>('test_proxy', { proxyUrl }),
  ffmpegAvailable: () => invoke<boolean>('ffmpeg_available'),

  onProgress: (handler: (event: ProgressEvent) => void): Promise<UnlistenFn> =>
    listen<ProgressEvent>('download-progress', (evt) => handler(evt.payload)),

  pickFolder: async (defaultPath?: string): Promise<string | null> => {
    const selected = await open({
      directory: true,
      multiple: false,
      defaultPath,
      title: 'İndirme klasörünü seç',
    });
    return typeof selected === 'string' ? selected : null;
  },

  revealInFolder: (path: string) => revealItemInDir(path),
  openFolder: (path: string) => openPath(path),
};
