<script lang="ts">
  import { api, fileUrl } from "../lib/api";
  import { duration, time } from "../lib/format";
  import { store } from "../lib/store.svelte";
  import { t } from "../lib/i18n.svelte";
  import Icon from "./Icon.svelte";

  /** The session being recorded right now; it becomes a clip tile once it is stopped and saved. */
  let { since, game, title }: { since: number; game: string; title: string } = $props();

  let loaded = $state(false);
  let now = $state(Date.now());
  /** Asked to stop; the tile goes once Replix says the session is over. */
  let stopping = $state(false);

  $effect(() => {
    // Read off the start time, so it is right again when the window returns.
    if (!store.visible) return;
    now = Date.now();
    const timer = setInterval(() => (now = Date.now()), 1000);
    return () => clearInterval(timer);
  });

  const picture = $derived(store.sessionPicture?.since === since ? fileUrl(store.sessionPicture.path) : null);
  const elapsed = $derived(Math.max(0, (now - since) / 1000));
  /** The dot blinks once a second while Replix is in front; a step, not a running animation. */
  const dim = $derived(store.focused && Math.floor(elapsed) % 2 === 1);

  const gameLabel = (name: string) => (name === "Desktop" ? t("Desktop") : name);

  function stop() {
    stopping = true;
    api.toggleSession().catch(() => (stopping = false));
  }
</script>

<div class="tile" role="group" aria-label={t("{title}, recording", { title })}>
  <span class="thumb">
    <!-- Hidden in the tray, the picture is let go so WebView2 can free it. -->
    {#if picture && store.visible}
      <img src={picture} alt="" class="real" class:loaded decoding="async" onload={() => (loaded = true)} />
    {/if}
    <!-- The whole picture opens the session, to mark moments while it runs. -->
    <button type="button" class="open" aria-label={t("Open {title} to mark moments", { title })} onclick={() => store.go({ name: "live" })}>
      <span class="label hint"><Icon name="flag" size={14} />{t("Mark moments")}</span>
    </button>
    <button type="button" class="label stop" disabled={stopping} onclick={stop}>
      <Icon name="stop" size={14} />{t("Stop")}
    </button>
  </span>
  <span class="text">
    <span class="first">
      <span class="title">{title}</span>
      <span class="length mono" role="timer">{duration(elapsed)}</span>
    </span>
    <span class="meta">
      <span class="running"><span class="dot" class:dim aria-hidden="true"></span>{t("Recording")}</span><span class="point">·</span>
      <span class="when">{game && !title.includes(game) ? `${gameLabel(game)} · ` : ""}{time(since)}</span>
    </span>
  </span>
</div>

<style>
  .tile {
    display: flex;
    flex-direction: column;
    gap: 7px;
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
  .open {
    position: absolute;
    inset: 0;
    padding: 0;
    border: 0;
    border-radius: var(--radius);
    background: transparent;
    cursor: pointer;
  }
  .open:focus-visible {
    outline-offset: -2px;
  }
  .label {
    position: absolute;
    display: flex;
    align-items: center;
    gap: 7px;
    height: 28px;
    padding: 0 10px;
    border-radius: var(--radius-sm);
    background: rgb(0 0 0 / 0.65);
    color: #fff;
    font-weight: 600;
    white-space: nowrap;
  }
  .hint {
    right: 8px;
    bottom: 8px;
    opacity: 0;
    transition: opacity 160ms ease;
  }
  .open:hover .hint,
  .open:focus-visible .hint {
    opacity: 1;
  }
  .stop {
    left: 8px;
    bottom: 8px;
    border: 0;
    transition: background-color 160ms ease, color 160ms ease;
  }
  .stop:hover:not(:disabled) {
    background: var(--live);
    color: #121214;
  }
  .stop:disabled {
    color: var(--muted);
    cursor: progress;
  }
  .text {
    display: flex;
    flex-direction: column;
    padding: 0 2px;
    min-width: 0;
  }
  .first,
  .meta,
  .running {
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
  }
  .length {
    margin-left: auto;
    font-size: 12px;
    color: var(--ink);
  }
  .running {
    flex: none;
    color: var(--ink);
  }
  .point {
    margin: 0 -2.5px;
  }
  .dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--live);
    transition: opacity 300ms ease;
  }
  .dot.dim {
    opacity: 0.35;
  }
</style>
