<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { onMount, tick } from "svelte";
  import type { ToastPosition } from "../lib/api";
  import { onColor } from "../lib/format";
  import { applyTheme, defaultAccent } from "../lib/themes";
  import Mark from "./Mark.svelte";
  import { i18n, t } from "../lib/i18n.svelte";

  // How long a note stays up; hovering it stops the clock.
  const LIFETIME = 4000;

  // Lives in its own transparent window above the game.
  let title = $state("");
  let detail = $state("");
  let position = $state<ToastPosition>("topRight");
  let accent = $state(defaultAccent);
  let scale = $state(1);
  let key = $state(0);

  const bottom = $derived(position === "bottomLeft" || position === "bottomRight");

  // The ring is optional when motion is reduced, so keep time independently of CSS.
  let timer: number | undefined;
  let remaining = LIFETIME;
  let started = 0;

  function pause() {
    if (timer === undefined) return;
    clearTimeout(timer);
    timer = undefined;
    remaining -= performance.now() - started;
  }

  function resume() {
    if (timer !== undefined || !title) return;
    started = performance.now();
    timer = window.setTimeout(dismiss, remaining);
  }

  async function dismiss() {
    pause();
    const current = key;
    // Keep the button clickable until the native window really is hidden.
    await invoke("set_toast_visible", { visible: false });
    if (key === current) title = "";
  }

  onMount(() => {
    i18n.init();
    const unlisten = listen<{ title: string; detail: string; position: ToastPosition; accent: string; theme: string; scale: number }>("toast", async (e) => {
      if (!e.payload.title) return;
      // The note wears the colours the main window has; they may have changed since the last one.
      applyTheme(e.payload.theme);
      document.documentElement.style.setProperty("--accent", e.payload.accent);
      document.documentElement.style.setProperty("--on-accent", onColor(e.payload.accent));
      scale = e.payload.scale ?? 1;
      title = e.payload.title;
      detail = e.payload.detail;
      position = e.payload.position;
      accent = e.payload.accent;
      pause();
      remaining = LIFETIME;
      const current = ++key;
      await tick();
      if (current !== key) return;
      resume();
      await invoke("set_toast_visible", { visible: true });
    });
    return () => {
      clearTimeout(timer);
      unlisten.then((f) => f());
    };
  });
</script>

<div class="stage" class:bottom style:zoom={scale} style:--zoom={scale}>
  {#key key}
    {#if title}
      <button
        type="button"
        class="toast"
        aria-label={t("{title}. Click to close", { title })}
        style:--life="{LIFETIME}ms"
        style:--ring={accent}
        onclick={dismiss}
        onmouseenter={pause}
        onmouseleave={resume}
      >
        <span class="tile"><Mark size={15} /></span>
        <span class="text">
          <span class="title">{title}</span>
          <span class="detail">{detail}</span>
        </span>
        <span class="close" aria-hidden="true">
          <svg class="ring" viewBox="0 0 26 26">
            <circle cx="13" cy="13" r="12" pathLength="100" />
          </svg>
          <svg width="10" height="10" viewBox="0 0 10 10"><path d="M1 1l8 8M9 1L1 9" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" /></svg>
        </span>
      </button>
    {/if}
  {/key}
</div>

<style>
  .stage {
    height: calc(100vh / var(--zoom, 1));
    display: flex;
    flex-direction: column;
  }
  .stage.bottom {
    justify-content: flex-end;
  }
  .toast {
    --from: -8px;
    margin: 6px;
    display: flex;
    align-items: center;
    gap: 12px;
    width: calc(100% - 12px);
    padding: 10px 14px 10px 10px;
    border: 0;
    border-radius: 24px;
    background: var(--raised);
    color: var(--ink);
    font-family: var(--sans);
    font-size: 13px;
    text-align: left;
    cursor: pointer;
    animation: in 280ms cubic-bezier(0.22, 0.61, 0.36, 1);
  }
  .bottom .toast {
    --from: 8px;
  }
  @keyframes in {
    from {
      opacity: 0;
      transform: translateY(var(--from)) scale(0.98);
    }
  }
  /* The time left, drawn as a ring that runs down around the close button. */
  .ring {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    transform: rotate(-90deg);
    pointer-events: none;
  }
  .ring circle {
    fill: none;
    stroke: var(--ring);
    stroke-width: 2;
    stroke-linecap: round;
    stroke-dasharray: 100 100;
    animation: run var(--life) linear forwards;
  }
  .toast:hover .ring circle {
    animation-play-state: paused;
  }
  @keyframes run {
    to {
      stroke-dashoffset: 100;
    }
  }
  .tile {
    width: 40px;
    height: 40px;
    flex: none;
    border-radius: 16px;
    background: var(--black);
    display: grid;
    place-items: center;
  }
  .text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .title {
    font-weight: 600;
  }
  .close {
    position: relative;
    width: 26px;
    height: 26px;
    flex: none;
    display: grid;
    place-items: center;
    border-radius: 50%;
    color: var(--ghost);
    transition: color 140ms ease;
  }
  .toast:hover .close {
    color: var(--ink);
  }
  .detail {
    font-size: 12px;
    color: var(--muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
