<script lang="ts">
  import { onMount, type Component } from "svelte";
  import { store } from "./lib/store.svelte";
  import FfmpegSetup from "./components/FfmpegSetup.svelte";
  import Icon from "./components/Icon.svelte";
  import Library from "./components/Library.svelte";
  import Sidebar from "./components/Sidebar.svelte";
  import TitleBar from "./components/TitleBar.svelte";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { importPaths } from "./lib/importing";
  import { t } from "./lib/i18n.svelte";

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

  /** Key only on top-level screen (and clip id in editor) so filter/game/tag switches keep Library mounted. */
  const page = $derived(store.view.name === "editor" ? `editor:${store.view.id}` : store.view.name);
</script>

<div class="shell">
  <TitleBar />

  <div class="body">
    {#if error}
      <p class="meta">{t("Replix could not start: {error}", { error })}</p>
    {:else if store.settings && !store.settings.onboarded}
      {#if OnboardingView}<OnboardingView />{/if}
    {:else}
      {#if store.view.name === "library"}
        <Sidebar />
      {/if}
      <main>
        {#key page}
          <div class="page">
            {#if store.view.name === "library"}
              <Library filter={store.view.filter} game={store.view.game} tag={store.view.tag ?? null} />
            {:else if store.view.name === "editor"}
              {#if EditorView}<EditorView id={store.view.id} />{/if}
            {:else if store.view.name === "live"}
              {#if LiveView}<LiveView />{/if}
            {:else}
              {#if SettingsView}<SettingsView />{/if}
            {/if}
          </div>
        {/key}
      </main>
    {/if}
  </div>

  <FfmpegSetup />

  {#if dropping}
    <div class="drop" aria-hidden="true"><span>{t("Drop to add to your library")}</span></div>
  {/if}

  {#if store.notice}
    <div class="notice" role="status">
      <span class="notice-text"><strong>{store.notice.title}</strong><span>{store.notice.detail}</span></span>
      {#each store.notice.actions as action (action.label)}
        <button
          type="button"
          class="notice-action"
          class:icon={action.icon}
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
    inset: 12px;
    z-index: 60;
    display: grid;
    place-items: center;
    border: 2px dashed var(--accent);
    border-radius: 28px;
    background: rgb(10 10 9 / 0.6);
    pointer-events: none;
    font-size: 18px;
    font-weight: 800;
  }
  .shell {
    position: relative;
    height: 100%;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .body {
    position: relative;
    flex: 1;
    min-height: 0;
    display: flex;
    gap: 24px;
    padding: 4px 12px 12px;
  }
  main {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    padding-top: 8px;
  }
  .page {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    animation: page 220ms var(--travel);
  }
  @keyframes page {
    from {
      opacity: 0;
      transform: translateY(4px);
    }
  }
  .notice {
    position: absolute;
    left: 50%;
    bottom: 20px;
    z-index: 60;
    transform: translateX(-50%);
    display: flex;
    align-items: center;
    gap: 16px;
    max-width: min(560px, calc(100% - 48px));
    padding: 12px 12px 12px 18px;
    border-radius: 22px;
    background: var(--raised);
    animation: up 240ms var(--travel);
  }
  @keyframes up {
    from {
      opacity: 0;
      transform: translate(-50%, 8px);
    }
  }
  .notice-text {
    display: flex;
    flex-direction: column;
    min-width: 0;
    font-size: 13px;
  }
  .notice-text span {
    color: var(--muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .notice-action {
    height: 40px;
    padding: 0 12px;
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: var(--accent);
    font-weight: 600;
    white-space: nowrap;
  }
  .notice-action.icon {
    width: 40px;
    padding: 0;
    display: grid;
    place-items: center;
  }
  /* Icons sit close together, as one small group. */
  .notice-action.icon + .notice-action.icon {
    margin-left: -12px;
  }
  .notice-action:hover {
    background: var(--surface);
  }
</style>
