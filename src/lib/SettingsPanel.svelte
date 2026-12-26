<script lang="ts">
  import type { ProxyTestResult, Settings } from './types';
  import { api } from './api';
  import Icons from './Icons.svelte';

  interface Props {
    settings: Settings;
    ffmpegReady: boolean;
    onSave: (next: Settings) => Promise<void>;
  }

  let { settings, ffmpegReady, onSave }: Props = $props();

  let draft = $state<Settings>({
    downloadDir: '',
    maxConcurrent: 1,
    speedLimitKbps: 0,
    proxyUrl: '',
    theme: 'system',
    maxRetries: 5,
  });

  let saving = $state(false);
  let savedHint = $state(false);
  let testingProxy = $state(false);
  let proxyResult = $state<ProxyTestResult | null>(null);
  let errorMsg = $state<string | null>(null);

  $effect(() => {
    draft = { ...settings };
  });

  async function pickDownloadDir() {
    const selected = await api.pickFolder(draft.downloadDir || undefined);
    if (selected) {
      draft.downloadDir = selected;
    }
  }

  async function handleSave(e: SubmitEvent) {
    e.preventDefault();
    saving = true;
    errorMsg = null;
    savedHint = false;
    try {
      await onSave({
        ...draft,
        maxConcurrent: Math.min(3, Math.max(1, Number(draft.maxConcurrent) || 1)),
        speedLimitKbps: Math.max(0, Number(draft.speedLimitKbps) || 0),
        maxRetries: Math.min(15, Math.max(1, Number(draft.maxRetries) || 5)),
        proxyUrl: draft.proxyUrl.trim(),
      });
      savedHint = true;
      setTimeout(() => (savedHint = false), 2500);
    } catch (err) {
      errorMsg = String(err);
    } finally {
      saving = false;
    }
  }

  async function runProxyTest() {
    testingProxy = true;
    proxyResult = null;
    errorMsg = null;
    try {
      proxyResult = await api.testProxy(draft.proxyUrl);
    } catch (err) {
      proxyResult = { ok: false, latencyMs: 0, message: String(err) };
    } finally {
      testingProxy = false;
    }
  }

  function applyThemePreview(theme: Settings['theme']) {
    draft.theme = theme;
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
</script>

<section class="panel card-enter" aria-label="Ayarlar">
  <div>
    <h2>Ayarlar</h2>
    <p class="panel-desc">İndirme davranışı, görünüm ve proxy tercihleri.</p>
  </div>

  <form class="settings-card" onsubmit={handleSave}>
    <div class="field-group">
      <span class="field-label">Tema</span>
      <div class="segmented" role="radiogroup" aria-label="Tema seçimi">
        <button
          type="button"
          class={[draft.theme === 'system' && 'active']}
          onclick={() => applyThemePreview('system')}
        >
          <Icons name="monitor" size={15} />
          Sistem
        </button>
        <button
          type="button"
          class={[draft.theme === 'light' && 'active']}
          onclick={() => applyThemePreview('light')}
        >
          <Icons name="sun" size={15} />
          Açık
        </button>
        <button
          type="button"
          class={[draft.theme === 'dark' && 'active']}
          onclick={() => applyThemePreview('dark')}
        >
          <Icons name="moon" size={15} />
          Koyu
        </button>
      </div>
    </div>

    <div class="field-group">
      <label class="field-label" for="download-dir">İndirme klasörü</label>
      <div class="inline-control">
        <input
          id="download-dir"
          type="text"
          class="text-input grow"
          bind:value={draft.downloadDir}
        />
        <button type="button" class="btn btn-soft" onclick={pickDownloadDir}>
          <Icons name="folder" size={15} />
          Seç
        </button>
      </div>
    </div>

    <div class="grid-two">
      <div class="field-group">
        <label class="field-label" for="max-concurrent">Aynı anda indirme</label>
        <select
          id="max-concurrent"
          class="text-input"
          bind:value={draft.maxConcurrent}
        >
          <option value={1}>1 (önerilen)</option>
          <option value={2}>2</option>
          <option value={3}>3 (en fazla)</option>
        </select>
      </div>

      <div class="field-group">
        <label class="field-label" for="max-retries">Deneme sayısı</label>
        <input
          id="max-retries"
          type="number"
          min={1}
          max={15}
          class="text-input"
          bind:value={draft.maxRetries}
        />
      </div>
    </div>

    <div class="field-group">
      <label class="field-label" for="speed-limit">
        Hız limiti (KB/sn)
        <span class="hint">— 0 bırakırsan sınırsız</span>
      </label>
      <input
        id="speed-limit"
        type="number"
        min={0}
        step={100}
        class="text-input"
        bind:value={draft.speedLimitKbps}
      />
    </div>

    <div class="field-group">
      <label class="field-label" for="proxy-url">
        Proxy (HTTP / SOCKS5)
        <span class="hint">— isteğe bağlı</span>
      </label>
      <div class="inline-control">
        <input
          id="proxy-url"
          type="text"
          class="text-input grow"
          placeholder="http://127.0.0.1:8080 veya socks5://127.0.0.1:1080"
          bind:value={draft.proxyUrl}
        />
        <button
          type="button"
          class="btn btn-soft"
          disabled={testingProxy || !draft.proxyUrl.trim()}
          onclick={runProxyTest}
        >
          {#if testingProxy}
            <Icons name="loader" size={15} />
          {:else}
            <Icons name="link" size={15} />
          {/if}
          Bağlantıyı test et
        </button>
      </div>
      {#if proxyResult}
        <p class={['feedback', proxyResult.ok ? 'ok' : 'err']}>
          {proxyResult.message}
        </p>
      {/if}
    </div>

    <div class="footer-row">
      <div class={['ffmpeg-status', ffmpegReady && 'ready']}>
        <Icons name={ffmpegReady ? 'check' : 'alert'} size={14} />
        <span>
          {ffmpegReady
            ? 'ffmpeg hazır (HLS birleştirme etkin)'
            : 'ffmpeg bulunamadı — HLS birleştirme için sidecar ekleyin'}
        </span>
      </div>

      <div class="save-area">
        {#if savedHint}
          <span class="saved-badge" role="status">
            <Icons name="check" size={14} />
            Kaydedildi
          </span>
        {/if}
        <button type="submit" class="btn btn-primary" disabled={saving}>
          {saving ? 'Kaydediliyor...' : 'Ayarları kaydet'}
        </button>
      </div>
    </div>

    {#if errorMsg}
      <p class="feedback err" role="alert">{errorMsg}</p>
    {/if}
  </form>
</section>

<style>
  .panel {
    display: flex;
    flex-direction: column;
    gap: 18px;
  }

  h2 {
    font-size: 22px;
  }

  .panel-desc {
    margin: 2px 0 0;
    color: var(--muted);
    font-size: 13.5px;
  }

  .settings-card {
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 22px;
    padding: 24px;
    box-shadow: var(--shadow);
    display: flex;
    flex-direction: column;
    gap: 20px;
  }

  .field-group {
    display: flex;
    flex-direction: column;
    gap: 7px;
  }

  .field-label {
    font-size: 13.5px;
    font-weight: 700;
  }

  .hint {
    font-weight: 500;
    color: var(--muted);
    font-size: 12.5px;
  }

  .grid-two {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(190px, 1fr));
    gap: 14px;
  }

  .inline-control {
    display: flex;
    gap: 10px;
    flex-wrap: wrap;
  }

  .grow {
    flex: 1;
    min-width: 220px;
  }

  .text-input {
    padding: 10px 14px;
    border-radius: 13px;
    border: 1px solid var(--border);
    background: var(--surface-soft);
    outline: none;
    transition: border-color 0.15s ease;
  }

  .text-input:focus {
    border-color: var(--accent);
  }

  .segmented {
    display: inline-flex;
    background: var(--surface-soft);
    border: 1px solid var(--border);
    border-radius: 14px;
    padding: 4px;
    gap: 4px;
    width: fit-content;
  }

  .segmented button {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    border: 0;
    background: transparent;
    padding: 7px 14px;
    border-radius: 10px;
    font-weight: 700;
    font-size: 13.5px;
    color: var(--muted);
    transition: background-color 0.15s ease, color 0.15s ease;
  }

  .segmented button.active {
    background: var(--surface);
    color: var(--accent);
    box-shadow: var(--shadow);
  }

  .feedback {
    margin: 0;
    padding: 8px 12px;
    border-radius: 11px;
    font-size: 13px;
  }

  .feedback.ok {
    background: var(--success-soft);
    color: var(--success);
  }

  .feedback.err {
    background: var(--danger-soft);
    color: var(--danger);
  }

  .footer-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 14px;
    padding-top: 10px;
    border-top: 1px solid var(--border);
    flex-wrap: wrap;
  }

  .ffmpeg-status {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12.5px;
    color: var(--warn);
    font-weight: 600;
  }

  .ffmpeg-status.ready {
    color: var(--success);
  }

  .save-area {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .saved-badge {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 13px;
    font-weight: 700;
    color: var(--success);
  }
</style>
