<script lang="ts">
  interface Props {
    name:
      | 'download'
      | 'pause'
      | 'play'
      | 'x'
      | 'retry'
      | 'folder'
      | 'trash'
      | 'search'
      | 'clock'
      | 'sliders'
      | 'activity'
      | 'check'
      | 'alert'
      | 'wifi-off'
      | 'sun'
      | 'moon'
      | 'monitor'
      | 'link'
      | 'film'
      | 'shield-alert'
      | 'loader'
      | 'paste';
    size?: number;
    stroke?: number;
  }

  let { name, size = 18, stroke = 2 }: Props = $props();
</script>

<svg
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill="none"
  stroke="currentColor"
  stroke-width={stroke}
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
  class={name === 'loader' ? 'icon-spin' : undefined}
>
  {#if name === 'download'}
    <path d="M12 3v12" />
    <path d="m7 10 5 5 5-5" />
    <path d="M5 19h14" />
  {:else if name === 'pause'}
    <rect x="6" y="4" width="4" height="16" rx="1.2" />
    <rect x="14" y="4" width="4" height="16" rx="1.2" />
  {:else if name === 'play'}
    <path d="M7 5v14l11-7z" />
  {:else if name === 'x'}
    <path d="M18 6 6 18" />
    <path d="m6 6 12 12" />
  {:else if name === 'retry'}
    <path d="M3 12a9 9 0 1 0 3-6.7L3 8" />
    <path d="M3 3v5h5" />
  {:else if name === 'folder'}
    <path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" />
  {:else if name === 'trash'}
    <path d="M4 7h16" />
    <path d="M9 7V5a1 1 0 0 1 1-1h4a1 1 0 0 1 1 1v2" />
    <path d="M6 7l1 12a2 2 0 0 0 2 2h6a2 2 0 0 0 2-2l1-12" />
  {:else if name === 'search'}
    <circle cx="11" cy="11" r="7" />
    <path d="m20 20-3.5-3.5" />
  {:else if name === 'clock'}
    <circle cx="12" cy="12" r="9" />
    <path d="M12 7v5l3 2" />
  {:else if name === 'sliders'}
    <line x1="4" y1="6" x2="20" y2="6" />
    <line x1="4" y1="12" x2="20" y2="12" />
    <line x1="4" y1="18" x2="20" y2="18" />
    <circle cx="8" cy="6" r="2" fill="var(--surface)" />
    <circle cx="15" cy="12" r="2" fill="var(--surface)" />
    <circle cx="10" cy="18" r="2" fill="var(--surface)" />
  {:else if name === 'activity'}
    <path d="M4 17V9" />
    <path d="M9 17V5" />
    <path d="M14 17v-6" />
    <path d="M19 17V7" />
  {:else if name === 'check'}
    <path d="m5 12.5 4.5 4.5L19 7.5" />
  {:else if name === 'alert'}
    <circle cx="12" cy="12" r="9" />
    <path d="M12 8v4.5" />
    <circle cx="12" cy="16" r="0.6" fill="currentColor" stroke="none" />
  {:else if name === 'wifi-off'}
    <path d="m2 2 20 20" />
    <path d="M8.5 16.5a5 5 0 0 1 7 0" />
    <path d="M5 12.5a10 10 0 0 1 5.2-2.7" />
    <path d="M14.2 9.8a10 10 0 0 1 4.8 2.7" />
    <path d="M12 20h.01" />
  {:else if name === 'sun'}
    <circle cx="12" cy="12" r="4" />
    <path d="M12 3v2M12 19v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M3 12h2M19 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4" />
  {:else if name === 'moon'}
    <path d="M20 14.5A8 8 0 1 1 9.5 4a6.5 6.5 0 0 0 10.5 10.5Z" />
  {:else if name === 'monitor'}
    <rect x="3" y="4" width="18" height="12" rx="2" />
    <path d="M8 20h8M12 16v4" />
  {:else if name === 'link'}
    <path d="M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1.5 1.5" />
    <path d="M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1.5-1.5" />
  {:else if name === 'film'}
    <rect x="3" y="5" width="18" height="14" rx="2.5" />
    <path d="M7 5v14M17 5v14M3 9.5h4M17 9.5h4M3 14.5h4M17 14.5h4" />
  {:else if name === 'shield-alert'}
    <path d="M12 3 5 6v6c0 4.5 3 7.8 7 9 4-1.2 7-4.5 7-9V6z" />
    <path d="M12 8.5v4" />
    <circle cx="12" cy="15.5" r="0.6" fill="currentColor" stroke="none" />
  {:else if name === 'loader'}
    <path d="M12 3a9 9 0 1 0 9 9" />
  {:else if name === 'paste'}
    <rect x="8" y="3" width="8" height="4" rx="1" />
    <path d="M8 5H6a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7a2 2 0 0 0-2-2h-2" />
  {/if}
</svg>

<style>
  svg {
    flex-shrink: 0;
    display: block;
  }

  .icon-spin {
    animation: midm-spin 0.9s linear infinite;
  }

  @media (prefers-reduced-motion: reduce) {
    .icon-spin {
      animation-duration: 3s;
    }
  }

  @keyframes midm-spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>
