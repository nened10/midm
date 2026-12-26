<script lang="ts">
  import type { DownloadItem } from './types';
  import { formatBytes, formatDate, statusLabel } from './format';
  import { api } from './api';
  import Icons from './Icons.svelte';

  interface Props {
    items: DownloadItem[];
    searchQuery: string;
    onSearchChange: (q: string) => void;
    onClearHistory: () => void;
    onRetry: (id: string) => void;
    onError: (msg: string) => void;
  }

  let {
    items,
    searchQuery,
    onSearchChange,
    onClearHistory,
    onRetry,
    onError,
  }: Props = $props();

  let confirmDialog: HTMLDialogElement | undefined = $state();
  let cancelBtn: HTMLButtonElement | undefined = $state();

  async function reveal(path: string) {
    try {
      await api.revealInFolder(path);
    } catch (e) {
      onError(`Dosya klasörde açılamadı: ${String(e)}`);
    }
  }

  function openClearConfirm() {
    confirmDialog?.showModal();
    cancelBtn?.focus();
  }

  function handleConfirmClose() {
    if (!confirmDialog) return;
    const choice = confirmDialog.returnValue;
    confirmDialog.returnValue = '';
    if (choice === 'clear') {
      onClearHistory();
    }
  }
</script>

<section class="panel card-enter" aria-label="İndirme geçmişi">
  <div class="panel-header">
    <div>
      <h2>İndirme geçmişi</h2>
      <p class="panel-desc">Tamamlanan, başarısız ve iptal edilen indirmeler.</p>
    </div>

    <div class="header-tools">
      <div class="search-box">
        <Icons name="search" size={16} />
        <input
          type="search"
          placeholder="Ad veya bağlantı ara..."
          value={searchQuery}
          oninput={(e) => onSearchChange(e.currentTarget.value)}
          aria-label="Geçmişte ara"
        />
      </div>

      <button
        type="button"
        class="btn btn-soft"
        disabled={items.length === 0}
        onclick={openClearConfirm}
      >
        <Icons name="trash" size={15} />
        Temizle
      </button>
    </div>
  </div>

  {#if items.length === 0}
    <div class="empty-history">
      <Icons name="clock" size={26} stroke={1.8} />
      <p>{searchQuery.trim() ? 'Aramana uygun kayıt bulunamadı.' : 'Henüz geçmiş kaydı yok.'}</p>
    </div>
  {:else}
    <ul class="history-list">
      {#each items as item (item.id)}
        <li class="history-row">
          <div class="row-info">
            <div class="row-title-line">
              <strong title={item.filename}>{item.filename}</strong>
              <span class="badge status-{item.status}">{statusLabel(item.status)}</span>
            </div>
            <p class="row-url" title={item.url}>{item.url}</p>
            <div class="row-meta">
              <span>{formatBytes(item.totalBytes ?? item.downloadedBytes)}</span>
              <span>·</span>
              <span>{formatDate(item.completedAt ?? item.updatedAt)}</span>
            </div>
          </div>

          <div class="row-actions">
            {#if item.status === 'completed'}
              <button
                type="button"
                class="btn btn-soft"
                onclick={() => reveal(item.savePath)}
              >
                <Icons name="folder" size={15} />
                Klasörde göster
              </button>
            {:else}
              <button
                type="button"
                class="btn btn-soft"
                onclick={() => onRetry(item.id)}
              >
                <Icons name="retry" size={15} />
                Yeniden dene
              </button>
            {/if}
          </div>
        </li>
      {/each}
    </ul>
  {/if}
</section>

<dialog
  bind:this={confirmDialog}
  aria-labelledby="clear-history-title"
  onclose={handleConfirmClose}
>
  <form method="dialog" class="confirm-body">
    <h1 id="clear-history-title">Geçmişi temizle?</h1>
    <p>Bu işlem tüm geçmiş kayıtlarını siler; indirilen video dosyalarına dokunulmaz.</p>
    <div class="confirm-actions">
      <button bind:this={cancelBtn} value="cancel" class="btn btn-soft">Vazgeç</button>
      <button value="clear" class="btn btn-danger">Evet, temizle</button>
    </div>
  </form>
</dialog>

<style>
  .panel {
    display: flex;
    flex-direction: column;
    gap: 18px;
  }

  .panel-header {
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    gap: 16px;
    flex-wrap: wrap;
  }

  h2 {
    font-size: 22px;
  }

  .panel-desc {
    margin: 2px 0 0;
    color: var(--muted);
    font-size: 13.5px;
  }

  .header-tools {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }

  .search-box {
    display: flex;
    align-items: center;
    gap: 8px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 14px;
    padding: 0 12px;
    color: var(--muted);
  }

  .search-box:focus-within {
    border-color: var(--accent);
    color: var(--accent);
  }

  .search-box input {
    border: 0;
    background: transparent;
    padding: 9px 0;
    width: 210px;
    outline: none;
    color: var(--text);
  }

  .empty-history {
    background: var(--surface);
    border: 1.5px dashed var(--border);
    border-radius: 20px;
    padding: 48px 24px;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    color: var(--muted);
  }

  .empty-history p {
    margin: 0;
  }

  .history-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .history-row {
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 18px;
    padding: 15px 18px;
    box-shadow: var(--shadow);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    flex-wrap: wrap;
  }

  .row-info {
    flex: 1;
    min-width: 220px;
  }

  .row-title-line {
    display: flex;
    align-items: center;
    gap: 9px;
    flex-wrap: wrap;
  }

  .row-title-line strong {
    font-family: var(--font-heading);
    font-size: 15.5px;
    font-weight: 600;
  }

  .row-url {
    margin: 2px 0 4px;
    font-size: 12.5px;
    color: var(--muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .row-meta {
    display: flex;
    gap: 7px;
    font-size: 12.5px;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }

  .badge {
    font-size: 11.5px;
    font-weight: 700;
    padding: 2px 9px;
    border-radius: 999px;
    background: var(--surface-soft);
    color: var(--muted);
  }

  .badge.status-completed {
    background: var(--success-soft);
    color: var(--success);
  }

  .badge.status-failed {
    background: var(--danger-soft);
    color: var(--danger);
  }

  .confirm-body {
    padding: 24px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .confirm-body h1 {
    font-size: 20px;
  }

  .confirm-body p {
    margin: 0;
    color: var(--muted);
    font-size: 14px;
  }

  .confirm-actions {
    display: flex;
    justify-content: flex-end;
    gap: 10px;
    margin-top: 6px;
  }
</style>
