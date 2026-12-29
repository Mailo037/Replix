<script lang="ts" module>
  /** Pictures that were on screen before. Scrolled back to, they are simply there; only a new one fades in. */
  const known = new Set<string>();
</script>

<script lang="ts">
  import { startDrag } from "@crabnebula/tauri-plugin-drag";
  import { onDestroy, tick, untrack } from "svelte";
  import { api, fileUrl, type Item } from "../lib/api";
  import { duration, gameColor, time } from "../lib/format";
  import { share } from "../lib/share";
  import { recycle, rename } from "../lib/undo";
  import { links, remaining } from "../lib/links.svelte";
  import { store } from "../lib/store.svelte";
  import { fade } from "../lib/motion";
  import { fit } from "../lib/place";
  import { tip } from "../lib/tooltip";
  import { t } from "../lib/i18n.svelte";
  import { isWindows } from "../lib/platform";
  import Icon from "./Icon.svelte";
  import TagEditor from "./TagEditor.svelte";

  let {
    item,
    onopen,
    onselect,
    selecting = false,
    selected = false,
  }: {
    item: Item;
    onopen: (item: Item) => void;
    /** Ctrl, Shift or selection mode: pick the tile instead of opening it. */
    onselect: (item: Item, event: MouseEvent) => void;
    selecting?: boolean;
    selected?: boolean;
  } = $props();

  const id = $props.id();
  let loaded = $state(untrack(() => !!item.thumb && known.has(item.thumb)));
  // Passing over a row of tiles on the way somewhere is no hint; resting on one is.
  let resting = 0;
  onDestroy(() => clearTimeout(resting));
  let menu = $state(false);
  /** The menu is built the first time it opens; most tiles never need one. */
  let menuMounted = $state(false);
  let menuEl = $state<HTMLDivElement>();
  let moreBtn = $state<HTMLButtonElement>();
  /** The menu was open when the ⋯ button was pressed, so the click closes it rather than reopening. */
  let wasOpen = false;

  const thumbUrl = $derived(item.thumb ? fileUrl(item.thumb) : null);
  const isNew = $derived(!item.seen && Date.now() - item.created < 86_400_000 && item.kind !== "screenshot");
  const kind = $derived(item.draft ? t("draft") : item.kind === "session" ? t("session") : null);
  const uploading = $derived(!!links.uploading[item.path]);
  const link = $derived(links.of(item.path));
  const label = $derived(item.kind === "screenshot" ? "PNG" : duration(item.duration));

  function pictured() {
    loaded = true;
    if (item.thumb) known.add(item.thumb);
  }

  const gameLabel = (name: string) => (name === "Desktop" ? t("Desktop") : name);

  // At the cursor on right-click, under the ⋯ button otherwise; always inside the window.
  async function showMenu(at: DOMRect, align: "start" | "end") {
    if (!menuMounted) {
      menuMounted = true;
      await tick();
    }
    if (!menuEl) return;
    if (!menuEl.matches(":popover-open")) menuEl.showPopover();
    fit(menuEl, at, { align, gap: align === "start" ? 2 : 6 });
    menuEl.querySelector<HTMLElement>("button")?.focus();
  }

  /** Up and down move between the entries, as in any menu. */
  function onMenuKey(e: KeyboardEvent) {
    if (!menuEl || !["ArrowDown", "ArrowUp", "Home", "End"].includes(e.key)) return;
    e.preventDefault();
    e.stopPropagation();
    const entries = [...menuEl.querySelectorAll<HTMLButtonElement>("button:not(:disabled)")];
    const now = entries.indexOf(document.activeElement as HTMLButtonElement);
    const next = e.key === "Home" ? 0 : e.key === "End" ? entries.length - 1 : (now + (e.key === "ArrowDown" ? 1 : -1) + entries.length) % entries.length;
    entries[next]?.focus();
  }

  $effect(() => {
    if (!menuEl) return;
    const node = menuEl;
    const sync = (e: Event) => (menu = (e as ToggleEvent).newState === "open");
    node.addEventListener("toggle", sync);
    return () => node.removeEventListener("toggle", sync);
  });

  /** Where the tag panel opened, while it is open. */
  let tagging = $state<DOMRect | null>(null);
  const tags = $derived(item.tags ?? []);

  let renaming = $state(false);
  let draftTitle = $state("");

  function focusSelect(node: HTMLInputElement) {
    node.focus();
    node.select();
  }

  async function finishRename(keep: boolean) {
    if (!renaming) return;
    renaming = false;
    const to = draftTitle.trim();
    if (keep) await rename(item.id, item.title, to).catch((e) => store.notify(t("Couldn't rename"), String(e)));
  }

  async function act(what: "favorite" | "reveal" | "delete" | "copy" | "link" | "rename" | "tags") {
    menuEl?.hidePopover();
    if (what === "tags") tagging = (moreBtn ?? menuEl)?.getBoundingClientRect() ?? null;
    if (what === "favorite") await api.setFavorite([item.id], !item.favorite);
    if (what === "reveal") await api.revealItem(item.id);
    if (what === "copy") await share.copy(item.path);
    if (what === "link") await share.link(item.path);
    if (what === "rename") {
      draftTitle = item.title;
      renaming = true;
    }
    if (what === "delete") await recycle([item.id], item.title);
  }

  // Dragging a tile hands the file to the system, so it drops into Discord or a folder.
  function drag(e: DragEvent) {
    const icon = item.thumb ?? (item.kind === "screenshot" ? item.path : null);
    if (!icon || selecting) return;
    e.preventDefault();
    startDrag({ item: [item.path], icon }).catch((err) => console.warn("drag failed", err));
  }
