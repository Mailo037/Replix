<script lang="ts">
  import { MediaQuery } from "svelte/reactivity";
  import type { Preset } from "../../lib/api";
  import type { EditorSession } from "../../lib/editor/session.svelte";
  import { time } from "../../lib/format";
  import { t } from "../../lib/i18n.svelte";
  import { fade, pop } from "../../lib/motion";
  import { tip } from "../../lib/tooltip";
  import Icon from "../Icon.svelte";

  let {
    ed,
    progress,
    onback,
    onsave,
    onexport,
    oncancel,
  }: {
    ed: EditorSession;
    /** How far the export is, 0 to 1; null while none runs. */
    progress: number | null;
    onback: () => void;
    onsave: () => void;
    onexport: (preset: Preset) => void;
    oncancel: () => void;
  } = $props();

  let menu = $state(false);
  const narrow = new MediaQuery("max-width: 1060px");

  function choose(preset: Preset) {
    menu = false;
    onexport(preset);
  }
</script>

<svelte:window onclick={(e) => menu && !(e.target as HTMLElement).closest(".split") && (menu = false)} />

<header class="topline" data-tauri-drag-region>
  <button type="button" class="icon-btn" aria-label={t("Back to clips")} use:tip={t("Back to clips · Esc")} onclick={onback}>
    <Icon name="back" />
  </button>
  {#if ed.data}
    <label class="visually-hidden" for="clip-title">{t("Title")}</label>
    <input id="clip-title" class="title" bind:value={ed.title} spellcheck="false" />
    <span class="meta" data-tauri-drag-region>
      {[ed.data.game, ...(narrow.current ? [] : [time(ed.data.created), `${ed.data.width}×${ed.data.height}`]), ed.data.draft ? t("Draft") : ""].filter(Boolean).join(" · ")}
    </span>
      {#if progress !== null}
        <button type="button" class="btn ghost" onclick={oncancel} in:fade>{t("Cancel export")}</button>
      {/if}
      <button type="button" class="btn ghost" onclick={onsave} use:tip={"Ctrl + S"}>{t("Save draft")}</button>
      <div class="split">
        <button type="button" class="btn primary" disabled={progress !== null} onclick={() => choose("original")}>
          {progress !== null ? t("Exporting {n}%", { n: Math.round(progress * 100) }) : t("Export")}
        </button>
        <button
          type="button"
          class="btn primary caret"
          aria-label={t("More export options")}
          use:tip={t("More formats")}
          aria-expanded={menu}
          disabled={progress !== null}
          onclick={() => (menu = !menu)}
        >
          <Icon name="chevronDown" size={16} />
        </button>
        {#if menu}
          <div class="formats menu" role="menu" transition:pop>
            <button type="button" class="menu-row" role="menuitem" onclick={() => choose("original")}>
              <span>{t("Full quality")}</span><span class="meta">{t("MP4, as recorded")}</span>
            </button>
            <button type="button" class="menu-row" role="menuitem" onclick={() => choose("discord")}>
              <span>{t("For Discord")}</span><span class="meta">{t("Under 10 MB")}</span>
            </button>
            <button type="button" class="menu-row" role="menuitem" onclick={() => choose("tracks")}>
              <span>{t("Separate tracks")}</span><span class="meta">{t("MKV for video editors, every track on its own")}</span>
            </button>
            <button type="button" class="menu-row" role="menuitem" onclick={() => choose("gif")}>
              <span>{t("GIF")}</span>
              <span class="meta">{ed.length > 20 ? t("Long GIFs get big. Under 15 s works best.") : t("Silent, loops, 15 fps")}</span>
            </button>
          </div>
        {/if}
      </div>
  {/if}
</header>

<style>
  .title {
    flex: 0 1 auto;
    min-width: 60px;
    field-sizing: content;
    height: 30px;
    padding: 0 8px;
    border: 0;
    border-radius: var(--radius);
    background: transparent;
    font-size: 15px;
    font-weight: 600;
    letter-spacing: -0.01em;
    text-overflow: ellipsis;
    outline: none;
    transition: background-color 160ms ease;
  }
  .title:hover {
    background: var(--surface);
  }
  .title:focus {
    background: var(--overlay);
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }
  /* Takes the room that is left, so the title is only cut once this is gone. */
  .topline > .meta {
    flex: 1 1 0;
    margin-left: 0;
  }
  .split {
    position: relative;
    flex: none;
    display: flex;
    gap: 1px;
    margin-left: 4px;
  }
  .split .btn.primary:first-child {
    border-radius: var(--radius) 0 0 var(--radius);
    min-width: 76px;
  }
  .split .caret {
    width: 28px;
    padding: 0;
    border-radius: 0 var(--radius) var(--radius) 0;
  }
  .formats {
    position: absolute;
    right: 0;
    top: calc(100% + 6px);
    z-index: 25;
    width: 232px;
  }
  .menu-row {
    flex-direction: column;
    align-items: flex-start;
    gap: 0;
    padding: 5px 8px;
    white-space: normal;
  }
  .topline .menu-row .meta {
    margin: 0;
    font-weight: 400;
    white-space: normal;
  }
</style>
