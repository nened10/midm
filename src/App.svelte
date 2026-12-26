<script lang="ts">
  import { onMount } from 'svelte';
  import { api } from './lib/api';
  import { isActiveStatus } from './lib/format';
  import type {
    DownloadItem,
    HlsTrack,
    HlsVariant,
    ProbeResult,
    Settings,
  } from './lib/types';
  import Icons from './lib/Icons.svelte';
  import ActiveDownloads from './lib/ActiveDownloads.svelte';
  import HistoryPanel from './lib/HistoryPanel.svelte';
  import SettingsPanel from './lib/SettingsPanel.svelte';
  import QualityModal from './lib/QualityModal.svelte';

  type View = 'active' | 'history' | 'settings';

  let activeView = $state<View>('active');
  let urlInput = $state('');
  let probing = $state(false);
  let banner = $state<{ kind: 'error' | 'drm' | 'info'; text: string } | null>(null);

  let downloads = $state<DownloadItem[]>([]);
  let etaMap = $state<Record<string, number | null>>({});
  let historyItems = $state<DownloadItem[]>([]);
  let historySearch = $state('');
  let ffmpegReady = $state(true);

  let settings = $state<Settings>({
    downloadDir: '',
    maxConcurrent: 1,
    speedLimitKbps: 0,
    proxyUrl: '',
    theme: 'system',
    maxRetries: 5,
  });

  let pendingProbe = $state<ProbeResult | null>(null);

  const activeItems = $derived(downloads.filter((d) => isActiveStatus(d.status)));
  const activeCount = $derived(
    downloads.filter(
      (d) => d.status === 'downloading' || d.status === 'queued' || d.status === 'merging'
    ).length
  );

  function applyTheme(theme: Settings['theme']) {
    const meta = document.querySelector('meta[name="color-scheme"]');
    if (meta) {
      meta.setAttribute('content', theme === 'system' ? 'light dark' : theme);
    }
    try {
      if (theme === 'system') {
        localStorage.removeItem('midm-theme');
      } else {
        localStorage.setItem('midm-theme', theme);
      }
    } catch {
      // yoksay
    }
  }

  async function loadHistory(query = historySearch) {
    try {
      historyItems = await api.listHistory(query);
    } catch (e) {
      banner = { kind: 'error', text: String(e) };
    }
  }

  async function refreshAll() {
    const [list, loadedSettings, hasFfmpeg] = await Promise.all([
      api.listDownloads(),
      api.getSettings(),
      api.ffmpegAvailable(),
    ]);
    downloads = list;
    settings = loadedSettings;
    ffmpegReady = hasFfmpeg;
    applyTheme(loadedSettings.theme);
    await loadHistory('');
  }

  onMount(() => {
    let unlisten: (() => void) | undefined;

    void refreshAll().catch((e) => {
      banner = { kind: 'error', text: `Başlangıç verileri yüklenemedi: ${String(e)}` };
    });

    void api
      .onProgress(({ item, etaSeconds }) => {
        const idx = downloads.findIndex((d) => d.id === item.id);
        if (idx >= 0) {
          downloads[idx] = item;
        } else {
          downloads = [item, ...downloads];
        }
        etaMap[item.id] = etaSeconds;

        if (
          item.status === 'completed' ||
          item.status === 'failed' ||
          item.status === 'cancelled'
        ) {
          void loadHistory(historySearch);
        }
      })
      .then((fn) => {
        unlisten = fn;
      });

    return () => {
      unlisten?.();
    };
  });

  async function handleSubmitUrl(e: SubmitEvent) {
    e.preventDefault();
    const raw = urlInput.trim();
    if (!raw) return;

    probing = true;
    banner = null;
    try {
      const probe = await api.probeUrl(raw);
      if (probe.isDrm) {
        banner = {
          kind: 'drm',
          text: `Bu yayın DRM veya şifreleme korumalı (${probe.drmReason ?? 'bilinmeyen koruma'}). midm koruma atlatma işlemi yapmaz; lütfen korumasız bir bağlantı deneyin.`,
        };
        return;
      }

      if (
        probe.kind === 'hls' &&
        (probe.variants.length > 1 ||
          probe.audioTracks.length > 1 ||
          probe.subtitleTracks.length > 0)
      ) {
        pendingProbe = probe;
        return;
      }

      const first = probe.variants[0];
      await api.enqueueDownload({
        url: probe.url,
        title: probe.title,
        filename: probe.filename,
        kind: probe.kind,
        variantUrl: first?.url,
        variantLabel: first?.label,
        audioUrl: first?.audioUrl ?? undefined,
        subtitles: [],
      });
      urlInput = '';
      activeView = 'active';
    } catch (err) {
      banner = { kind: 'error', text: String(err) };
    } finally {
      probing = false;
    }
  }

  async function handleSelectVariant(
    variant: HlsVariant,
    filename: string,
    audioUrl: string | undefined,
    subtitles: HlsTrack[]
  ) {
    if (!pendingProbe) return;
    const probe = pendingProbe;
    pendingProbe = null;
    try {
      await api.enqueueDownload({
        url: probe.url,
        title: filename,
        filename,
        kind: 'hls',
        variantUrl: variant.url,
        variantLabel: variant.label,
        audioUrl,
        subtitles,
      });
      urlInput = '';
      activeView = 'active';
    } catch (err) {
      banner = { kind: 'error', text: String(err) };
    }
  }

  async function pasteClipboard() {
    try {
      const text = await navigator.clipboard.readText();
      if (text) urlInput = text.trim();
    } catch {
      banner = { kind: 'info', text: 'Panodan yapıştırma izni alınamadı; Ctrl/Cmd+V kullanabilirsin.' };
    }
  }

  async function handleSaveSettings(next: Settings) {
    const saved = await api.saveSettings(next);
    settings = saved;
    applyTheme(saved.theme);
  }

  async function handleClearHistory() {
    await api.clearHistory();
    await loadHistory(historySearch);
  }

  async function handleAction(fn: () => Promise<unknown>) {
    try {
      await fn();
    } catch (err) {
      banner = { kind: 'error', text: String(err) };
    }
  }
