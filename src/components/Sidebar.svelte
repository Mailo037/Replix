<script lang="ts">
  import { store, type Filter } from "../lib/store.svelte";
  import { t } from "../lib/i18n.svelte";
  import { tip } from "../lib/tooltip";
  import { fileUrl } from "../lib/api";
  import { fade, unfold } from "../lib/motion";
  import Bars from "./Bars.svelte";
  import Icon from "./Icon.svelte";

  const sections = $derived<{ filter: Filter; label: string; icon: string; count: () => number }[]>([
    { filter: "all", label: t("Library"), icon: "folder", count: () => store.items.length },
    { filter: "clips", label: t("Clips"), icon: "clips", count: () => store.counts.clips },
    { filter: "screenshots", label: t("Screenshots"), icon: "screenshots", count: () => store.counts.screenshots },
    { filter: "sessions", label: t("Sessions"), icon: "sessions", count: () => store.counts.sessions },
    { filter: "drafts", label: t("Drafts"), icon: "drafts", count: () => store.counts.drafts },
    { filter: "favorites", label: t("Favorites"), icon: "star", count: () => store.counts.favorites },
  ]);

  const gameLabel = (name: string) => (name === "Desktop" ? t("Desktop") : name);

  const isActive = (filter: Filter, game: string | null = null, tag: string | null = null) =>
    store.view.name === "library" && store.view.filter === filter && store.view.game === game && (store.view.tag ?? null) === tag;

  const compact = $derived(store.compactSidebar);
  const expanded = $state({ games: true, tags: true });
  const groups = $derived([
    { key: "games", title: t("Games"), icon: "game", items: store.games },
    { key: "tags", title: t("Tags"), icon: "tag", items: store.tags },
  ] as const);

  /** The newest picture of each game stands for it, as a cover does for a record. */
  const covers = $derived.by(() => {
    const out = new Map<string, string>();
    for (const item of store.items) if (item.game && item.thumb && !out.has(item.game)) out.set(item.game, item.thumb);
    return out;
  });

  function choose(button: HTMLButtonElement, game: string | null, tag: string | null) {
    button.closest<HTMLElement>("[popover]")?.hidePopover();
    store.go({ name: "library", filter: "all", game, tag });
  }

  function position(event: ToggleEvent) {
    if (event.newState !== "open") return;
    const menu = event.currentTarget as HTMLElement;
    const rect = menu.previousElementSibling!.getBoundingClientRect();
    menu.style.left = rect.right + 10 + "px";
    menu.style.top = Math.min(rect.top, innerHeight - menu.offsetHeight - 12) + "px";
    const selected = menu.querySelector<HTMLButtonElement>("[aria-current]");
    (selected ?? menu.querySelector("button"))?.focus();
  }
</script>

