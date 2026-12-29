<script lang="ts">
  import { listen } from "@tauri-apps/api/event";
  import { onDestroy, tick, untrack, type Component } from "svelte";
  import { api, type Item, type PendingSave } from "../lib/api";
  import { day, size } from "../lib/format";
  import { inList, store, type Filter } from "../lib/store.svelte";
  import { recycle, undo } from "../lib/undo";
  import { fade, still, TRAVEL } from "../lib/motion";
  import { tip } from "../lib/tooltip";
  import ClipTile from "./ClipTile.svelte";
  import PendingTile from "./PendingTile.svelte";
  import LiveTile from "./LiveTile.svelte";
  import Band, { kept } from "./Band.svelte";
  import Icon from "./Icon.svelte";
  import Mark from "./Mark.svelte";
  import { chooseAndImport } from "../lib/importing";
  import { t, tParts } from "../lib/i18n.svelte";
  import { isMac, isWindows } from "../lib/platform";

  let ImageViewer = $state<Component<{ items: Item[]; index: number; onclose: () => void }> | null>(null);
  let TagEditor = $state<Component<{ tags: string[]; anchor: DOMRect; onadd: (name: string) => void; onremove: (name: string) => void; onclose: () => void }> | null>(null);

  let {
    filter,
    game,
    tag = null,
    away = false,
  }: {
    filter: Filter;
    game: string | null;
    tag?: string | null;
    /** Another page lies in front. The library stays as it is behind it, so coming back is instant. */
    away?: boolean;
  } = $props();
  let query = $state("");
  /** Which screenshot is open in the viewer. */
  let viewing = $state<number | null>(null);
  let selecting = $state(false);
  let selected = $state<string[]>([]);
  /** Where a Shift-click range starts. */
  let anchor: string | null = null;

  // Reset per-view search/selection/scroll when switching sidebar filters while keeping
  // Library mounted (observers, listeners and cached layout stay warm).
  let prevListKey = untrack(() => `${filter}|${game ?? ""}|${tag ?? ""}`);
  $effect(() => {
    const key = `${filter}|${game ?? ""}|${tag ?? ""}`;
    if (key === prevListKey) return;
    prevListKey = key;
    query = "";
    selecting = false;
    selected = [];
    anchor = null;
    viewing = null;
    if (body) body.scrollTop = 0;
    // Another list fades in where the old one was; the tiles they share stay mounted.
    if (!still()) body?.animate({ opacity: [0, 1], translate: ["0 6px", "0 0"] }, { duration: 220, easing: TRAVEL });
  });

  /** Words stand beside the icons for picked clips while all of them fit, which depends on the
      window and the language; without them, pointing at an icon says what it does. */
  let wordy = $state(true);
  let line = $state<HTMLElement>();
  let lineWidth = $state(0);
  $effect(() => {
    void lineWidth;
    void picked;
    void combining;
    if (!line) return;
    // Tried with the words first, and measured before anything is painted.
    wordy = true;
    tick().then(() => (wordy = [...(line?.querySelectorAll("h1, .meta") ?? [])].every((x) => x.scrollWidth <= x.clientWidth + 1)));
  });

  $effect(() => {
    if (viewing !== null && !ImageViewer) {
      import("./ImageViewer.svelte").then((m) => (ImageViewer = m.default));
    }
  });

  const titles = $derived<Record<Filter, string>>({
    all: t("Library"),
    clips: t("Clips"),
    screenshots: t("Screenshots"),
    sessions: t("Sessions"),
    drafts: t("Drafts"),
    favorites: t("Favorites"),
  });

  const gameLabel = (name: string) => (name === "Desktop" ? t("Desktop") : name);

  const visible = $derived.by(() => {
    const q = query.trim().toLowerCase();
    // "#win" looks for the tag; plain words find titles, games and tags alike.
    const word = q.replace(/^#/, "");
    return store.items.filter((i) => {
      if (!inList(i, filter, game, tag)) return false;
      if (!q) return true;
      if (q.startsWith("#")) return (i.tags ?? []).some((x) => x.toLowerCase().includes(word));
      return i.title.toLowerCase().includes(q) || i.game.toLowerCase().includes(q) || (i.tags ?? []).some((x) => x.toLowerCase().includes(word));
    });
  });

  /** Saves still being written that belong in this list. */
  const waiting = $derived.by(() => {
    const q = query.trim().toLowerCase();
    return store.placeholders.filter((p) => {
      // A clip still being saved has no tags yet.
      if (tag) return false;
      if (game && p.game !== game) return false;
      if (filter === "clips" && p.kind !== "clip") return false;
      if (filter === "sessions" && p.kind !== "session") return false;
      if (filter === "screenshots" || filter === "drafts" || filter === "favorites") return false;
      return !q || p.title.toLowerCase().includes(q) || p.game.toLowerCase().includes(q);
    });
  });

  /** The session being recorded right now, if it belongs in this list. */
  const live = $derived.by(() => {
    const { sessionSince: since, target } = store.status;
    if (!since || tag || (filter !== "all" && filter !== "sessions")) return null;
    const name = target ?? "";
    if (game && name !== game) return null;
    const title = `${name} session`.trim();
    const q = query.trim().toLowerCase();
    if (q && !title.toLowerCase().includes(q)) return null;
    return { since, game: name, title };
  });

  type Entry =
    | { key: string; live: NonNullable<typeof live> }
    | { key: string; save: PendingSave }
    | { key: string; item: Item };

  const groups = $derived.by(() => {
    const out: { label: string; entries: Entry[] }[] = [];
    const add = (label: string, entry: Entry) => {
      const last = out[out.length - 1];
      if (last?.label === label) last.entries.push(entry);
      else out.push({ label, entries: [entry] });
    };
    // What is being recorded and saved is the newest, so it leads its day.
    if (live) add(day(Date.now()), { key: "live", live });
    for (const save of waiting) add(day(save.created), { key: save.id, save });
    for (const item of visible) add(day(item.created), { key: item.id, item });
    return out;
  });

  // Only the tiles near the window exist. A library of thousands of clips would otherwise
  // be thousands of tiles and pictures held in memory, most of them never looked at. Each
  // day is cut into rows; a row away from view is an empty box of the
  // height its tiles would have, so the scroll bar and position stay as they are.
  const GAP_X = 14;
  const GAP_Y = 16;
  const MIN_TILE = 200;
  const ROWS = 1;
  /** Under a thumbnail: the gap, the title and the line below it. */
  const TEXT = 45;

  let body = $state<HTMLElement>();
  let width = $state(0);
  const cols = $derived(Math.max(1, Math.floor((width + GAP_X) / (MIN_TILE + GAP_X))));
  /** A row is as high as a 16:9 thumbnail of the column's width and the text under it. The
      grid is given this height too, so a box away from view is exactly as tall as its tiles. */
  const rowHeight = $derived(((Math.max(width, MIN_TILE) - (cols - 1) * GAP_X) / cols) * (9 / 16) + TEXT);

  const days = $derived.by(() => {
    const per = cols * ROWS;
    let index = 0;
    return groups.map((group) => {
      const blocks: { key: string; index: number; rows: number; entries: Entry[] }[] = [];
      for (let i = 0; i < group.entries.length; i += per) {
        const entries = group.entries.slice(i, i + per);
        blocks.push({ key: `${group.label}#${i / per}`, index: index++, rows: Math.ceil(entries.length / cols), entries });
      }
      return { label: group.label, count: group.entries.length, blocks };
    });
  });

  /** Blocks in or near the window, by key, as the observer last saw them. */
  let near = $state<Record<string, boolean>>({});
  let observer: IntersectionObserver | undefined;
  const blockKeys = new WeakMap<Element, string>();

  /** Until the observer has looked at a block, the first ones count as in view. */
  const shown = (block: { key: string; index: number }) => near[block.key] ?? block.index < 5;

  function watch(node: HTMLElement, key: string) {
    observer ??= new IntersectionObserver(
      (seen) => {
        // Behind another page nothing counts as in view; the tiles wait for the way back.
        if (away) return;
        for (const entry of seen) {
          const k = blockKeys.get(entry.target);
          if (k !== undefined && near[k] !== entry.isIntersecting) near[k] = entry.isIntersecting;
        }
      },
      // A screen or so ahead in both directions, so scrolling does not show empty boxes.
      { root: node.closest(".body"), rootMargin: "900px 0px" },
    );
    blockKeys.set(node, key);
    observer.observe(node);
    return {
      update(next: string) {
        blockKeys.set(node, (key = next));
      },
      destroy() {
        observer?.unobserve(node);
        delete near[key];
      },
    };
  }

  $effect(() => {
    const node = body;
    if (!node) return;
    const measure = () => {
      const style = getComputedStyle(node);
      width = node.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight);
    };
    measure();
    const resize = new ResizeObserver(measure);
    resize.observe(node);
    return () => {
      resize.disconnect();
      observer?.disconnect();
      observer = undefined;
    };
  });

  // A clip that comes or goes: the others glide to their new places instead of jumping there.
  // Only when the list itself changed, not the search, the page or the window's width.
  let laid = { list: "", count: 0 };
  $effect.pre(() => {
    const count = visible.length + waiting.length;
    const list = `${filter}|${game ?? ""}|${tag ?? ""}|${query}|${cols}`;
    const changed = laid.list === list && laid.count !== count && laid.count > 0;
    laid = { list, count };
    const node = untrack(() => body);
    if (changed && node && !untrack(() => away) && !still()) glide(node);
  });

  function glide(node: HTMLElement) {
    const tiles = () => [...node.querySelectorAll<HTMLElement>("[data-tile]")];
    const before = new Map(tiles().map((el) => [el.dataset.tile, el.getBoundingClientRect()]));
    tick().then(() => {
      // All measured first, then all moved, so the page is laid out only once.
      const after = tiles().map((el) => ({ el, was: before.get(el.dataset.tile), now: el.getBoundingClientRect() }));
      for (const { el, was, now } of after) {
        if (now.bottom < 0 || now.top > innerHeight) continue;
        const timing = { duration: 260, easing: TRAVEL };
        if (!was) el.animate({ opacity: [0, 1], scale: [0.97, 1] }, timing);
        else if (was.left !== now.left || was.top !== now.top) {
          el.animate({ translate: [`${was.left - now.left}px ${was.top - now.top}px`, "0 0"] }, timing);
        }
      }
    });
  }

  const shots = $derived(visible.filter((i) => i.kind === "screenshot"));

  /** No clip was ever saved: the band shows what one would hold. */
  const nothingYet = $derived(!query && (filter === "clips" || (filter === "all" && store.items.length === 0)));
  const held = $derived(kept(store.status, store.settings));
  const clipKey = $derived(store.settings?.hotkeys.clip.replace("+", " + ") ?? "Alt + C");

  const totalSize = $derived(visible.reduce((sum, i) => sum + i.size, 0));
  const selectedIds = $derived(new Set(selected));
  const picked = $derived(visible.filter((i) => selectedIds.has(i.id)));
  const pickedSize = $derived(picked.reduce((sum, i) => sum + i.size, 0));

  // A different list starts a fresh selection.
  $effect(() => {
    void filter;
    void game;
    void tag;
    stopSelecting();
  });

  function open(item: Item) {
    if (item.kind === "screenshot") viewing = shots.indexOf(item);
    else store.go({ name: "editor", id: item.id });
  }

  function select(item: Item, e: MouseEvent) {
    selecting = true;
    if (e.shiftKey && anchor) {
      const ids = visible.map((i) => i.id);
      const [a, b] = [ids.indexOf(anchor), ids.indexOf(item.id)].sort((x, y) => x - y);
      if (a >= 0) {
        selected = [...new Set([...selected, ...ids.slice(a, b + 1)])];
        return;
      }
    }
    selected = selected.includes(item.id) ? selected.filter((id) => id !== item.id) : [...selected, item.id];
    anchor = item.id;
  }

  function stopSelecting() {
    selecting = false;
    selected = [];
    anchor = null;
  }

  async function favoritePicked() {
    const on = picked.some((i) => !i.favorite);
    // Counted first: in Favorites, unstarred items leave the selection once the change lands.
    const count = picked.length;
    await api.setFavorite(picked.map((i) => i.id), on);
    store.notify(on ? t("Added to favorites") : t("Removed from favorites"), t("{n} items", { n: count }));
  }

  /** Where the tag panel for the selection opened, while it is open. */
  let tagging = $state<DOMRect | null>(null);
  /** Every tag any picked clip wears; adding or removing one changes all of them. */
  const pickedTags = $derived.by(() => {
    const out: string[] = [];
    for (const i of picked) for (const x of i.tags ?? []) if (!out.some((y) => y.toLowerCase() === x.toLowerCase())) out.push(x);
    return out;
  });

  function tagPicked(add: string[], remove: string[]) {
    api.tagItems(picked.map((i) => i.id), add, remove).catch((e) => store.notify(t("Tags not saved"), String(e)));
  }

  /** A montage being made from picked clips: its ticket, how far it got and how many clips. */
  let combining = $state<{ ticket: number; progress: number; count: number } | null>(null);
  /** Pictures cannot go into a montage. */
  const combinable = $derived(picked.filter((i) => i.kind !== "screenshot"));
  const stopProgress = listen<[number, number]>("export-progress", (e) => {
    if (combining && e.payload[0] === combining.ticket) combining.progress = e.payload[1];
  });
  onDestroy(() => stopProgress.then((f) => f()));

  async function combinePicked() {
    const ids = combinable.map((i) => i.id);
    const ticket = Date.now() * 1000 + Math.floor(Math.random() * 1000);
    combining = { ticket, progress: 0, count: ids.length };
    stopSelecting();
    try {
      const id = await api.combineClips(ids, t("Montage"), ticket);
      store.notify(t("Montage saved"), t("{n} clips, one after another", { n: ids.length }), {
        label: t("Open"),
        run: () => store.go({ name: "editor", id }),
      });
    } catch (e) {
      if (String(e) !== "Export cancelled") store.notify(t("Couldn't combine the clips"), String(e));
    } finally {
      combining = null;
    }
  }

  async function copyPicked() {
    await api.copyItems(picked.map((i) => i.id));
    store.notify(t("Copied"), t("Paste into Discord, a chat or a folder."));
  }

  async function deletePicked() {
    const count = picked.length;
    const ids = picked.map((i) => i.id);
    stopSelecting();
    await recycle(ids, count === 1 ? (picked[0]?.title ?? t("{n} items", { n: count })) : t("{n} items", { n: count }));
  }

  function clearSearch() {
    query = "";
    search?.focus();
  }

  let search = $state<HTMLInputElement>();

  function onKey(e: KeyboardEvent) {
    if (away) return;
    const typing = (e.target as HTMLElement).closest("input, textarea, select");
    if (viewing !== null) return;
    const mod = e.ctrlKey || e.metaKey;
    if ((mod && !e.shiftKey && e.key.toLowerCase() === "f") || (!typing && e.key === "/")) {
      e.preventDefault();
      search?.focus();
      search?.select();
    } else if (mod && !e.shiftKey && e.key.toLowerCase() === "e" && visible.length) {
      e.preventDefault();
      if (selecting) stopSelecting();
      else selecting = true;
    } else if (e.key === "Escape" && typing === search) {
      if (query) query = "";
      else search?.blur();
    } else if (e.key === "Escape") {
      if (selecting) stopSelecting();
    } else if (!typing && (e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "a" && visible.length) {
      e.preventDefault();
      selecting = true;
      selected = visible.map((i) => i.id);
    } else if (!typing && (e.ctrlKey || e.metaKey) && !e.shiftKey && e.key.toLowerCase() === "z") {
      e.preventDefault();
      undo.last();
    } else if (!typing && e.key === "Delete" && picked.length) {
      deletePicked();
    }
  }
</script>

<svelte:window onkeydown={onKey} />

{#snippet pickedAction(icon: string, label: string, run: (e: MouseEvent & { currentTarget: HTMLButtonElement }) => void, hint?: string)}
  <button type="button" class="btn" class:danger={icon === "trash"} aria-label={label} use:tip={wordy ? hint : hint ? `${label} · ${hint}` : label} onclick={run}>
    <Icon name={icon} size={16} />{#if wordy}{label}{/if}
  </button>
{/snippet}

<!-- A montage being made: how far it is, and the way to stop it, whatever else the line shows. -->
{#snippet montage(at: NonNullable<typeof combining>)}
  <span class="meta" role="status" in:fade>{t("Combining {n} clips… {percent}%", { n: at.count, percent: Math.round(at.progress * 100) })}</span>
  <button type="button" class="btn ghost" in:fade onclick={() => api.cancelExport(at.ticket)}>{t("Cancel")}</button>
{/snippet}

<section class="library">
  <header class="topline" data-tauri-drag-region>
    {#if selecting}
      <div class="line" data-tauri-drag-region in:fade bind:this={line} bind:clientWidth={lineWidth}>
        <h1 class="mono" data-tauri-drag-region>{selected.length ? t("{n} selected", { n: selected.length }) : t("Select clips")}</h1>
        {#if combining}
          {@render montage(combining)}
        {:else}
          <span class="meta" class:sum={selected.length} data-tauri-drag-region>{selected.length ? size(pickedSize) : t("Click to pick, Shift for a range")}</span>
        {/if}
        <span class="grow" data-tauri-drag-region></span>
        {#if picked.length}
          <div class="actions" class:wordy role="toolbar" aria-label={t("Selected clips")} in:fade>
            {@render pickedAction("copy", t("Copy"), copyPicked)}
            {@render pickedAction("star", picked.every((i) => i.favorite) ? t("Remove favorite") : t("Favorite"), favoritePicked)}
            {@render pickedAction("tag", t("Tag"), (e) => (tagging = e.currentTarget.getBoundingClientRect()))}
            {#if combinable.length >= 2 && !combining}
              {@render pickedAction("combine", t("Combine"), combinePicked, t("Join them into one clip, oldest first"))}
            {/if}
            {@render pickedAction("trash", t("Delete"), deletePicked, isWindows ? t("Move to recycle bin") : t("Move to trash"))}
          </div>
        {/if}
        <button type="button" class="btn ghost" onclick={() => (selected = visible.map((i) => i.id))}>{t("Select all")}</button>
        <button type="button" class="btn primary" onclick={stopSelecting}>{t("Done")}</button>
      </div>
    {:else}
      <div class="line" data-tauri-drag-region in:fade>
        <h1 data-tauri-drag-region>{tag !== null ? `#${tag}` : game === null ? titles[filter] : gameLabel(game)}</h1>
        {#if combining}
          {@render montage(combining)}
        {:else if visible.length}
          <span class="meta sum" data-tauri-drag-region>{filter === "clips" ? t("{n} clips", { n: visible.length }) : t("{n} items", { n: visible.length })} · {size(totalSize)}</span>
        {/if}
        <span class="grow" data-tauri-drag-region></span>
        <div class="search field">
          <label>
            <Icon name="search" size={16} />
            <input type="search" placeholder={t("Search clips")} aria-label={t("Search clips")} spellcheck="false" bind:value={query} bind:this={search} />
            {#if !query}<span class="search-key" aria-hidden="true">{isMac ? "⌘F" : "Ctrl+F"}</span>{/if}
          </label>
          {#if query}
            <button type="button" class="clear" aria-label={t("Clear search")} onclick={clearSearch} transition:fade>
              <Icon name="close" size={14} />
            </button>
          {/if}
        </div>
        <button
          type="button"
          class="icon-btn"
          aria-label={t("Import videos and pictures")}
          use:tip={t("Import videos and pictures · or drop them here")}
          onclick={chooseAndImport}
        >
          <Icon name="import" />
        </button>
        {#if store.items.length}
          <button type="button" class="btn ghost" disabled={!visible.length} use:tip={isMac ? t("Select") + " · ⌘E" : t("Select · Ctrl+E")} onclick={() => (selecting = true)}>{t("Select")}</button>
        {/if}
      </div>
    {/if}
  </header>

  <div class="scroll body" bind:this={body} style:--cols={cols} style:--row="{rowHeight}px">
    {#if store.loaded && visible.length === 0 && waiting.length === 0 && !live}
      <div class="empty">
        {#if nothingYet}<Band {...held} label onpick={(n) => store.keep(n)} />{:else}<Mark size={34} color="var(--ghost)" />{/if}
        {#if query}
          <h2>{t("Nothing matches “{query}”", { query })}</h2>
          <p>{t("Try a game name or part of a title.")}</p>
          <button type="button" class="btn" onclick={clearSearch}>{t("Clear search")}</button>
        {:else if filter === "screenshots" || filter === "sessions"}
          {@const screenshot = filter === "screenshots"}
          {@const key = screenshot ? store.settings?.hotkeys.screenshot : store.settings?.hotkeys.session}
          <h2>{t("Nothing here yet")}</h2>
          <p>{screenshot ? t("Take screenshot") : t("Start or stop session")} <kbd>{key || t("Not set")}</kbd></p>
        {:else if nothingYet}
          <h2>{t("No clips yet")}</h2>
          {#if store.status.state === "off"}
            <p>{t("Turn recording on to keep clips")}</p>
          {:else if !clipKey}
            <p>{t("Save clip")} <kbd>{t("Not set")}</kbd></p>
          {:else}
            <p>{#each tParts("Play something and press {key} to keep the last {n} seconds.", { n: held.seconds }) as part}{#if part === "{key}"}<kbd>{clipKey}</kbd>{:else}{part}{/if}{/each}</p>
          {/if}
          <button type="button" class="btn" onclick={chooseAndImport}><Icon name="import" size={16} />{t("Import videos and pictures")}</button>
        {:else}
          <h2>{t("Nothing here yet")}</h2>
          <p>
            {filter === "favorites"
              ? t("Star a clip to find it here.")
              : filter === "drafts"
                ? t("Clips you save as a draft in the editor show up here.")
                : t("Your clips will show up here.")}
          </p>
        {/if}
      </div>
    {/if}

    {#each days as group (group.label)}
      <section class="group" aria-label={group.label}>
        <h2>{group.label}<span class="meta">{group.count}</span></h2>
        {#each group.blocks as block (block.key)}
          <!-- One element in view or not, so the observer keeps watching the same box. -->
          <div
            class="grid block"
            class:shown={shown(block)}
            use:watch={block.key}
            style:height={shown(block) ? undefined : `${block.rows * rowHeight + (block.rows - 1) * GAP_Y}px`}
          >
            {#if shown(block)}
              {#each block.entries as entry (entry.key)}
                {#if "live" in entry}
                  <LiveTile {...entry.live} />
                {:else if "save" in entry}
                  <PendingTile save={entry.save} />
                {:else}
                  <ClipTile item={entry.item} onopen={open} onselect={select} {selecting} selected={selectedIds.has(entry.item.id)} />
                {/if}
              {/each}
            {/if}
          </div>
        {/each}
      </section>
    {/each}
  </div>
</section>

{#if tagging && picked.length}
  {#await TagEditor ? Promise.resolve(TagEditor) : import("./TagEditor.svelte").then((m) => (TagEditor = m.default)) then Editor}
    <Editor
      tags={pickedTags}
      anchor={tagging}
      onadd={(name) => tagPicked([name], [])}
      onremove={(name) => tagPicked([], [name])}
      onclose={() => (tagging = null)}
    />
  {/await}
{/if}

{#if viewing !== null && shots.length && ImageViewer}
  <ImageViewer items={shots} bind:index={viewing} onclose={() => (viewing = null)} />
{/if}

<style>
  .library {
    position: relative;
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  /* Begins after the rail's button, which stands at the rail's edge. */
  header {
    --start: var(--lead-side);
  }
  .line {
    flex: 1;
    min-width: 0;
    align-self: stretch;
    display: flex;
    align-items: center;
    gap: 4px;
  }
  /* The quiet words give way first, the title only once they are gone. */
  .line .meta {
    flex-shrink: 99;
  }
  .actions {
    display: flex;
  }
  .actions:not(.wordy) > .btn {
    width: 32px;
    padding: 0;
  }
  .search {
    flex: 0 1 220px;
    min-width: 110px;
    margin-right: 4px;
    padding-right: 6px;
    cursor: text;
  }
  .search label {
    display: flex;
    align-items: center;
    gap: 8px;
    flex: 1;
    min-width: 0;
    cursor: text;
  }
  .search label > :global(svg) {
    flex: none;
  }
  .search-key {
    flex: none;
    margin-right: 4px;
    font-size: 12px;
    pointer-events: none;
    transition: opacity 160ms ease;
  }
  .search:focus-within .search-key {
    opacity: 0;
  }
  .search input::-webkit-search-cancel-button {
    display: none;
  }
  .clear {
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    margin: -3px 0;
    padding: 0;
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--muted);
  }
  .clear:hover {
    background: var(--surface);
    color: var(--ink);
  }
  @media (max-width: 1060px) {
    .search-key,
    .sum {
      display: none;
    }
  }
  .body {
    flex: 1;
    min-height: 0;
    padding: 14px var(--edge) 28px;
    display: flex;
    flex-direction: column;
    gap: 22px;
    /* The fades of .scroll would have the whole list drawn through a mask on every frame. Here
       the sheet's own colour is laid over its two ends instead, which looks the same. */
    mask-image: none;
    animation: none;
  }
  .library::before,
  .library::after {
    content: "";
    position: absolute;
    left: 0;
    right: 0;
    z-index: 1;
    pointer-events: none;
  }
  .library::before {
    top: var(--bar);
    height: 6px;
    background: linear-gradient(to bottom, var(--canvas), transparent);
  }
  .library::after {
    bottom: 0;
    height: 28px;
    background: linear-gradient(to top, var(--canvas), transparent);
  }
  .group {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  /* A row of a day. Away from view it is an empty box of the same height (see `days`);
     the gap between blocks is the gap between rows, so a day reads as one grid. */
  .block {
    flex: none;
    contain: layout style;
  }
  .block + .block {
    margin-top: 10px;
  }
  .block:not(.shown) {
    contain: strict;
  }
  .group h2 {
    display: flex;
    align-items: baseline;
    gap: 7px;
    margin: 0;
    font-size: 13px;
    font-weight: 600;
    letter-spacing: 0;
  }
  .group h2 .meta {
    font-weight: 400;
  }
  /* The column count comes from the script, which sizes the empty boxes by it. */
  .grid {
    display: grid;
    grid-template-columns: repeat(var(--cols, 4), minmax(0, 1fr));
    grid-auto-rows: var(--row, auto);
    gap: 16px 14px;
  }
  .empty {
    margin: auto;
    max-width: min(100%, 360px);
    padding: 0 0 48px;
    text-align: center;
    display: flex;
    flex-direction: column;
    align-items: center;
  }
  .empty .btn {
    margin-top: 12px;
  }
  .empty h2 {
    overflow-wrap: anywhere;
    margin: 18px 0 4px;
    font-size: 15px;
    font-weight: 600;
  }
  .empty p {
    margin: 0;
    color: var(--muted);
    text-wrap: pretty;
  }
</style>
