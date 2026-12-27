<script lang="ts">
  import { tick } from "svelte";
  import { api, type AppWindow, type Monitor, type Settings } from "../lib/api";
  import { appIcon } from "../lib/appIcons.svelte";
  import { lengthLabel } from "../lib/format";
  import { store } from "../lib/store.svelte";
  import { ticker } from "../lib/ticker.svelte";
  import { pop, swap } from "../lib/motion";
  import { tip } from "../lib/tooltip";
  import Band, { kept } from "./Band.svelte";
  import Icon from "./Icon.svelte";
  import Mark from "./Mark.svelte";
  import Segmented from "./Segmented.svelte";
  import Switch from "./Switch.svelte";
  import { t } from "../lib/i18n.svelte";

  // The recorder, at the left end of the top line: the mark, lit as it is recording or waiting,
  // and in words what it does. The menu draws the mark out to what is being kept, and holds the
  // quick controls. What to record is a short list of three; screens and apps show their
  // choices in a submenu beside it, screens with a picture of what each one shows, so they can
  // be told apart.
  let {
    small = false,
  }: {
    /** Only the sign: no rail below it, or a folded one. The words are in its tooltip then. */
    small?: boolean;
  } = $props();

  type Sub = "screen" | "app";
  let open = $state(false);
  /** The submenu shown beside the menu, if any. */
  let sub = $state<Sub | null>(null);
  let apps = $state<AppWindow[] | null>(null);
  let monitors = $state<Monitor[]>([]);
  /** What each display showed when last looked at, by index; kept so a submenu opened again shows them at once. */
  const pictures = $state<Record<number, string>>({});
  let picturesAt = 0;
  const rows = $state<Partial<Record<Sub, HTMLButtonElement>>>({});
  let flyout = $state<HTMLElement>();
  let hovering = 0;

  // Displays are read each time the menu opens, so a plugged-in screen shows up.
  $effect(() => {
    if (!open) return;
    api
      .listMonitors()
      .then((m) => {
        monitors = m;
        if (sub === "screen") lookAtScreens();
      })
      .catch(() => (monitors = []));
  });

  /**
   * Takes a fresh picture of every display. Each one runs FFmpeg for a moment, so moving the
   * pointer back and forth asks at most every few seconds.
   */
  function lookAtScreens() {
    if (!monitors.length || Date.now() - picturesAt < 3000) return;
    picturesAt = Date.now();
    for (const m of monitors) {
      api
        .monitorPreview(m.index)
        .then((url) => {
          if (url) pictures[m.index] = url;
        })
        .catch(() => {});
    }
  }

  async function openSub(which: Sub | null, focusFirst = false) {
    clearTimeout(hovering);
    sub = which;
    if (which === "screen") lookAtScreens();
    if (which === "app") api.listApps().then((a) => (apps = a)).catch(() => (apps = []));
    if (which && focusFirst) {
      await tick();
      flyout?.querySelector<HTMLElement>("button")?.focus();
    }
  }

  /** Resting on a row opens its submenu (or closes another one) after a moment. */
  function hover(which: Sub | null) {
    clearTimeout(hovering);
    if (which === "screen") lookAtScreens();
    if (sub === which) return;
    hovering = window.setTimeout(() => openSub(which), sub ? 150 : 250);
  }

  function closeSub() {
    const which = sub;
    sub = null;
    if (which) rows[which]?.focus();
  }

  function onRowKey(which: Sub, e: KeyboardEvent) {
    if (e.key !== "ArrowRight") return;
    e.preventDefault();
    openSub(which, true);
  }

  function onFlyoutKey(e: KeyboardEvent) {
    const items = [...(flyout?.querySelectorAll<HTMLElement>("button") ?? [])];
    const at = items.indexOf(document.activeElement as HTMLElement);
    if (e.key === "ArrowDown") items[(at + 1) % items.length]?.focus();
    else if (e.key === "ArrowUp") items[(at - 1 + items.length) % items.length]?.focus();
    else if (e.key === "Home") items[0]?.focus();
    else if (e.key === "End") items[items.length - 1]?.focus();
    else if (e.key === "ArrowLeft" || e.key === "Escape") closeSub();
    else return;
    e.preventDefault();
    e.stopPropagation();
  }

  /** Puts the submenu level with its row, moved up if it would run out of the window. */
  function beside(node: HTMLElement, row: HTMLElement | undefined) {
    let anchor = row;
    const place = () => {
      if (!anchor) return;
      const top = anchor.offsetTop - 4;
      node.style.top = `${top}px`;
      // Its own height, not what is on screen: it grows a little while it comes in.
      const over = (node.offsetParent?.getBoundingClientRect().top ?? 0) + top + node.offsetHeight - (innerHeight - 8);
      if (over > 0) node.style.top = `${top - over}px`;
    };
    place();
    const resize = new ResizeObserver(place);
    resize.observe(node);
    return {
      update(next: HTMLElement | undefined) {
        anchor = next;
        place();
      },
      destroy: () => resize.disconnect(),
    };
  }

  const displayName = (m: Monitor) => (m.primary ? t("Display {n} (main)", { n: m.index + 1 }) : t("Display {n}", { n: m.index + 1 }));
  const sameExe = (a: string | null | undefined, b: string) => !!a && a.toLowerCase() === b.toLowerCase();
  let now = $state(Date.now());
  let root = $state<HTMLElement>();

  $effect(() => {
    // The clock is read off the start time, so it is right again when the window returns.
    if (!store.status.sessionSince || !store.visible) return;
    now = Date.now();
    const timer = setInterval(() => (now = Date.now()), 1000);
    return () => clearInterval(timer);
  });

  /** Screens are recorded under the English name "Desktop" or "Desktop 2"; shown in the page's language. */
  const shown = (target: string) => target.replace(/^Desktop(?= |$)/, t("Desktop"));

  // While it records, light runs from the play symbol back through the two bars: the moment
  // that has just passed is being kept. Not in front, or with motion reduced, it stands lit.
  const PASSING: [number, number, number][] = [
    [0.35, 1, 1],
    [1, 0.55, 1],
    [0.55, 0.35, 1],
  ];
  const beat = ticker(700, () => store.status.state === "recording" && !store.status.sessionSince);
  const lit = $derived.by<[number, number, number]>(() => {
    if (store.status.sessionSince) return Math.floor(now / 1000) % 2 ? [1, 1, 0.45] : [1, 1, 1];
    if (store.status.state === "recording") return beat.n && store.focused ? PASSING[beat.n % PASSING.length] : [1, 1, 1];
    return [0.35, 0.35, 1];
  });
  const color = $derived(store.status.sessionSince ? "var(--live)" : store.status.state === "recording" ? "var(--accent)" : "var(--muted)");
  /** Paused or failed, the mark makes room for another shape: a state is never told by colour alone. */
  const sign = $derived(store.status.state === "error" ? "alert" : store.status.state === "off" ? "pause" : null);

  const settings = $derived(store.settings);
  const held = $derived(kept(store.status, settings));
  const lengths = [15, 30, 60, 120];
  /** The band writes its length only where neither the sentence above it nor a button below does. */
  const unsaid = $derived(!lengths.includes(held.seconds) && (store.status.state !== "recording" || !!store.status.sessionSince));
  const appLabel = $derived(settings?.appExe?.replace(/\.exe$/i, "") ?? t("the app"));

  const headline = $derived.by(() => {
    const s = store.status;
    if (s.sessionSince) {
      const secs = Math.max(0, Math.floor((now - s.sessionSince) / 1000));
      return t("Session {time}", { time: `${Math.floor(secs / 60)}:${String(secs % 60).padStart(2, "0")}` });
    }
    switch (s.state) {
      case "starting":
        return t("Getting ready");
      case "off":
        return t("Paused");
      case "waiting":
        return settings?.source === "app" ? t("Waiting for the app") : t("Waiting for a game");
      case "recording":
        return s.target ? t("Recording {target}", { target: shown(s.target) }) : t("Recording");
      case "error":
        return t("Can't record");
    }
  });

  function keeping(seconds: number) {
    const { target } = store.status;
    // The number and its unit stay on one line.
    const length = lengthLabel(seconds).replace(/ /g, "\u00a0");
    return target ? t("Keeping the last {length} of {target}", { length, target: shown(target) }) : t("Keeping the last {length} of the screen", { length });
  }

  /** The length the pointer is on in the band; the sentence above says it while it is there. */
  let pointed = $state<number | null>(null);
  const preview = $derived.by(() => {
    if (pointed === null) return null;
    return store.status.state === "recording" && !store.status.sessionSince ? keeping(pointed) : `${t("Clip length")}: ${lengthLabel(pointed)}`;
  });

  const detail = $derived.by(() => {
    const s = store.status;
    if (s.sessionSince) {
      return s.target
        ? t("Recording {target}. Press the session key to stop.", { target: shown(s.target) })
        : t("Recording. Press the session key to stop.");
    }
    switch (s.state) {
      case "starting":
        return t("Testing your graphics card");
      case "off":
        return t("Turn recording on to keep clips");
      case "waiting":
        return settings?.source === "app" ? t("Open {app} to start", { app: appLabel }) : t("Start a game to begin");
      case "recording": {
        return keeping(held.seconds);
      }
      case "error":
        return s.error ?? t("Something went wrong");
    }
  });

  async function update(patch: Partial<Settings>) {
    if (!store.settings) return;
    await store.save({ ...store.settings, ...patch });
  }

  /** A choice from a submenu: it closes, the menu stays open with the choice in its row. */
  function choose(patch: Partial<Settings>) {
    closeSub();
    update(patch);
  }

  /** On the button: the game, and under it what is done with it; without a game just the state. */
  const says = $derived.by(() => {
    const s = store.status;
    if (s.target && s.sessionSince) return { what: shown(s.target), how: headline };
    if (s.target && s.state === "recording") return { what: shown(s.target), how: t("Recording") };
    return { what: headline, how: null };
  });

  /** Words too long for the button: pointing at it shows them all. */
  let headlineEl = $state<HTMLElement>();
  let cut = $state(false);
  $effect(() => {
    void says;
    cut = !!headlineEl && (headlineEl.scrollWidth > headlineEl.clientWidth + 1 || headlineEl.scrollHeight > headlineEl.clientHeight + 1);
  });

  function close() {
    clearTimeout(hovering);
    open = false;
    sub = null;
    pointed = null;
  }
