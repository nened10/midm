<script lang="ts">
  import type { DownloadItem } from './types';
  import {
    calcPercent,
    formatBytes,
    formatEta,
    formatSpeed,
    statusLabel,
  } from './format';
  import Icons from './Icons.svelte';
  import ProgressBar from './ProgressBar.svelte';

  interface Props {
    items: DownloadItem[];
    etaMap: Record<string, number | null>;
    onPause: (id: string) => void;
    onResume: (id: string) => void;
    onRetry: (id: string) => void;
    onCancel: (id: string) => void;
  }

  let { items, etaMap, onPause, onResume, onRetry, onCancel }: Props = $props();
</script>

{#if items.length === 0}
  <div class="empty-state">
    <div class="empty-icon">
      <Icons name="download" size={28} stroke={1.8} />
    </div>
    <h2>Şu an aktif indirme yok</h2>
    <p>Yukarıdaki alana bir video (<code>.mp4</code>, <code>.mkv</code>, <code>.webm</code>) veya HLS (<code>.m3u8</code>) bağlantısı yapıştırıp başlayabilirsin.</p>
  </div>
{:else}
  <ul class="download-list">
    {#each items as item (item.id)}
      <li class="download-card card-enter">
        <div class="card-top">
          <div class={['file-badge', item.kind === 'hls' && 'hls']}>
            <Icons name={item.kind === 'hls' ? 'film' : 'download'} size={18} />
          </div>
          <div class="meta-main">
            <div class="title-row">
              <strong class="title" title={item.filename}>{item.filename}</strong>
              <span class="status-pill status-{item.status}">
                {#if item.status === 'waiting_network'}
                  <Icons name="wifi-off" size={13} />
                {:else if item.status === 'merging'}
                  <Icons name="loader" size={13} />
                {:else if item.status === 'failed'}
                  <Icons name="alert" size={13} />
                {/if}
                {statusLabel(item.status)}
              </span>
            </div>
            <p class="url" title={item.url}>{item.url}</p>
          </div>

          <div class="actions">
            {#if item.status === 'downloading' || item.status === 'queued'}
              <button
                type="button"
                class="btn-ghost"
                title="Duraklat"
                aria-label="Duraklat: {item.filename}"
                onclick={() => onPause(item.id)}
              >
                <Icons name="pause" size={17} />
              </button>
            {:else if item.status === 'paused' || item.status === 'waiting_network'}
              <button
                type="button"
                class="btn-ghost"
                title="Devam et"
                aria-label="Devam et: {item.filename}"
                onclick={() => onResume(item.id)}
              >
                <Icons name="play" size={17} />
              </button>
            {:else if item.status === 'failed'}
              <button
                type="button"
                class="btn-ghost"
                title="Yeniden dene"
                aria-label="Yeniden dene: {item.filename}"
                onclick={() => onRetry(item.id)}
              >
                <Icons name="retry" size={17} />
              </button>
            {/if}

            <button
              type="button"
              class="btn-ghost danger"
              title="İptal et"
              aria-label="İptal et: {item.filename}"
              onclick={() => onCancel(item.id)}
            >
              <Icons name="x" size={17} />
            </button>
          </div>
        </div>

        <ProgressBar
          percent={calcPercent(item)}
          status={item.status}
          label="{item.filename} indirme ilerlemesi"
        />

        <div class="card-stats">
          <div class="stats-left">
            <span class="stat-strong">
              {calcPercent(item) !== null
                ? `%${calcPercent(item)}`
                : item.status === 'merging'
                  ? 'Birleştiriliyor…'
                  : 'Hazırlanıyor…'}
            </span>
            <span class="dot">·</span>
            <span>
              {formatBytes(item.downloadedBytes)}
              {#if item.totalBytes} / {formatBytes(item.totalBytes)}{/if}
            </span>
            {#if item.kind === 'hls' && item.hlsTotalSegments > 0}
              <span class="dot">·</span>
              <span>{item.hlsDoneSegments}/{item.hlsTotalSegments} parça</span>
            {/if}
            {#if item.hlsVariantLabel}
              <span class="tag">{item.hlsVariantLabel}</span>
            {/if}
          </div>

          <div class="stats-right">
            {#if item.status === 'downloading'}
              <span class="speed-pill">{item.speedBps > 0 ? formatSpeed(item.speedBps) : 'Ölçülüyor…'}</span>
              <span class="eta-text">Kalan: {formatEta(etaMap[item.id] ?? null)}</span>
            {:else if item.retryCount > 0 && item.status !== 'failed'}
              <span>Deneme {item.retryCount}</span>
            {/if}
          </div>
        </div>

        {#if item.errorMessage}
          <p class={['error-note', item.status === 'waiting_network' && 'warn']}>
            {item.errorMessage}
          </p>
        {/if}
      </li>
    {/each}
  </ul>
{/if}

<style>
  .empty-state {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    text-align: center;
    padding: 64px 24px;
    border: 1.5px dashed var(--border);
    border-radius: 22px;
    background: var(--surface);
    color: var(--muted);
  }

  .empty-icon {
    width: 60px;
    height: 60px;
    border-radius: 20px;
    background: var(--accent-soft);
    color: var(--accent);
    display: grid;
    place-items: center;
    margin-bottom: 16px;
  }

  .empty-state h2 {
    font-size: 20px;
    color: var(--text);
    margin-bottom: 8px;
  }

  .empty-state p {
    max-width: 420px;
    margin: 0;
    font-size: 14px;
  }

  .empty-state code {
    font-family: ui-monospace, SFMono-Regular, monospace;
    font-size: 12.5px;
    background: var(--surface-soft);
    padding: 1px 6px;
    border-radius: 6px;
  }

  .download-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .download-card {
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 20px;
    padding: 18px 20px;
    box-shadow: var(--shadow);
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .card-top {
    display: flex;
    align-items: center;
    gap: 14px;
  }

  .file-badge {
    width: 42px;
    height: 42px;
    border-radius: 14px;
    background: var(--accent-soft);
    color: var(--accent);
    display: grid;
    place-items: center;
    flex-shrink: 0;
  }

  .file-badge.hls {
    background: var(--surface-soft);
    color: var(--text);
  }

  .meta-main {
    flex: 1;
    min-width: 0;
  }

  .title-row {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }

  .title {
    font-family: var(--font-heading);
    font-size: 16px;
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    max-width: 100%;
  }

  .url {
    margin: 2px 0 0;
    font-size: 12.5px;
    color: var(--muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .status-pill {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 12px;
    font-weight: 700;
    padding: 3px 10px;
    border-radius: 999px;
    background: var(--surface-soft);
    color: var(--muted);
  }

  .status-pill.status-downloading,
  .status-pill.status-merging {
    background: var(--accent-soft);
    color: var(--accent);
  }

  .status-pill.status-waiting_network,
  .status-pill.status-paused {
    background: var(--warn-soft);
    color: var(--warn);
  }

  .status-pill.status-failed {
    background: var(--danger-soft);
    color: var(--danger);
  }

  .actions {
    display: flex;
    align-items: center;
    gap: 4px;
    flex-shrink: 0;
  }

  .card-stats {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    font-size: 13px;
    color: var(--muted);
    flex-wrap: wrap;
  }

  .stats-left,
  .stats-right {
    display: flex;
    align-items: center;
    gap: 7px;
    flex-wrap: wrap;
  }

  .stat-strong {
    color: var(--text);
    font-weight: 800;
    font-variant-numeric: tabular-nums;
  }

  .dot {
    opacity: 0.5;
  }

  .speed-pill {
    background: var(--accent-soft);
    color: var(--accent);
    padding: 2px 9px;
    border-radius: 999px;
    font-size: 12px;
    font-weight: 800;
    font-variant-numeric: tabular-nums;
  }

  .eta-text {
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }

  .tag {
    background: var(--surface-soft);
    border: 1px solid var(--border);
    padding: 1px 8px;
    border-radius: 999px;
    font-size: 11.5px;
    font-weight: 700;
  }

  .error-note {
    margin: 0;
    padding: 9px 12px;
    border-radius: 12px;
    font-size: 13px;
    background: var(--danger-soft);
    color: var(--danger);
  }

  .error-note.warn {
    background: var(--warn-soft);
    color: var(--warn);
  }
</style>