</script>

<div class="shell">
  <aside class="sidebar" aria-label="Ana menü">
    <div class="brand">
      <div class="brand-mark">
        <Icons name="download" size={20} stroke={2.4} />
      </div>
      <div class="brand-text">
        <span class="brand-name">midm</span>
        <span class="brand-sub">video indirici</span>
      </div>
    </div>

    <nav class="nav">
      <button
        type="button"
        class={['nav-item', activeView === 'active' && 'active']}
        onclick={() => (activeView = 'active')}
      >
        <Icons name="activity" size={18} />
        <span>İndirmeler</span>
        {#if activeCount > 0}
          <span class="nav-count">{activeCount}</span>
        {/if}
      </button>

      <button
        type="button"
        class={['nav-item', activeView === 'history' && 'active']}
        onclick={() => {
          activeView = 'history';
          void loadHistory(historySearch);
        }}
      >
        <Icons name="clock" size={18} />
        <span>Geçmiş</span>
      </button>

      <button
        type="button"
        class={['nav-item', activeView === 'settings' && 'active']}
        onclick={() => (activeView = 'settings')}
      >
        <Icons name="sliders" size={18} />
        <span>Ayarlar</span>
      </button>
    </nav>

    <div class="sidebar-footer">
      <button
        type="button"
        class="folder-shortcut"
        onclick={() => settings.downloadDir && void api.openFolder(settings.downloadDir)}
        title={settings.downloadDir}
      >
        <Icons name="folder" size={16} />
        <span>İndirme klasörünü aç</span>
      </button>
    </div>
  </aside>

  <main class="workspace">
    <header class="top-bar">
      <form class="url-form" onsubmit={handleSubmitUrl}>
        <div class="url-input-wrap">
          <Icons name="link" size={17} />
          <input
            type="url"
            bind:value={urlInput}
            placeholder="Video veya altyazı bağlantısı (.mp4, .mkv, .webm, .m3u8, .srt, .vtt)"
            aria-label="Video bağlantısı"
            disabled={probing}
          />
          {#if urlInput}
            <button
              type="button"
              class="input-icon-btn"
              title="Temizle"
              aria-label="Bağlantıyı temizle"
              onclick={() => (urlInput = '')}
            >
              <Icons name="x" size={15} />
            </button>
          {:else}
            <button
              type="button"
              class="input-icon-btn"
              title="Yapıştır"
              aria-label="Panodan yapıştır"
              onclick={pasteClipboard}
            >
              <Icons name="paste" size={15} />
            </button>
          {/if}
        </div>

        <button
          type="submit"
          class="btn btn-primary submit-btn"
          disabled={probing || !urlInput.trim()}
        >
          {#if probing}
            <Icons name="loader" size={16} />
            Kontrol ediliyor
          {:else}
            <Icons name="download" size={16} />
            İndir
          {/if}
        </button>
      </form>

      {#if banner}
        <div class="banner banner-{banner.kind}" role="alert">
          <Icons
            name={banner.kind === 'drm' ? 'shield-alert' : 'alert'}
            size={18}
          />
          <span>{banner.text}</span>
          <button
            type="button"
            class="btn-ghost"
            aria-label="Uyarıyı kapat"
            onclick={() => (banner = null)}
          >
            <Icons name="x" size={15} />
          </button>
        </div>
      {/if}
    </header>

    <div class="content">
      {#if activeView === 'active'}
        <section class="section-head">
          <h1>Aktif indirmeler</h1>
          <span class="subtle-count">{activeItems.length} kayıt</span>
        </section>
        <ActiveDownloads
          items={activeItems}
          {etaMap}
          onPause={(id) => void handleAction(() => api.pauseDownload(id))}
          onResume={(id) => void handleAction(() => api.resumeDownload(id))}
          onRetry={(id) => void handleAction(() => api.retryDownload(id))}
          onCancel={(id) => void handleAction(() => api.cancelDownload(id))}
        />
      {:else if activeView === 'history'}
        <HistoryPanel
          items={historyItems}
          searchQuery={historySearch}
          onSearchChange={(q) => {
            historySearch = q;
            void loadHistory(q);
          }}
          onClearHistory={() => void handleAction(handleClearHistory)}
          onRetry={(id) =>
            void handleAction(async () => {
              await api.retryDownload(id);
              activeView = 'active';
              await loadHistory(historySearch);
            })}
          onError={(msg) => (banner = { kind: 'error', text: msg })}
        />
      {:else}
        <SettingsPanel {settings} {ffmpegReady} onSave={handleSaveSettings} />
      {/if}
    </div>
  </main>
</div>

<QualityModal
  probe={pendingProbe}
  onSelect={(v, name, audioUrl, subs) =>
    void handleSelectVariant(v, name, audioUrl, subs)}
  onClose={() => (pendingProbe = null)}
/>

<style>
  .shell {
    display: grid;
    grid-template-columns: 224px minmax(0, 1fr);
    height: 100%;
    overflow: hidden;
  }

  .sidebar {
    background: var(--sidebar);
    border-right: 1px solid var(--border);
    padding: 24px 16px 18px;
    display: flex;
    flex-direction: column;
    gap: 28px;
  }

  .brand {
    display: flex;
    align-items: center;
    gap: 11px;
    padding: 0 6px;
  }

  .brand-mark {
    width: 38px;
    height: 38px;
    border-radius: 13px;
    background: linear-gradient(135deg, #28a6a0, #4b86d6);
    color: #fff;
    display: grid;
    place-items: center;
    box-shadow: 0 4px 12px rgb(32 140 135 / 0.28);
  }

  .brand-text {
    display: flex;
    flex-direction: column;
    line-height: 1.05;
  }

  .brand-name {
    font-family: var(--font-heading);
    font-size: 22px;
    font-weight: 700;
    letter-spacing: -0.02em;
  }

  .brand-sub {
    font-size: 11.5px;
    color: var(--muted);
    font-weight: 600;
  }

  .nav {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .nav-item {
    display: flex;
    align-items: center;
    gap: 11px;
    border: 0;
    background: transparent;
    padding: 11px 13px;
    border-radius: 14px;
    font-weight: 700;
    font-size: 14px;
    color: var(--muted);
    text-align: left;
    transition: background-color 0.15s ease, color 0.15s ease;
  }

  .nav-item:hover {
    background: var(--surface-soft);
    color: var(--text);
  }

  .nav-item.active {
    background: var(--surface);
    color: var(--accent);
    box-shadow: var(--shadow);
  }

  .nav-count {
    margin-left: auto;
    background: var(--accent-soft);
    color: var(--accent);
    font-size: 12px;
    font-weight: 800;
    padding: 1px 8px;
    border-radius: 999px;
  }

  .sidebar-footer {
    margin-top: auto;
  }

  .folder-shortcut {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 9px;
    border: 1px solid var(--border);
    background: var(--surface);
    color: var(--muted);
    padding: 10px 12px;
    border-radius: 13px;
    font-size: 13px;
    font-weight: 700;
    transition: color 0.15s ease, border-color 0.15s ease;
  }

  .folder-shortcut:hover {
    color: var(--accent);
    border-color: var(--accent);
  }

  .workspace {
    display: flex;
    flex-direction: column;
    min-width: 0;
    height: 100%;
    overflow: hidden;
  }

  .top-bar {
    padding: 22px 28px 16px;
    display: flex;
    flex-direction: column;
    gap: 12px;
    border-bottom: 1px solid var(--border);
    background: var(--bg);
  }

  .url-form {
    display: flex;
    gap: 10px;
    align-items: center;
  }

  .url-input-wrap {
    flex: 1;
    display: flex;
    align-items: center;
    gap: 10px;
    background: var(--surface);
    border: 1.5px solid var(--border);
    border-radius: 16px;
    padding: 0 10px 0 15px;
    color: var(--muted);
    box-shadow: var(--shadow);
    transition: border-color 0.15s ease;
  }

  .url-input-wrap:focus-within {
    border-color: var(--accent);
    color: var(--accent);
  }

  .url-input-wrap input {
    flex: 1;
    border: 0;
    background: transparent;
    padding: 13px 0;
    outline: none;
    color: var(--text);
    font-size: 14.5px;
    min-width: 0;
  }

  .input-icon-btn {
    border: 0;
    background: transparent;
    color: var(--muted);
    padding: 6px;
    border-radius: 9px;
    display: grid;
    place-items: center;
  }

  .input-icon-btn:hover {
    background: var(--surface-soft);
    color: var(--text);
  }

  .submit-btn {
    padding: 13px 22px;
    border-radius: 16px;
    white-space: nowrap;
  }

  .banner {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 11px 14px;
    border-radius: 14px;
    font-size: 13.5px;
    font-weight: 600;
    animation: midm-fade-up 0.2s ease-out;
  }

  .banner span {
    flex: 1;
  }

  .banner-error {
    background: var(--danger-soft);
    color: var(--danger);
  }

  .banner-drm {
    background: var(--warn-soft);
    color: var(--warn);
  }

  .banner-info {
    background: var(--accent-soft);
    color: var(--accent);
  }

  .content {
    flex: 1;
    overflow-y: auto;
    padding: 24px 28px 32px;
    display: flex;
    flex-direction: column;
    gap: 18px;
  }

  .section-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 12px;
  }

  .section-head h1 {
    font-size: 22px;
  }

  .subtle-count {
    font-size: 13px;
    font-weight: 700;
    color: var(--muted);
  }

  @media (max-width: 760px) {
    .shell {
      grid-template-columns: 1fr;
    }
    .sidebar {
      flex-direction: row;
      align-items: center;
      padding: 12px 16px;
      gap: 12px;
    }
    .nav {
      flex-direction: row;
      margin-left: auto;
    }
    .sidebar-footer {
      display: none;
    }
  }
</style>