<nav class="side" class:compact aria-label={t("Library")} in:fade>
  {#each [sections.slice(0, 4), sections.slice(4)] as part, i (i)}
    <ul class="side-group">
      {#each part as s (s.filter)}
        <li>
          <button
            type="button"
            class="side-row"
            use:tip={compact ? s.label : null}
            aria-current={isActive(s.filter) ? "page" : undefined}
            onclick={() => store.go({ name: "library", filter: s.filter, game: null })}
          >
            <Bars on={isActive(s.filter)} />
            <Icon name={s.icon} />
            <span class="side-word">{s.label}</span>
            <span class="side-count mono">{s.count()}</span>
          </button>
        </li>
      {/each}
    </ul>
  {/each}

  {#each groups as group (group.key)}
    {@const games = group.key === "games"}
    {@const active = store.view.name === "library" && (games ? !!store.view.game : !!store.view.tag)}
    {#if group.items.length}
      {#snippet list()}
        <ul class="scroll side-group items">
          {#each group.items as item (item.name)}
            {@const game = games ? item.name : null}
            {@const tag = games ? null : item.name}
            {@const label = games ? gameLabel(item.name) : item.name}
            {@const cover = games ? covers.get(item.name) : undefined}
            <li>
              <button
                type="button"
                class="side-row"
                aria-current={isActive("all", game, tag) ? "page" : undefined}
                onclick={(event) => choose(event.currentTarget, game, tag)}
              >
                <Bars on={isActive("all", game, tag)} />
                {#if cover && store.visible}
                  <img class="cover" src={fileUrl(cover)} alt="" loading="lazy" decoding="async" />
                {:else}
                  <Icon name={group.icon} />
                {/if}
                <span class="side-word" title={label}>{label}</span>
                <span class="side-count mono">{item.count}</span>
              </button>
            </li>
          {/each}
        </ul>
      {/snippet}
      {#if compact}
        <button
          type="button"
          class="side-row shortcut"
          aria-current={active ? "true" : undefined}
          aria-label={group.title}
          use:tip={group.title}
          popovertarget={"sidebar-" + group.key}
          in:fade
        >
          <Bars on={active} />
          <Icon name={group.icon} />
        </button>
        <div
          id={"sidebar-" + group.key}
          class="flyout menu"
          popover="auto"
          ontoggle={position}
        >
          <div class="menu-head">{group.title}</div>
          {@render list()}
        </div>
      {:else}
        <div class="collection" class:expanded={expanded[group.key]} style:--count={group.items.length} in:fade>
          <button
            type="button"
            class="heading"
            class:active={active && !expanded[group.key]}
            aria-expanded={expanded[group.key]}
            onclick={() => (expanded[group.key] = !expanded[group.key])}
          >
            <Bars on={active && !expanded[group.key]} />
            {group.title}
            <span class="chevron"><Icon name="chevronDown" size={14} /></span>
          </button>
          {#if expanded[group.key]}<div class="unfold" transition:unfold>{@render list()}</div>{/if}
        </div>
      {/if}
    {/if}
  {/each}
</nav>

<style>
  .flyout {
    position: fixed;
    inset: auto;
    overflow: hidden;
    width: 220px;
    max-height: min(390px, 100vh - 24px);
    transform-origin: 0 20px;
    opacity: 0;
    transform: translateX(-4px) scale(0.96);
    transition:
      opacity 140ms ease,
      transform 140ms var(--travel),
      display 140ms allow-discrete,
      overlay 140ms allow-discrete;
  }
  .flyout:popover-open {
    display: flex;
    flex-direction: column;
    opacity: 1;
    transform: none;
  }
  @starting-style {
    .flyout:popover-open {
      opacity: 0;
      transform: translateX(-4px) scale(0.96);
    }
  }
  .flyout .side-row {
    height: 30px;
    padding-right: 8px;
    gap: 10px;
    border-radius: var(--radius-sm);
  }
  .flyout .side-row:hover {
    background: var(--menu-point);
  }
  /* Over the icons, as the headings in the open rail; a long list below never squeezes it. */
  .flyout .menu-head {
    flex: none;
    padding-left: 17px;
  }
  /* The rail's words are faded out while it is folded; the ones in its flyout are not. */
  .flyout .side-row .side-word,
  .flyout .side-row .side-count {
    opacity: 1;
  }
  .flyout .side-row .side-word {
    flex: 1;
    width: auto;
  }
  /* Folded, games and tags are one group of two, as close as the rows above. */
  .shortcut + .flyout + .shortcut {
    margin-top: calc(1px - 16px);
  }
  /* Games and tags share the height left; each scrolls on its own. */
  .collection {
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  /* Never less than its heading and two of its rows, or the one it has. */
  .collection.expanded {
    min-height: calc(28px + min(var(--count), 2) * 33px);
    flex: 0 1 auto;
  }
  .unfold {
    display: flex;
    min-height: 0;
  }
  .heading {
    position: relative;
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 0 14px 0 17px;
    height: 28px;
    flex: none;
    background: transparent;
    border: 0;
    border-radius: var(--radius);
    font-size: 12px;
    font-weight: 500;
    color: var(--ghost);
    transition: color 160ms ease;
  }
  .chevron {
    display: flex;
    transition: transform 200ms var(--travel);
  }
  .heading[aria-expanded="false"] .chevron {
    transform: rotate(-90deg);
  }
  .heading:hover,
  .heading.active {
    color: var(--ink);
  }
  .heading:focus-visible {
    outline-offset: -2px;
  }
  .items {
    flex: 1;
    min-width: 0;
    min-height: 0;
    --fade: 12px;
  }
  /* Centred on the line the icons stand on. */
  .cover {
    width: 20px;
    height: 20px;
    margin: 0 -1px;
    flex: none;
    border-radius: var(--radius-sm);
    object-fit: cover;
    /* A dark game still has an edge on the desk. */
    outline: 1px solid rgb(255 255 255 / 0.12);
    outline-offset: -1px;
  }
</style>
