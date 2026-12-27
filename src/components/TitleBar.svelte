<script lang="ts">
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { fade } from "../lib/motion";
  import { store } from "../lib/store.svelte";
  import { tip } from "../lib/tooltip";
  import { updates } from "../lib/updates.svelte";
  import Icon from "./Icon.svelte";
  import StatusMenu from "./StatusMenu.svelte";
  import { t } from "../lib/i18n.svelte";
  import { isMac } from "../lib/platform";

  // The two fixed ends of the one line on top: the recorder on the left, settings and the
  // window's buttons on the right. What lies between belongs to the page (.topline in app.css),
  // so there is never a second bar below this one.
  const win = getCurrentWindow();
  const ready = $derived(!!store.settings?.onboarded);
  const inSettings = $derived(store.view.name === "settings");
  const hasSide = $derived((inSettings || store.view.name === "library") && !store.covered);
  const sidebarLabel = $derived(store.compactSidebar ? t("Expand sidebar") : t("Collapse sidebar"));

  function onKey(e: KeyboardEvent) {
    if (!ready || !hasSide || !(e.ctrlKey || e.metaKey) || e.shiftKey || e.altKey || e.key.toLowerCase() !== "b") return;
    e.preventDefault();
    store.toggleSidebar();
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="titlebar" class:bare={!ready} class:desk={hasSide} style:--beside={hasSide ? 1 : 0} data-tauri-drag-region>
  {#if ready}
    <StatusMenu small={!hasSide || store.compactSidebar} />
    {#if hasSide}
      <span class="toggle" transition:fade>
        <button
          type="button"
          class="icon-btn"
          aria-label={sidebarLabel}
          aria-expanded={!store.compactSidebar}
          use:tip={`${sidebarLabel} · ${isMac ? "⌘B" : "Ctrl+B"}`}
          onclick={() => store.toggleSidebar()}
        >
          <Icon name="sidebar" />
        </button>
      </span>
    {/if}
  {/if}
  <div class="end">
    {#if ready}
      <button
        type="button"
        class="icon-btn gear"
        class:current={inSettings}
        aria-label={updates.phase === "available" ? t("Settings, update ready") : t("Settings")}
        use:tip={updates.phase === "available" ? t("Settings · update ready") : t("Settings")}
        aria-pressed={inSettings}
        onclick={() =>
          store.go(
            inSettings
              ? { name: "library", filter: "all", game: null }
              : { name: "settings", section: updates.phase === "available" ? "general" : undefined },
          )}
      >
        <Icon name="settings" />
        {#if updates.phase === "available"}<span class="news"></span>{/if}
      </button>
    {/if}
    <div class="controls">
      <button type="button" aria-label={t("Minimize")} use:tip={t("Minimize")} onclick={() => win.minimize()}>
        <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true"><path d="M0.5 5h9" stroke="currentColor" stroke-linecap="round" /></svg>
      </button>
      <button type="button" aria-label={t("Maximize")} use:tip={t("Maximize")} onclick={() => win.toggleMaximize()}>
        <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true"><rect x="0.5" y="0.5" width="9" height="9" rx="2" fill="none" stroke="currentColor" /></svg>
      </button>
      <button type="button" class="close" aria-label={t("Close")} use:tip={store.settings?.closeToTray ? t("Close · keeps recording in the tray") : t("Close")} onclick={() => win.close()}>
        <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true"><path d="M0.5 0.5l9 9M9.5 0.5l-9 9" stroke="currentColor" stroke-linecap="round" /></svg>
      </button>
    </div>
  </div>
</div>

<style>
  /* Lies over the page's own line; only its two ends take the pointer. */
  .titlebar {
    position: absolute;
    inset: 0 0 auto;
    z-index: 20;
    display: flex;
    align-items: center;
    height: var(--bar);
    padding-left: 8px;
    pointer-events: none;
    transition: --beside 240ms var(--travel);
  }
  .titlebar > :global(*),
  .titlebar.bare {
    pointer-events: auto;
  }
  /* Above the rail the recorder lies on the desk too. */
  .desk > :global(.status-menu > .recorder) {
    --surface: var(--desk-point);
  }
  .toggle {
    display: flex;
    /* Its frame stands where the pictures start. */
    margin-left: 14px;
  }
  .end {
    margin-left: auto;
    align-self: stretch;
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .gear {
    position: relative;
  }
  .gear.current {
    background: var(--chosen);
    color: var(--ink);
  }
  .news {
    position: absolute;
    top: 6px;
    right: 6px;
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--accent);
  }
  .controls {
    align-self: stretch;
    display: flex;
  }
  .controls button {
    width: 46px;
    height: 100%;
    border: 0;
    background: transparent;
    color: var(--muted);
    display: grid;
    place-items: center;
    transition: background-color 120ms ease, color 120ms ease;
  }
  .controls button:focus-visible {
    outline-offset: -3px;
  }
  .controls button:hover {
    background: var(--surface);
    color: var(--ink);
  }
  /* The system's own red for closing a window. */
  .controls .close:hover {
    background: #c42b1c;
    color: #fff;
  }
</style>
