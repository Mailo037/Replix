<script lang="ts">
  import { onMount, type Component } from "svelte";
  import { api } from "./lib/api";
  import { store } from "./lib/store.svelte";
  import FfmpegSetup from "./components/FfmpegSetup.svelte";
  import Icon from "./components/Icon.svelte";
  import Library from "./components/Library.svelte";
  import Sidebar from "./components/Sidebar.svelte";
  import TitleBar from "./components/TitleBar.svelte";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { importPaths } from "./lib/importing";
  import { t } from "./lib/i18n.svelte";
  import { fade, rise } from "./lib/motion";
  import { updates } from "./lib/updates.svelte";
  import { work } from "./lib/work.svelte";

  // Heavy secondary screens are loaded on demand so startup parses only the shell and
  // library; once loaded, each stays cached in memory for instant switches.
  let EditorView = $state<Component<{ id: string }> | null>(null);
  let SettingsView = $state<Component | null>(null);
  let OnboardingView = $state<Component | null>(null);
  let LiveView = $state<Component | null>(null);

  $effect(() => {
    if (store.settings && !store.settings.onboarded && !OnboardingView) {
      import("./components/Onboarding.svelte").then((m) => (OnboardingView = m.default));
    }
  });
  $effect(() => {
    const name = store.view.name;
    if (name === "editor" && !EditorView) {
      import("./components/Editor.svelte").then((m) => (EditorView = m.default));
    } else if (name === "settings" && !SettingsView) {
      import("./components/Settings.svelte").then((m) => (SettingsView = m.default));
    } else if (name === "live" && !LiveView) {
      import("./components/LiveSession.svelte").then((m) => (LiveView = m.default));
    }
  });

  // Closed to the tray, the window goes after a while and gives its memory back. Not out of the
  // editor or the first start, and not while the page is busy: that would be lost.
  const keep = $derived(!store.settings?.onboarded || store.view.name === "editor" || updates.phase === "downloading" || work.busy);
  $effect(() => {
    api.keepPage(keep).catch(() => {});
  });

  let error = $state<string | null>(null);

  /** Files from Explorer are being dragged over the window. */
  let dropping = $state(false);

  onMount(() => {
    store.init().catch((e) => (error = String(e)));
    // Videos and pictures dropped on the window go into the library.
    const unlisten = getCurrentWebview().onDragDropEvent((e) => {
      if (e.payload.type === "enter" || e.payload.type === "over") dropping = !focused() && !!store.settings?.onboarded;
      else if (e.payload.type === "leave") dropping = false;
      else if (e.payload.type === "drop") {
        const wanted = dropping;
        dropping = false;
        if (wanted) importPaths(e.payload.paths);
      }
    });
    return () => {
      unlisten.then((f) => f());
    };
  });

  /** A screen of its own for one thing, the editor or a session being recorded: no sidebar, no dropping. */
  const focused = () => store.view.name === "editor" || store.view.name === "live";

  /** The library and the settings have a rail; there the sheet leaves a strip of the desk free. */
  const rail = $derived(!error && store.settings?.onboarded !== false && !focused());

  /** The list the library shows, or showed last while another page is open. */
  const list = $derived(store.view.name === "library" ? store.view : store.lastLibrary);
  const away = $derived(store.view.name !== "library");

  // The other screens are fetched once the library stands, so the first click on one does not
  // wait for it. Not beside a game: only while Moki has the focus.
  let fetched = false;
  $effect(() => {
    if (fetched || !store.loaded || !store.focused || !store.settings?.onboarded) return;
    const later = setTimeout(() => {
      fetched = true;
      import("./components/Editor.svelte").then((m) => (EditorView ??= m.default));
      import("./components/Settings.svelte").then((m) => (SettingsView ??= m.default));
    }, 1200);
    return () => clearTimeout(later);
  });

  /** Key only on top-level screen (and clip id in editor) so filter/game/tag switches keep Library mounted. */
  const page = $derived(store.view.name === "editor" ? `editor:${store.view.id}` : store.view.name);
</script>