</script>

<svelte:window
  onkeydown={(e) => e.key === "Escape" && (sub ? closeSub() : close())}
  onpointerdown={(e) => open && !root?.contains(e.target as Node) && close()}
/>

<div class="status-menu" bind:this={root}>
  <button
    type="button"
    class="recorder"
    class:open
    class:small
    class:failed={store.status.state === "error"}
    aria-expanded={open}
    aria-label={t("Recording: {headline}", { headline })}
    use:tip={(small || cut) && !open ? headline : null}
    onclick={() => (open ? close() : (open = true))}
  >
    <span class="sign">
      {#key sign}<span transition:swap>{#if sign}<Icon name={sign} />{:else}<Mark size={14} {color} {lit} />{/if}</span>{/key}
    </span>
    <span class="says mono">
      <span class="what" class:alone={!says.how} bind:this={headlineEl}>{says.what}</span>
      {#if says.how}<span class="meta">{says.how}</span>{/if}
    </span>
    <span class="chevron"><Icon name="chevronDown" size={14} /></span>
  </button>

  {#if open && settings}
    <div class="popover menu" role="dialog" aria-label={t("Recording")} transition:pop>
      <div class="pop-row">
        <span class="detail mono" class:wrong={store.status.state === "error"}>
          <!-- The sentence keeps its place, so the band does not move under the pointer. -->
          <span class:covered={preview !== null}>{detail}</span>
          {#if preview !== null}<span class="preview" aria-hidden="true">{preview}</span>{/if}
        </span>
        <Switch checked={settings.enabled} label={t("Recording")} onchange={(v) => update({ enabled: v })} />
      </div>
      <div class="drawn"><Band {...held} label={unsaid} onpick={(n) => store.keep(n)} bind:pointed note={false} /></div>
      <div class="pop-row length">
        <span>{t("Clip length")}</span>
        <Segmented
          label={t("Clip length")}
          value={settings.bufferSeconds}
          options={lengths.map((n) => ({ value: n, label: lengthLabel(n) }))}
          onchange={(v) => update({ bufferSeconds: v })}
        />
      </div>
      <span class="menu-gap"></span>
      <button
        type="button"
        class="menu-row"
        class:chosen={settings.source === "game"}
        aria-pressed={settings.source === "game"}
        onpointerenter={() => hover(null)}
        onclick={() => {
          openSub(null);
          update({ source: "game" });
        }}
      >
        <Icon name="game" size={16} />
        <span>{t("Games")}</span>
        <span class="menu-note">{t("Automatic")}</span>
        <span class="more">{#if settings.source === "game"}<span class="tick"><Icon name="check" size={14} /></span>{/if}</span>
      </button>
      <button
        bind:this={rows.screen}
        type="button"
        class="menu-row"
        class:chosen={settings.source === "screen"}
        aria-haspopup="menu"
        aria-expanded={sub === "screen"}
        onpointerenter={() => hover("screen")}
        onkeydown={(e) => onRowKey("screen", e)}
        onclick={(e) => (sub === "screen" ? (sub = null) : openSub("screen", e.detail === 0))}
      >
        <Icon name="desktop" size={16} />
        <span>{t("Whole screen")}</span>
        <span class="menu-note">{t("Display {n}", { n: settings.monitor + 1 })}</span>
        {#if settings.source === "screen"}<span class="tick"><Icon name="check" size={14} /></span>{/if}
        <span class="more"><Icon name="chevronRight" size={14} /></span>
      </button>
      <button
        bind:this={rows.app}
        type="button"
        class="menu-row"
        class:chosen={settings.source === "app"}
        aria-haspopup="menu"
        aria-expanded={sub === "app"}
        onpointerenter={() => hover("app")}
        onkeydown={(e) => onRowKey("app", e)}
        onclick={(e) => (sub === "app" ? (sub = null) : openSub("app", e.detail === 0))}
      >
        <Icon name="app" size={16} />
        <span>{t("One app")}</span>
        <span class="menu-note">{settings.appExe ? appLabel : t("Choose an open app…")}</span>
        {#if settings.source === "app"}<span class="tick"><Icon name="check" size={14} /></span>{/if}
        <span class="more"><Icon name="chevronRight" size={14} /></span>
      </button>

      {#if sub === "screen"}
        <div
          bind:this={flyout}
          class="flyout menu"
          role="menu"
          tabindex="-1"
          aria-label={t("Whole screen")}
          use:beside={rows.screen}
          onkeydown={onFlyoutKey}
          transition:pop
        >
          {#each monitors.length ? monitors : [{ index: 0, width: 16, height: 9, primary: true }] as m (m.index)}
            {@const picked = settings.source === "screen" && settings.monitor === m.index}
            <button type="button" class="menu-row screen" class:chosen={picked} role="menuitemradio" aria-checked={picked} onclick={() => choose({ source: "screen", monitor: m.index })}>
              <span class="shot">
                {#if pictures[m.index]}
                  <img src={pictures[m.index]} alt="" />
                {:else}
                  <span class="outline" style:aspect-ratio="{m.width} / {m.height}"></span>
                {/if}
              </span>
              <span class="words">
                <span>{displayName(m)}</span>
                {#if monitors.length}<span class="meta">{m.width} × {m.height}</span>{/if}
              </span>
              <span class="tick end">{#if picked}<Icon name="check" size={16} />{/if}</span>
            </button>
          {/each}
        </div>
      {:else if sub === "app"}
        <div
          bind:this={flyout}
          class="flyout menu"
          role="menu"
          tabindex="-1"
          aria-label={t("One app")}
          use:beside={rows.app}
          onkeydown={onFlyoutKey}
          transition:pop
        >
          {#if apps === null}
            <div class="waiting" aria-hidden="true"><i></i><i></i><i></i></div>
          {:else}
            <div class="scroll app-list">
              {#each apps as a (a.exe)}
                {@const picked = settings.source === "app" && sameExe(settings.appExe, a.exe)}
                {@const icon = appIcon(a.path)}
                <button type="button" class="menu-row app" class:chosen={picked} role="menuitemradio" aria-checked={picked} onclick={() => choose({ source: "app", appExe: a.exe })}>
                  <span class="app-icon">
                    {#if icon}<img src={icon} alt="" />{:else}<Icon name="app" size={16} />{/if}
                  </span>
                  <span class="words">
                    <span>{a.name}</span>
                    {#if a.title && a.title !== a.name}<span class="meta">{a.title}</span>{/if}
                  </span>
                  <span class="tick end">{#if picked}<Icon name="check" size={16} />{/if}</span>
                </button>
              {:else}
                <div class="meta empty">{t("No open windows found.")}</div>
              {/each}
            </div>
          {/if}
        </div>
      {/if}
    </div>
  {/if}
</div>

<style>
  .status-menu {
    position: relative;
  }
  /* As wide as the rail below it, its sign over the rail's icons, and only as wide as a folded
     one where there is none. The words keep their width and are covered, never squeezed. */
  .recorder {
    display: flex;
    align-items: center;
    gap: 12px;
    width: calc(44px + (var(--side) - 60px) * var(--beside));
    height: 38px;
    padding: 0 0 0 13px;
    overflow: hidden;
    border: 0;
    border-radius: var(--radius);
    background: transparent;
    color: var(--ink);
    font-weight: 600;
    text-align: left;
    transition: transform 120ms var(--travel), background-color 160ms ease;
  }
  .recorder:active {
    transform: scale(0.98);
  }
  .recorder:hover,
  .recorder.open {
    background: var(--surface);
  }
  .sign {
    width: 18px;
    flex: none;
    display: grid;
    place-items: center;
    color: var(--muted);
  }
  .sign > span {
    grid-area: 1 / 1;
    display: grid;
  }
  .says {
    flex: none;
    width: 127px;
    display: flex;
    flex-direction: column;
    line-height: 16px;
  }
  .says,
  .chevron {
    transition: opacity 140ms ease 120ms;
  }
  .small .says,
  .small .chevron {
    opacity: 0;
    transition: opacity 80ms ease;
  }
  .says > span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  /* With no game to name, what it does may take both lines. */
  .says > .alone {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    white-space: normal;
    text-wrap: balance;
  }
  .says .meta {
    line-height: 14px;
    font-weight: 400;
    color: var(--muted);
  }
  .failed,
  .failed .sign,
  .wrong {
    color: var(--danger);
  }
  .chevron {
    display: flex;
    flex: none;
    color: var(--ghost);
  }
  .chevron > :global(svg) {
    transition: transform 200ms var(--travel);
  }
  .open .chevron > :global(svg) {
    transform: rotate(180deg);
  }
  .popover {
    position: absolute;
    top: calc(100% + 4px);
    left: 0;
    z-index: 30;
    width: 318px;
    transform-origin: 24px 0;
    display: flex;
    flex-direction: column;
  }
  .pop-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 2px 12px;
    padding: 6px 8px;
    font-weight: 500;
  }
  .pop-row.length {
    padding: 2px 4px 2px 8px;
  }
  .detail {
    flex: 1;
    min-width: 0;
    text-wrap: pretty;
    position: relative;
  }
  .covered {
    visibility: hidden;
  }
  .preview {
    position: absolute;
    inset: 0 0 auto;
    color: var(--ink);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .drawn {
    padding: 4px 8px 6px;
  }
  .menu-row > span:not(.menu-note, .words) {
    flex: none;
  }
  .menu-note {
    min-width: 0;
    padding-left: 4px;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .tick {
    display: flex;
    color: var(--accent);
  }
  .tick.end {
    width: 16px;
    margin: 0;
  }
  /* The right edge of every row: the way into its submenu, or the check where there is none. */
  .more {
    width: 14px;
    margin-right: -3px;
    display: flex;
    color: var(--ghost);
  }

  /* The submenu sits beside the menu, level with its row. */
  .flyout {
    position: absolute;
    left: calc(100% + 6px);
    width: 290px;
    transform-origin: 0 20px;
    max-height: calc(100vh - 60px);
    display: flex;
    flex-direction: column;
    overflow: hidden auto;
  }
  .menu-row > .words {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .words > span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .words .meta {
    font-weight: 400;
  }
  .screen {
    gap: 12px;
    padding: 6px;
  }
  /* A display: a picture of what it shows now, so it is clear which one is which. */
  .shot {
    width: 104px;
    height: 58px;
    flex: none;
    display: grid;
    place-items: center;
    border-radius: var(--radius-sm);
    background: var(--black);
    overflow: hidden;
  }
  .shot img {
    width: 100%;
    height: 100%;
    object-fit: contain;
  }
  /* Before the picture is there: the display's shape. */
  .outline {
    height: 62%;
    max-width: 80%;
    border: 1.5px solid var(--ghost);
    border-radius: var(--radius-sm);
  }
  /* A display's name may take two lines ("Anzeige 1 (Hauptanzeige)"); the picture is taller anyway. */
  .screen .words > span:first-child {
    white-space: normal;
    overflow-wrap: anywhere;
  }
  .app-list {
    display: flex;
    flex-direction: column;
    max-height: 320px;
  }
  .app {
    min-height: 36px;
  }
  .app-icon {
    width: 20px;
    height: 20px;
    display: grid;
    place-items: center;
    color: var(--muted);
  }
  .app-icon img {
    width: 20px;
    height: 20px;
  }
  .empty {
    padding: 6px 8px;
  }
  /* The list of apps is on its way: three soft bars where it will be. */
  .waiting {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 6px 8px;
  }
  .waiting i {
    height: 24px;
    border-radius: var(--radius-sm);
    background: var(--menu-point);
  }
</style>
