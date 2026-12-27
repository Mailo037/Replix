<script lang="ts">
  import { fileUrl, type PendingSave } from "../lib/api";
  import { duration, time } from "../lib/format";
  import { store } from "../lib/store.svelte";
  import { t } from "../lib/i18n.svelte";

  let { save }: { save: PendingSave } = $props();

  let loaded = $state(false);
  const previewUrl = $derived(save.preview ? fileUrl(save.preview) : null);

  const gameLabel = (name: string) => (name === "Desktop" ? t("Desktop") : name);
</script>

<div class="tile" role="group" aria-label={t("{title}, saving", { title: save.title })} aria-busy="true">
  <span class="thumb">
    <!-- Hidden in the tray, the pictures are let go so WebView2 can free them. -->
    {#if previewUrl && store.visible}
      <img src={previewUrl} alt="" class="real" class:loaded decoding="async" onload={() => (loaded = true)} />
    {/if}
    <span class="shade pending-loop" aria-hidden="true"></span>
  </span>
  <span class="text">
    <span class="first"><span class="title">{save.title}</span><span class="length mono">{duration(save.duration)}</span></span>
    <span class="meta">
      <span class="saving"><span class="dot pending-loop" aria-hidden="true"></span>{t("Saving…")}</span><span class="point">·</span>
      <span class="when">{save.game && !save.title.includes(save.game) ? `${gameLabel(save.game)} · ` : ""}{time(save.created)}</span>
    </span>
  </span>
</div>

<style>
  .tile {
    display: flex;
    flex-direction: column;
    gap: 7px;
    cursor: progress;
  }
  .thumb {
    position: relative;
    display: block;
    aspect-ratio: 16 / 9;
    border-radius: var(--radius);
    overflow: hidden;
    background: var(--overlay);
  }
  .real {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
    opacity: 0;
    transition: opacity 260ms ease;
  }
  .real.loaded {
    opacity: 1;
  }
  /* Dimmed and slowly sweeping until the clip is in the library. */
  .shade {
    position: absolute;
    inset: 0;
    background:
      linear-gradient(100deg, transparent 30%, color-mix(in srgb, #fff 10%, transparent) 50%, transparent 70%) 0 0 / 250% 100%,
      color-mix(in srgb, var(--canvas) 35%, transparent);
    /* Looping: stands still while Replix is in the background (see app.css). */
    animation: sweep 1.6s linear infinite;
  }
  @keyframes sweep {
    from {
      background-position: 100% 0, 0 0;
    }
    to {
      background-position: -150% 0, 0 0;
    }
  }
  .text {
    display: flex;
    flex-direction: column;
    padding: 0 2px;
    min-width: 0;
  }
  .first,
  .meta,
  .saving {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    white-space: nowrap;
  }
  .first {
    align-items: baseline;
    height: 20px;
    line-height: 20px;
  }
  .meta {
    height: 17px;
  }
  .title,
  .when {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .title {
    font-weight: 600;
    color: var(--muted);
  }
  .length {
    margin-left: auto;
    font-size: 12px;
    color: var(--muted);
  }
  .saving {
    flex: none;
    color: var(--ink);
  }
  .point {
    margin: 0 -2.5px;
  }
  .dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--accent);
    animation: pulse 1.2s ease-in-out infinite;
  }
  @keyframes pulse {
    50% {
      opacity: 0.35;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .shade,
    .dot {
      animation: none;
    }
  }
</style>