</script>

<div
  class="tile"
  data-tile={item.id}
  class:selected
  role="group"
  aria-label={item.title}
  oncontextmenu={(e) => {
    if (selecting) return;
    e.preventDefault();
    showMenu(new DOMRect(e.clientX, e.clientY, 0, 0), "start");
  }}
>
  <button
    type="button"
    class="open"
    onclick={(e) => (selecting || e.ctrlKey || e.shiftKey ? onselect(item, e) : onopen(item))}
    aria-label={selecting ? t("Select {title}", { title: item.title }) : t("Open {title}", { title: item.title })}
    aria-describedby="{id}-about"
    aria-pressed={selecting ? selected : undefined}
    draggable="true"
    ondragstart={drag}
    onpointerenter={() => (resting = window.setTimeout(() => store.warm(item), 350))}
    onpointerleave={() => clearTimeout(resting)}
  >
    <span class="thumb">
      <!-- Hidden in the tray, the pictures are let go so WebView2 can free them. -->
      {#if thumbUrl && store.visible}
        <img src={thumbUrl} alt="" class="real" class:loaded loading="lazy" decoding="async" onload={pictured} />
      {/if}
      {#if selecting}
        <span class="check" class:on={selected} aria-hidden="true" transition:fade>{#if selected}<span transition:fade><Icon name="check" size={14} /></span>{/if}</span>
      {/if}
    </span>
    <!-- Everything about the clip stands under it; the picture itself stays free. -->
    <span class="text">
      <span class="first">
        <!-- Not opened yet: a dot in front of the name, as in a mailbox. -->
        {#if isNew}<span class="unseen" class:hidden={renaming} transition:fade></span>{/if}
        <span class="title" class:hidden={renaming}>{item.title}</span>
        {#if item.favorite}
          <span class="fav" aria-label={t("Favorite")} transition:fade><Icon name="star" size={12} filled /></span>
        {/if}
        <span class="length mono">{label}</span>
      </span>
      <span class="meta" id="{id}-about">
        {#if isNew}<span class="visually-hidden">{t("new")}</span>{/if}
        {#if uploading}
          <span class="uploading" aria-label={t("Uploading")}>{t("Uploading…")}</span>
        {:else}
          {#if kind}<span class="state">{kind}</span><span class="point">·</span>{/if}
          <span class="when">{item.game && !item.title.includes(item.game) ? `${gameLabel(item.game)} · ` : ""}{time(item.created)}</span>
          {#each tags.slice(0, 2) as tag (tag)}<span class="tag">#{tag}</span>{/each}
          {#if tags.length > 2}<span class="tag more-tags">+{tags.length - 2}</span>{/if}
        {/if}
      </span>
    </span>
  </button>

  {#if renaming}
    <input
      class="rename"
      aria-label={t("Name")}
      spellcheck="false"
      bind:value={draftTitle}
      use:focusSelect
      onkeydown={(e) => {
        e.stopPropagation();
        if (e.key === "Enter") finishRename(true);
        else if (e.key === "Escape") finishRename(false);
      }}
      onblur={() => finishRename(true)}
    />
  {/if}
  {#if !selecting}
    <button type="button" class="more" bind:this={moreBtn}
      aria-label={t("More actions")}
      use:tip={t("More")}
      aria-expanded={menu}
      onpointerdown={() => (wasOpen = menu)}
      onclick={() => {
        if (wasOpen) wasOpen = false;
        else if (moreBtn) showMenu(moreBtn.getBoundingClientRect(), "end");
      }}
    >
      <Icon name="more" size={16} />
    </button>
  {/if}
  {#if !selecting && menuMounted}
    <div class="menu tile-menu" role="menu" tabindex="-1" popover="auto" bind:this={menuEl} onkeydown={onMenuKey}>
      <button type="button" class="menu-row" role="menuitem" onclick={() => act("copy")}>
        <Icon name="copy" size={16} />{t("Copy")}
      </button>
      <button type="button" class="menu-row" role="menuitem" disabled={uploading} onclick={() => act("link")}>
        <Icon name="link" size={16} />
        {#if uploading}
          {t("Uploading…")}
        {:else if link}
          {t("Copy link")}<span class="menu-note">{t("{time} left", { time: remaining(link) })}</span>
        {:else}
          {t("Get a link")}<span class="menu-note">{t("72 h")}</span>
        {/if}
      </button>
      <span class="menu-gap" role="separator"></span>
      <button type="button" class="menu-row" role="menuitem" onclick={() => act("favorite")}>
        <Icon name="star" size={16} filled={item.favorite} />{item.favorite ? t("Remove favorite") : t("Favorite")}
      </button>
      <button type="button" class="menu-row" role="menuitem" onclick={() => act("rename")}><Icon name="edit" size={16} />{t("Rename")}</button>
      <button type="button" class="menu-row" role="menuitem" onclick={() => act("tags")}>
        <Icon name="tag" size={16} />{t("Tags")}{#if tags.length}<span class="menu-note">{tags.length}</span>{/if}
      </button>
      <button type="button" class="menu-row" role="menuitem" onclick={() => act("reveal")}><Icon name="folder" size={16} />{t("Show in folder")}</button>
      <span class="menu-gap" role="separator"></span>
      <button type="button" class="menu-row danger" role="menuitem" aria-label="{t("Delete")} · {isWindows ? t("Move to recycle bin") : t("Move to trash")}" onclick={() => act("delete")}>
        <Icon name="trash" size={16} />{t("Delete")}
      </button>
    </div>
  {/if}
  {#if tagging}
    <TagEditor
      {tags}
      anchor={tagging}
      onadd={(tag) => api.tagItems([item.id], [tag], []).catch((e) => store.notify(t("Tags not saved"), String(e)))}
      onremove={(tag) => api.tagItems([item.id], [], [tag]).catch((e) => store.notify(t("Tags not saved"), String(e)))}
      onclose={() => (tagging = null)}
    />
  {/if}
</div>

<style>
  .tile {
    position: relative;
  }
  /* Picked: the whole tile lies on a lighter fill, its corners running along the picture's. */
  .tile::before {
    content: "";
    position: absolute;
    inset: -5px;
    border-radius: calc(var(--radius) + 5px);
    background: var(--chosen);
    opacity: 0;
    transition: opacity 160ms ease;
  }
  .tile.selected::before {
    opacity: 1;
  }
  .open {
    position: relative;
    width: 100%;
    display: flex;
    flex-direction: column;
    gap: 7px;
    padding: 0;
    border: 0;
    background: transparent;
    text-align: left;
    border-radius: var(--radius);
  }
  .thumb {
    position: relative;
    display: block;
    aspect-ratio: 16 / 9;
    border-radius: var(--radius);
    overflow: hidden;
    background: var(--overlay);
    transition: scale 160ms var(--travel);
  }
  .open:active .thumb {
    scale: 0.985;
  }
  .check {
    position: absolute;
    top: 8px;
    left: 8px;
    width: 22px;
    height: 22px;
    border-radius: 50%;
    background: rgb(0 0 0 / 0.55);
    box-shadow: inset 0 0 0 1.5px #fff;
    color: var(--on-accent);
    display: grid;
    place-items: center;
    transition: background-color 160ms ease, box-shadow 160ms ease;
  }
  .check.on {
    background: var(--accent);
    box-shadow: 0 0 0 1.5px rgb(0 0 0 / 0.55);
  }
  .check > span {
    display: grid;
  }
  .real {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
    opacity: 0;
    transition: opacity 260ms ease, transform 400ms var(--travel);
  }
  .real.loaded {
    opacity: 1;
  }
  .open:hover .real {
    transform: scale(1.025);
  }
  .text {
    display: flex;
    flex-direction: column;
    padding: 0 2px;
    min-width: 0;
  }
  .first {
    display: flex;
    align-items: baseline;
    gap: 5px;
    height: 20px;
    line-height: 20px;
    min-width: 0;
  }
  .title {
    min-width: 0;
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .hidden {
    visibility: hidden;
  }
  .unseen {
    align-self: center;
    flex: none;
    width: 6px;
    height: 6px;
    margin-right: 1px;
    border-radius: 50%;
    background: var(--accent);
  }
  .fav {
    display: flex;
    flex: none;
    align-self: center;
    color: var(--accent);
  }
  .length {
    margin-left: auto;
    padding-left: 6px;
    font-size: 12px;
    color: var(--muted);
  }
  .meta {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    height: 17px;
    white-space: nowrap;
    overflow: hidden;
  }
  .selected .meta {
    color: var(--muted);
  }
  .state {
    flex: none;
    color: var(--muted);
    font-weight: 500;
    display: inline-block;
  }
  .state::first-letter {
    text-transform: uppercase;
  }
  /* As far from both words as the dots within the text. */
  .point {
    margin: 0 -2.5px;
  }
  .when {
    flex: 0 1 auto;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .tag {
    flex: 0 2 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    color: var(--muted);
  }
  .more-tags {
    flex: none;
  }
  /* Looping: stands still while Moki is in the background (see app.css). */
  .uploading {
    color: var(--accent);
    animation: pulse 1.2s ease-in-out infinite;
  }
  @keyframes pulse {
    50% {
      opacity: 0.5;
    }
  }
  .rename {
    position: absolute;
    left: -4px;
    right: -4px;
    bottom: 16px;
    height: 24px;
    padding: 0 6px;
    border: 0;
    border-radius: var(--radius-sm);
    background: var(--raised);
    color: var(--ink);
    font: inherit;
    font-weight: 600;
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }
  /* Comes up over the picture under the pointer; the same menu as the right click. */
  .more {
    position: absolute;
    right: 6px;
    top: 6px;
    width: 28px;
    height: 28px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-sm);
    background: rgb(0 0 0 / 0.6);
    color: #fff;
    display: grid;
    place-items: center;
    opacity: 0;
    transition: opacity 160ms ease, background-color 160ms ease;
  }
  .tile:hover .more,
  .more:focus-visible,
  .more[aria-expanded="true"] {
    opacity: 1;
  }
  .more:hover {
    background: rgb(0 0 0 / 0.85);
  }
  .tile-menu {
    position: fixed;
    inset: auto;
    min-width: 172px;
    flex-direction: column;
    opacity: 0;
    transform: translateY(-4px) scale(0.96);
    transition:
      opacity 140ms ease,
      transform 140ms var(--travel),
      display 140ms allow-discrete,
      overlay 140ms allow-discrete;
  }
  .tile-menu:focus {
    outline: none;
  }
  .tile-menu:popover-open {
    display: flex;
    opacity: 1;
    transform: none;
  }
  @starting-style {
    .tile-menu:popover-open {
      opacity: 0;
      transform: translateY(-4px) scale(0.96);
    }
  }
</style>
