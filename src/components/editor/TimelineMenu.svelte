<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { api } from "../../lib/api";
  import { outside } from "../../lib/editor/actions";
  import { trackName } from "../../lib/editor/labels";
  import type { EditorSession } from "../../lib/editor/session.svelte";
  import { nextSpeed, speedAt, speedLabel } from "../../lib/editor/timeline";
  import { position } from "../../lib/format";
  import { t } from "../../lib/i18n.svelte";
  import { pop } from "../../lib/motion";
  import { share } from "../../lib/share";
  import { store } from "../../lib/store.svelte";
  import { programKey, withDefault } from "../../lib/trackDefaults";
  import Icon from "../Icon.svelte";

  /**
   * The timeline's right-click menu. On a lane it works at the time under the pointer:
   * split, take a part out, start and end, a marker, text, a still. On an audio track it adds
   * that track's own: silence it in this part, where it starts and ends, mute, save, remove.
   * On a text's bar it offers that text.
   */
  let {
    ed,
    at,
    track,
    text,
    x,
    y,
    onclose,
  }: {
    ed: EditorSession;
    /** The time right-clicked; null on a track's name, where only its own entries apply. */
    at: number | null;
    /** The audio track right-clicked, by index. */
    track: number | null;
    /** The text whose bar was right-clicked, by index. */
    text: number | null;
    x: number;
    y: number;
    onclose: () => void;
  } = $props();

  let menu = $state<HTMLDivElement>();
  // Where it was opened; moved once it knows its own size.
  let left = $state(untrack(() => x));
  let top = $state(untrack(() => y));

  // Kept inside the window: it opens up or to the left where there is no room.
  onMount(() => {
    if (!menu) return;
    const r = menu.getBoundingClientRect();
    left = Math.max(8, Math.min(x, innerWidth - r.width - 8));
    top = y + r.height > innerHeight - 8 ? Math.max(8, y - r.height) : y;
    menu.querySelector<HTMLButtonElement>("button:not(:disabled)")?.focus();
  });

  const part = $derived(at === null ? null : ed.partAt(at));
  /** Opened on the picture's lane or the ruler: the menu is about the clip at that time. */
  const own = $derived(track === null && text === null);
  const marker = $derived(at === null ? undefined : ed.markerNear(at));
  const partSpeed = $derived(part ? speedAt(ed.speeds, (part.start + part.end) / 2) : 1);
  const edit = $derived(track === null ? undefined : ed.edits[track]);
  const name = $derived(track !== null && ed.data?.tracks[track] ? trackName(ed.data.tracks[track]) : "");
  const silentHere = $derived(track !== null && part ? ed.trackSilentIn(track, part) : false);

  /** Runs a menu entry, then closes the menu: closed first, its props would be gone. */
  const run = (action: () => void) => () => {
    action();
    onclose();
  };

  function togglePart() {
    if (at !== null && ed.togglePart(at) === "last") store.notify(t("That's the last part"), t("A clip needs something left in it."));
  }

  async function saveFrame() {
    if (at === null) return;
    await api.saveFrame(ed.id, at);
    store.notify(t("Screenshot saved"), t("It's in your library."));
  }

  async function extract() {
    const data = ed.data;
    if (!data || track === null || !edit) return;
    const i = track;
    // The part of the track that is heard in the clip.
    const start = Math.max(ed.trimStart, edit.start ?? 0);
    const end = Math.min(ed.trimEnd, edit.end ?? data.duration);
    store.notify(t("Saving audio…"), name);
    try {
      const out = await api.extractTrack(ed.id, i, `${ed.title.trim() || t("Clip")} - ${name}`, start, end);
      store.notify(t("Audio saved"), t("{name} as M4A", { name }), [
        { label: t("Copy"), icon: "copy", run: () => share.copy(out) },
        { label: t("Show in folder"), icon: "folder", run: () => api.revealPath(out) },
      ]);
    } catch (e) {
      store.notify(t("Couldn't save the audio"), String(e));
    }
  }

  /** Keeps how this track sounds now as how it starts in every clip opened without a draft. */
  function keepAsDefault() {
    const settings = store.settings;
    const meta = track === null ? undefined : ed.data?.tracks[track];
    if (!settings || !meta || !edit) return;
    const key = programKey(meta) ?? meta.kind;
    const next = { key, name: meta.name, path: meta.exe ?? null, enabled: edit.enabled, volume: edit.volume };
    store.save({ ...settings, trackDefaults: withDefault(settings.trackDefaults ?? [], next) });
    store.notify(
      t("Default saved"),
      edit.enabled
        ? t("{name} starts at {volume}% in clips you open from now on.", { name, volume: Math.round(edit.volume * 100) })
        : t("{name} starts muted in clips you open from now on.", { name }),
    );
  }

  function removeTrack() {
    if (!edit) return;
    edit.removed = true;
    store.notify(t("Track removed"), t("{name} is left out of the export. Ctrl+Z brings it back.", { name: name || t("Track") }));
  }

  /** Up and down move between the entries, as in any menu. */
  function onKey(e: KeyboardEvent) {
    if (!menu || !["ArrowDown", "ArrowUp", "Home", "End"].includes(e.key)) return;
    e.preventDefault();
    e.stopPropagation();
    const items = [...menu.querySelectorAll<HTMLButtonElement>("button:not(:disabled)")];
    const now = items.indexOf(document.activeElement as HTMLButtonElement);
    const next =
      e.key === "Home" ? 0 : e.key === "End" ? items.length - 1 : (now + (e.key === "ArrowDown" ? 1 : -1) + items.length) % items.length;
    items[next]?.focus();
  }
