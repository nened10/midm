<script lang="ts">
  import type { HlsVariant, ProbeResult } from './types';
  import Icons from './Icons.svelte';

  interface Props {
    probe: ProbeResult | null;
    onSelect: (variant: HlsVariant, filename: string) => void;
    onClose: () => void;
  }

  let { probe, onSelect, onClose }: Props = $props();

  let dialogEl: HTMLDialogElement | undefined = $state();
  let selectedUrl = $state('');
  let filename = $state('');

  $effect(() => {
    if (probe && dialogEl && !dialogEl.open) {
      selectedUrl = probe.variants[0]?.url ?? '';
      filename = probe.filename;
      dialogEl.showModal();
    } else if (!probe && dialogEl?.open) {
      dialogEl.close();
    }
  });

  function handleClose() {
    if (dialogEl) dialogEl.returnValue = '';
    onClose();
  }

  function handleSubmit(e: SubmitEvent) {
    e.preventDefault();
    if (!probe) return;
    const chosen = probe.variants.find((v) => v.url === selectedUrl) ?? probe.variants[0];
    if (chosen) {
      onSelect(chosen, filename.trim() || probe.filename);
    }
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
          <h1 id="quality-modal-title">Kalite seç</h1>
          <p class="subtitle">HLS yayınında mevcut kalite seçenekleri bulundu.</p>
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
                {#if v.audioUrl} · ayrı ses akışı{/if}
              </span>
            </div>
          </label>
        {/each}
      </div>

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
    gap: 18px;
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

  .field {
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
    max-height: 240px;
    overflow-y: auto;
  }

  .variant-option {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 12px 14px;
    border-radius: 14px;
    border: 1.5px solid var(--border);
    background: var(--surface-soft);
    cursor: pointer;
    transition: border-color 0.15s ease, background-color 0.15s ease;
  }

  .variant-option:hover {
    border-color: var(--accent);
  }

  .variant-option.selected {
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

  .modal-actions {
    display: flex;
    justify-content: flex-end;
    gap: 10px;
    padding-top: 4px;
  }
</style>