<div class="shell" style:--side={store.compactSidebar ? "60px" : "220px"} style:--beside={rail ? 1 : 0}>
  <TitleBar />

  <div class="body">
    {#if error}
      <p class="meta broken">{t("Moki could not start: {error}", { error })}</p>
    {:else if store.settings && !store.settings.onboarded}
      {#if OnboardingView}<OnboardingView />{/if}
    {:else}
      {#if store.view.name === "library"}
        <Sidebar />
      {/if}
      <main>
        <!-- Built once and kept behind the other pages: coming back from a clip, the list is where
             it was left, with every tile in place. -->
        {#if list.name === "library"}
          <div class="page" class:away>
            <Library filter={list.filter} game={list.game} tag={list.tag ?? null} {away} />
          </div>
        {/if}
        {#key page}
          {#if away}
            <div class="page" class:railed={store.view.name === "settings"}>
              {#if store.view.name === "editor"}
                {#if EditorView}<EditorView id={store.view.id} />{/if}
              {:else if store.view.name === "live"}
                {#if LiveView}<LiveView />{/if}
              {:else}
                {#if SettingsView}<SettingsView />{/if}
              {/if}
            </div>
          {/if}
        {/key}
      </main>
    {/if}
  </div>

  <FfmpegSetup />

  {#if dropping}
    <div class="drop" aria-hidden="true" transition:fade><span>{t("Drop to add to your library")}</span></div>
  {/if}

  {#if store.notice}
    <div class="notice" role="status" transition:rise>
      <span class="notice-text"><strong>{store.notice.title}</strong><span>{store.notice.detail}</span></span>
      {#each store.notice.actions as action (action.label)}
        <button
          type="button"
          class={action.icon ? "icon-btn" : "btn"}
          title={action.icon ? action.label : undefined}
          aria-label={action.icon ? action.label : undefined}
          onclick={() => {
            action.run();
            store.notice = null;
          }}
        >
          {#if action.icon}<Icon name={action.icon} size={18} />{:else}{action.label}{/if}
        </button>
      {/each}
    </div>
  {/if}
</div>

<style>
  .drop {
    position: absolute;
    inset: 8px;
    z-index: 60;
    display: grid;
    place-items: center;
    border: 2px dashed var(--accent);
    border-radius: var(--radius);
    background: color-mix(in srgb, var(--canvas) 80%, transparent);
    pointer-events: none;
    font-size: 15px;
    font-weight: 600;
  }
  /* The desk. Folding the rail slides the sheet's edge; what lines up with it comes along at the
     same pace. */
  .shell {
    position: relative;
    isolation: isolate;
    background: var(--desk);
    height: 100%;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    transition: --side 240ms var(--travel), --beside 240ms var(--travel);
  }
  /* The sheet, behind whatever page is open. The line on top stays on the desk; without a rail
     the sheet slides over the rest of it. */
  .shell::before {
    content: "";
    position: absolute;
    inset: var(--bar) 0 0 calc(var(--side) * var(--beside));
    z-index: -1;
    border-radius: calc(var(--radius) * var(--beside)) 0 0 0;
    background: var(--canvas);
  }
  .body {
    flex: 1;
    min-height: 0;
    display: flex;
  }
  .broken {
    margin: auto;
    padding: var(--edge);
  }
  main {
    position: relative;
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
  }
  .page {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    animation: page 200ms var(--travel);
  }
  /* These two move frame by frame while the rail comes, goes or folds. Only the settings, whose
     rail is their own, go by them; elsewhere they stop here, so nothing on the page is styled
     anew each time. */
  .page:not(.railed) {
    --side: 220px;
    --beside: 1;
  }
  /* Not drawn, not reached by the pointer or the keyboard, and its scroll position kept. */
  .page.away {
    position: absolute;
    inset: 0;
    /* The first for every system, the second spares the work where the webview knows it. */
    visibility: hidden;
    content-visibility: hidden;
    animation: none;
  }
  @keyframes page {
    from {
      opacity: 0;
    }
  }
  /* What lies on the sheet comes up a little as the page opens; the line on top stands still. */
  .page :global(.topline ~ *) {
    transition: translate 260ms var(--travel);
  }
  @starting-style {
    .page :global(.topline ~ *) {
      translate: 0 8px;
    }
  }
  .notice {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 16px;
    z-index: 60;
    width: fit-content;
    max-width: min(560px, calc(100% - 32px));
    margin-inline: auto;
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 8px 8px 8px 14px;
    border-radius: var(--radius);
    background: var(--raised);
    box-shadow: var(--float);
  }
  .notice-text {
    display: flex;
    flex-direction: column;
    min-width: 0;
    margin-right: 10px;
  }
  .notice-text strong {
    font-weight: 600;
  }
  .notice-text span {
    font-size: 12px;
    color: var(--muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .notice :global(.btn) {
    color: var(--accent);
    font-weight: 600;
  }
  .notice :global(.btn:hover),
  .notice :global(.icon-btn:hover) {
    background: var(--menu-point);
  }
</style>
