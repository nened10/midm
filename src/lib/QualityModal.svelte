<script lang="ts">
  import type { HlsTrack, HlsVariant, ProbeResult } from './types';
  import Icons from './Icons.svelte';

  interface Props {
    probe: ProbeResult | null;
    onSelect: (
      variant: HlsVariant,
      filename: string,
      audioUrl: string | undefined,
      subtitles: HlsTrack[]
    ) => void;
    onClose: () => void;
  }

  let { probe, onSelect, onClose }: Props = $props();

  let dialogEl: HTMLDialogElement | undefined = $state();
  let selectedUrl = $state('');
  let selectedAudioUrl = $state('');
  let selectedSubUrls = $state<string[]>([]);
  let filename = $state('');

  $effect(() => {
    if (probe && dialogEl && !dialogEl.open) {
      const firstVariant = probe.variants[0];
      selectedUrl = firstVariant?.url ?? '';
      const defaultAudio =
        probe.audioTracks.find((a) => a.isDefault) ?? probe.audioTracks[0];
      selectedAudioUrl = defaultAudio?.url ?? firstVariant?.audioUrl ?? '';
      selectedSubUrls = probe.subtitleTracks
        .filter((s) => s.isDefault)
        .map((s) => s.url);
      filename = probe.filename;
      dialogEl.showModal();
    } else if (!probe && dialogEl?.open) {
      dialogEl.close();
    }
  });

  function toggleSubtitle(url: string) {
    if (selectedSubUrls.includes(url)) {
      selectedSubUrls = selectedSubUrls.filter((u) => u !== url);
    } else {
      selectedSubUrls = [...selectedSubUrls, url];
    }
  }

  function handleClose() {
    if (dialogEl) dialogEl.returnValue = '';
    onClose();
  }

  function handleSubmit(e: SubmitEvent) {
    e.preventDefault();
    if (!probe) return;
    const chosen = probe.variants.find((v) => v.url === selectedUrl) ?? probe.variants[0];
    if (!chosen) return;
    const chosenAudio =
      probe.audioTracks.length > 0
        ? selectedAudioUrl || undefined
        : chosen.audioUrl ?? undefined;
    const chosenSubs = probe.subtitleTracks.filter((s) =>
      selectedSubUrls.includes(s.url)
    );
    onSelect(chosen, filename.trim() || probe.filename, chosenAudio, chosenSubs);
  }
</script>

<dialog
  bind:this={dialogEl}
  aria-labelledby="quality-modal-title"
  onclose={handleClose}
>
  {#if probe}
    <form class="modal-body" onsubmit={handleSubmit}>
      <div class="modal-head">
        <div class="head-icon">
          <Icons name="film" size={20} />
        </div>
        <div>
          <h1 id="quality-modal-title">Kalite, ses ve altyazı</h1>
          <p class="subtitle">HLS yayınında bulunan seçenekleri belirle.</p>
        </div>
      </div>

      <label class="field">
        <span class="field-label">Dosya adı</span>
        <input
          type="text"
          class="text-input"
          bind:value={filename}
          placeholder="video.mp4"
        />
      </label>

      {#if probe.variants.length > 0}
        <div class="section">
          <span class="field-label">Video kalitesi</span>
          <div class="variant-list" role="radiogroup" aria-label="Video kalitesi">
            {#each probe.variants as v (v.url)}
              <label class={['variant-option', selectedUrl === v.url && 'selected']}>
                <input
                  type="radio"
                  name="hls-variant"
                  value={v.url}
                  bind:group={selectedUrl}
                />
                <div class="variant-info">
                  <strong>{v.label}</strong>
                  <span class="variant-meta">
                    {#if v.resolution}{v.resolution}{/if}
                    {#if v.codecs} · {v.codecs}{/if}
                    {#if v.audioUrl && probe.audioTracks.length === 0} · ayrı ses akışı{/if}
                  </span>
                </div>
              </label>
            {/each}
          </div>
        </div>
      {/if}

      {#if probe.audioTracks.length > 1}
        <label class="field">
          <span class="field-label">Ses parçası</span>
          <select class="text-input" bind:value={selectedAudioUrl}>
            {#each probe.audioTracks as a (a.url)}
              <option value={a.url}>
                {a.label}{a.isDefault ? ' (varsayılan)' : ''}
              </option>
            {/each}
          </select>
        </label>
      {/if}

      {#if probe.subtitleTracks.length > 0}
        <div class="section">
          <span class="field-label">Altyazılar (.srt olarak videonun yanına iner)</span>
          <div class="sub-list">
            {#each probe.subtitleTracks as s (s.url)}
              <label class={['sub-option', selectedSubUrls.includes(s.url) && 'selected']}>
                <input
                  type="checkbox"
                  checked={selectedSubUrls.includes(s.url)}
                  onchange={() => toggleSubtitle(s.url)}
                />
                <span>{s.label}{s.isDefault ? ' (varsayılan)' : ''}</span>
              </label>
            {/each}
          </div>
        </div>
      {/if}

      <div class="modal-actions">
        <button type="button" class="btn btn-soft" onclick={handleClose}>
          Vazgeç
        </button>
        <button type="submit" class="btn btn-primary">
          <Icons name="download" size={16} />
          İndirmeye başla
        </button>
      </div>
    </form>
  {/if}
</dialog>

<style>
  .modal-body {
    padding: 24px;
    display: flex;
    flex-direction: column;
    gap: 16px;
    max-height: 85vh;
    overflow-y: auto;
  }

  .modal-head {
    display: flex;
    align-items: flex-start;
    gap: 12px;
  }

  .head-icon {
    width: 40px;
    height: 40px;
    border-radius: 14px;
    background: var(--accent-soft);
    color: var(--accent);
    display: grid;
    place-items: center;
    flex-shrink: 0;
  }

  h1 {
    font-size: 20px;
    line-height: 1.2;
  }

  .subtitle {
    margin: 2px 0 0;
    color: var(--muted);
    font-size: 13.5px;
  }

  .field,
  .section {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .field-label {
    font-size: 13px;
    font-weight: 700;
    color: var(--muted);
  }

  .text-input {
    padding: 10px 14px;
    border-radius: 12px;
    border: 1px solid var(--border);
    background: var(--surface-soft);
    outline: none;
  }

  .text-input:focus {
    border-color: var(--accent);
  }

  .variant-list {
    display: flex;
    flex-direction: column;
    gap: 8px;
    max-height: 190px;
    overflow-y: auto;
  }

  .variant-option {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 11px 14px;
    border-radius: 14px;
    border: 1.5px solid var(--border);
    background: var(--surface-soft);
    cursor: pointer;
    transition: border-color 0.15s ease, background-color 0.15s ease;
  }

  .variant-option:hover,
  .sub-option:hover {
    border-color: var(--accent);
  }

  .variant-option.selected,
  .sub-option.selected {
    border-color: var(--accent);
    background: var(--accent-soft);
  }

  .variant-info {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .variant-meta {
    font-size: 12.5px;
    color: var(--muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .sub-list {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .sub-option {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 8px 12px;
    border-radius: 12px;
    border: 1.5px solid var(--border);
    background: var(--surface-soft);
    font-size: 13px;
    font-weight: 700;
    cursor: pointer;
  }

  .modal-actions {
    display: flex;
    justify-content: flex-end;
    gap: 10px;
    padding-top: 4px;
  }
</style>
