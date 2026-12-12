<script lang="ts">
  import { store, type Filter } from "../lib/store.svelte";
  import { t } from "../lib/i18n.svelte";
  import { tip } from "../lib/tooltip";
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

  function choose(button: HTMLButtonElement, game: string | null, tag: string | null) {
    button.closest<HTMLElement>("[popover]")?.hidePopover();
    store.go({ name: "library", filter: "all", game, tag });
  }

  function position(event: ToggleEvent) {
    if (event.newState !== "open") return;
    const menu = event.currentTarget as HTMLElement;
    const rect = menu.previousElementSibling!.getBoundingClientRect();
    menu.style.left = rect.right + 16 + "px";
    menu.style.top = Math.min(rect.top, innerHeight - menu.offsetHeight - 12) + "px";
    const selected = menu.querySelector<HTMLButtonElement>("[aria-current]");
    (selected ?? menu.querySelector("button"))?.focus();
  }
</script>

<nav class="sidebar panel" class:compact aria-label={t("Library")}>
  <ul class="group">
    {#each sections as s (s.filter)}
      <li class:divider={s.filter === "drafts"}>
        <button
          type="button"
          class="row"
          use:tip={compact ? s.label : null}
          class:current={isActive(s.filter)}
          aria-current={isActive(s.filter) ? "page" : undefined}
          onclick={() => store.go({ name: "library", filter: s.filter, game: null })}
        >
          <Icon name={s.icon} />
          <span class={compact ? "visually-hidden" : "label"}>{s.label}</span>
          <span class={compact ? "visually-hidden" : "count mono"}>{s.count()}</span>
        </button>
      </li>
    {/each}
  </ul>

  {#each groups as group (group.key)}
    {@const games = group.key === "games"}
    {@const active = store.view.name === "library" && (games ? !!store.view.game : !!store.view.tag)}
    {#if group.items.length}
      {#snippet list()}
        <ul class="scroll items">
          {#each group.items as item (item.name)}
            {@const game = games ? item.name : null}
            {@const tag = games ? null : item.name}
            {@const label = games ? gameLabel(item.name) : item.name}
            <li>
              <button
                type="button"
                class="row"
                class:current={isActive("all", game, tag)}
                aria-current={isActive("all", game, tag) ? "page" : undefined}
                onclick={(event) => choose(event.currentTarget, game, tag)}
              >
                {#if games}
                  <span class="initial" aria-hidden="true">{label.slice(0, 1).toUpperCase()}</span>
                {:else}
                  <Icon name="tag" />
                {/if}
                <span class="label" title={label}>{label}</span>
                <span class="count mono">{item.count}</span>
              </button>
            </li>
          {/each}
        </ul>
      {/snippet}
      {#if compact}
        <button
          type="button"
          class="row shortcut"
          class:current={active}
          aria-label={group.title}
          use:tip={group.title}
          popovertarget={"sidebar-" + group.key}
        >
          <Icon name={group.icon} />
        </button>
        <div
          id={"sidebar-" + group.key}
          class="flyout panel"
          popover="auto"
          ontoggle={position}
        >
          <div class="heading">{group.title}</div>
          {@render list()}
        </div>
      {:else}
        <div class="group collection" class:expanded={expanded[group.key]}>
          <button
            type="button"
            class="heading"
            class:active={active && !expanded[group.key]}
            aria-expanded={expanded[group.key]}
            onclick={() => (expanded[group.key] = !expanded[group.key])}
          >
            {group.title}
            <Icon name={expanded[group.key] ? "chevronDown" : "chevronRight"} size={16} />
          </button>
          {#if expanded[group.key]}{@render list()}{/if}
        </div>
      {/if}
    {/if}
  {/each}
</nav>

<style>
  .sidebar {
    width: 220px;
    flex: none;
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 2px;
    min-height: 0;
  }
  .sidebar.compact {
    width: 60px;
    gap: 4px;
  }
  .compact > ul .row, .compact > .shortcut {
    justify-content: center;
    padding: 0;
    height: 42px;
  }
  .compact > .shortcut {
    width: 44px;
    align-self: center;
  }
  .flyout {
    position: fixed;
    inset: auto;
    overflow: hidden;
    margin: 0;
    padding: 8px;
    width: 244px;
    max-height: min(390px, 100vh - 24px);
    border: 1px solid var(--line);
    color: var(--ink);
    box-shadow: 0 8px 32px rgb(0 0 0 / 30%);
  }
  .flyout:popover-open {
    display: flex;
    flex-direction: column;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .group {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 6px;
  }
  /* Games and tags share the height left; each scrolls on its own. */
  .collection {
    padding-block: 0;
  }
  .collection.expanded {
    min-height: 86px;
    flex: 0 1 auto;
  }
  .divider {
    margin-top: 8px;
    padding-top: 8px;
    border-top: 1px solid var(--line);
  }
  .heading {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0 12px;
    height: 32px;
    flex: none;
    background: transparent;
    border: 0;
    border-radius: 12px;
    font-size: 12.5px;
    font-weight: 700;
    color: var(--ghost);
  }
  button.heading:hover {
    background: var(--surface);
    color: var(--ink);
  }
  .heading.active {
    color: var(--accent);
  }
  .items {
    min-height: 0;
    --fade: 12px;
  }
  .row {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 11px;
    height: 38px;
    padding: 0 10px 0 12px;
    border: 0;
    border-radius: var(--r-control);
    background: transparent;
    color: var(--muted);
    font-size: 13.5px;
    font-weight: 500;
    text-align: left;
    transition: background-color 160ms ease, color 160ms ease;
  }
  .row:focus-visible {
    outline-offset: -2px;
  }
  .row:hover {
    background: var(--surface);
    color: var(--ink);
  }
  .row.current {
    background: var(--menu-point);
    color: var(--ink);
    font-weight: 650;
  }
  .row.current .count {
    color: var(--ink);
  }
  .row.current :global(svg) {
    color: var(--accent);
  }
  .label {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .count {
    font-size: 12px;
    font-weight: 400;
    color: var(--ghost);
  }
  .initial {
    width: 24px;
    height: 24px;
    margin-left: -4px;
    flex: none;
    border-radius: 10px;
    color: var(--muted);
    background: var(--raised);
    font-size: 12.5px;
    font-weight: 600;
    display: grid;
    place-items: center;
  }
</style>