</script>

{#snippet split(time: number)}
  <button type="button" class="menu-row" role="menuitem" aria-label={t("Split here")} aria-keyshortcuts="S" disabled={!ed.canSplit(time)} onclick={run(() => ed.splitHere(time))}>
    <Icon name="scissors" size={16} />{t("Split")}<span class="menu-note">S</span>
  </button>
{/snippet}

<!-- One or two words each: the menu's name says what they are about, a track, a text or the
     clip at the time under the pointer. -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div
  class="timeline-menu menu"
  role="menu"
  tabindex="-1"
  aria-label={own && at !== null ? t("At {time}", { time: position(at) }) : text !== null ? (ed.texts[text]?.text ?? t("Text")) : name}
  bind:this={menu}
  style:left="{left}px"
  style:top="{top}px"
  use:outside={onclose}
  transition:pop
  onkeydown={onKey}
>
  {#if track !== null && edit}
    <span class="menu-head" aria-hidden="true">{name}</span>
    {#if at !== null}
      {#if part && !part.removed}
        <button type="button" class="menu-row" role="menuitem" onclick={run(() => ed.silenceTrack(track, part, !silentHere))}>
          <Icon name={silentHere ? "speaker" : "mute"} size={16} />{silentHere ? t("Put back") : t("Silence here")}
        </button>
      {/if}
      <button type="button" class="menu-row" role="menuitem" onclick={run(() => ed.setTrackStart(track, at))}>
        <Icon name="chevronRight" size={16} />{t("Start here")}
      </button>
      <button type="button" class="menu-row" role="menuitem" onclick={run(() => ed.setTrackEnd(track, at))}>
        <Icon name="back" size={16} />{t("End here")}
      </button>
      {@render split(at)}
      <span class="menu-gap" role="separator"></span>
    {/if}
    <button type="button" class="menu-row" role="menuitem" aria-label={edit.enabled ? t("Mute {name}", { name }) : t("Unmute {name}", { name })} onclick={run(() => (edit.enabled = !edit.enabled))}>
      <Icon name={edit.enabled ? "mute" : "speaker"} size={16} />{edit.enabled ? t("Mute") : t("Unmute")}
    </button>
    <button type="button" class="menu-row" role="menuitem" onclick={run(extract)}>
      <Icon name="export" size={16} />{t("Save audio")}
    </button>
    <button type="button" class="menu-row" role="menuitem" onclick={run(keepAsDefault)}>
      <Icon name="settings" size={16} />{t("Set as default")}
    </button>
    <span class="menu-gap" role="separator"></span>
    <button type="button" class="menu-row danger" role="menuitem" onclick={run(removeTrack)}>
      <Icon name="trash" size={16} />{t("Remove")}
    </button>
  {/if}

  {#if text !== null && ed.texts[text]}
    <span class="menu-head" aria-hidden="true">{ed.texts[text].text}</span>
    <button type="button" class="menu-row" role="menuitem" onclick={run(() => (ed.selectedText = text))}>
      <Icon name="edit" size={16} />{t("Edit text")}
    </button>
    {#if at !== null}{@render split(at)}{/if}
    <span class="menu-gap" role="separator"></span>
    <button type="button" class="menu-row danger" role="menuitem" onclick={run(() => ed.removeText(text))}>
      <Icon name="trash" size={16} />{t("Remove")}
    </button>
  {/if}

  <!-- On a track or a text the menu is about that; of the clip's own entries only the split
       stays, as it makes the parts a track is silenced in. The rest is on the lane above. -->
  {#if at !== null && own}
    <button type="button" class="menu-row" role="menuitem" aria-label={t("Play from here")} onclick={run(() => { ed.seek(at); ed.play(); })}>
      <Icon name="play" size={16} />{t("Play")}<span class="menu-note">{position(at)}</span>
    </button>
    <button
      type="button"
      class="menu-row"
      role="menuitem"
      aria-label={t("Play this part at {speed}", { speed: speedLabel(nextSpeed(partSpeed)) })}
      disabled={!part || part.removed}
      onclick={run(() => ed.cycleSpeed(at))}
    >
      <Icon name="gauge" size={16} />{speedLabel(nextSpeed(partSpeed))}
    </button>
    <span class="menu-gap" role="separator"></span>
    {@render split(at)}
    <button type="button" class="menu-row" role="menuitem" aria-keyshortcuts="I" onclick={run(() => ed.setStart(at))}>
      <Icon name="chevronRight" size={16} />{t("Start here")}<span class="menu-note">I</span>
    </button>
    <button type="button" class="menu-row" role="menuitem" aria-keyshortcuts="O" onclick={run(() => ed.setEnd(at))}>
      <Icon name="back" size={16} />{t("End here")}<span class="menu-note">O</span>
    </button>
    <span class="menu-gap" role="separator"></span>
    <button type="button" class="menu-row" role="menuitem" aria-keyshortcuts="M" onclick={run(() => ed.toggleMarker(at))}>
      <Icon name="flag" size={16} filled={!!marker} />{marker ? t("Unmark") : t("Mark")}<span class="menu-note">M</span>
    </button>
    <button type="button" class="menu-row" role="menuitem" onclick={run(() => ed.addText(t("Your text"), at))}>
      <Icon name="text" size={16} />{t("Text")}
    </button>
    <button type="button" class="menu-row" role="menuitem" onclick={run(saveFrame)}>
      <Icon name="camera" size={16} />{t("Screenshot")}
    </button>
    <span class="menu-gap" role="separator"></span>
    {#if part?.removed}
      <button type="button" class="menu-row" role="menuitem" aria-keyshortcuts="Delete" onclick={run(togglePart)}>
        <Icon name="restore" size={16} />{t("Put back")}<span class="menu-note">Del</span>
      </button>
    {:else}
      <button type="button" class="menu-row danger" role="menuitem" aria-keyshortcuts="Delete" disabled={!part || ed.kept.length < 2} onclick={run(togglePart)}>
        <Icon name="trash" size={16} />{t("Remove")}<span class="menu-note">Del</span>
      </button>
    {/if}
  {/if}
</div>

<style>
  .timeline-menu {
    position: fixed;
    z-index: 50;
    min-width: 160px;
    max-width: 240px;
    max-height: calc(100vh - 16px);
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    outline: none;
  }
</style>
