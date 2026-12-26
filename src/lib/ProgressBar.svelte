<script lang="ts">
  import type { DownloadStatus } from './types';

  interface Props {
    percent: number | null;
    status: DownloadStatus;
    label: string;
  }

  let { percent, status, label }: Props = $props();

  const isIndeterminate = $derived(
    status === 'merging' || (status === 'downloading' && percent === null)
  );
  const tone = $derived(
    status === 'failed'
      ? 'danger'
      : status === 'waiting_network' || status === 'paused'
        ? 'warn'
        : status === 'completed'
          ? 'success'
          : 'accent'
  );
</script>

<progress
  class="midm-progress tone-{tone}"
  max={100}
  value={isIndeterminate ? undefined : (percent ?? 0)}
  aria-label={label}
></progress>

<style>
  .midm-progress {
    appearance: none;
    border: 0 solid;
    inline-size: 100%;
    block-size: 10px;
    border-radius: 999px;
    overflow: clip;
    background: var(--track);
    container-type: inline-size;
    --progress-bar-fill: var(--accent);
    --progress-bar-indeterminate-size: 32%;
    --progress-bar-indeterminate-duration: 1.4s;
  }

  .midm-progress.tone-success {
    --progress-bar-fill: var(--success);
  }

  .midm-progress.tone-warn {
    --progress-bar-fill: var(--warn);
  }

  .midm-progress.tone-danger {
    --progress-bar-fill: var(--danger);
  }

  @media (prefers-reduced-motion: reduce) {
    .midm-progress {
      --progress-bar-indeterminate-duration: 6s;
    }
  }

  .midm-progress:indeterminate {
    --progress-bar-animation: midm-indeterminate var(--progress-bar-indeterminate-duration)
      infinite linear;
  }

  .midm-progress::-webkit-progress-bar {
    background: transparent;
  }

  .midm-progress::-webkit-progress-value {
    background: var(--progress-bar-fill);
    border-radius: 999px;
    transition: inline-size 0.25s ease;
    animation: var(--progress-bar-animation, revert-rule);
  }

  .midm-progress::-moz-progress-bar {
    background: var(--progress-bar-fill);
    border-radius: 999px;
    transition: inline-size 0.25s ease;
    animation: var(--progress-bar-animation, revert-rule);
  }

  @keyframes midm-indeterminate {
    from,
    to {
      inline-size: var(--progress-bar-indeterminate-size);
      margin-right: auto;
    }
    from {
      translate: -100%;
    }
    to {
      translate: 100cqi;
    }
  }
</style>
