<script lang="ts">
  import { listen } from "@tauri-apps/api/event";
  import { onDestroy, onMount, untrack } from "svelte";
  import { api, type Draft, type Marker, type Preparing as Step, type Preset } from "../lib/api";
  import { History } from "../lib/editor/history.svelte";
  import { EditorSession } from "../lib/editor/session.svelte";
  import { inRanges } from "../lib/editor/timeline";
  import { currentRound, endEditorRound } from "../lib/editorRound.svelte";
  import { t } from "../lib/i18n.svelte";
  import { share } from "../lib/share";
  import { store } from "../lib/store.svelte";
  import Header from "./editor/Header.svelte";
  import TextLane from "./editor/TextLane.svelte";
  import Player from "./editor/Player.svelte";
  import Preparing from "./editor/Preparing.svelte";
  import Timeline from "./editor/Timeline.svelte";
  import Toolbar from "./editor/Toolbar.svelte";

  // The editor for one clip. What is being changed lives in an EditorSession that its parts
  // share; this file loads the clip, keeps playback and the window in step, and handles the
  // keys, the undo history, saving and exporting.

  let { id }: { id: string } = $props();

  const ed = new EditorSession(untrack(() => id));
  let failure = $state<string | null>(null);
  let progress = $state<number | null>(null);
  /** How far opening the clip is, while it is made ready. */
  let preparing = $state<Step | null>(null);
  let fullscreen = $state(false);
  let viewer = $state<HTMLDivElement>();
  let player = $state<ReturnType<typeof Player>>();

  /** Markers as last saved, so only a change is sent. */
  let savedMarkers = "";
  let markerTimer = 0;

  /** Opening was stopped by hiding the window; it is tried again once the window is back. */
  let interrupted = $state(false);
  /** Counts loads, so an answer to an earlier one cannot overwrite a newer one. */
  let loads = 0;

  onMount(load);

  async function load() {
    interrupted = false;
    const mine = ++loads;
    try {
      const d = await api.openEditor(id, currentRound());
      if (mine !== loads) return;
      ed.load(d, store.settings);
      savedMarkers = JSON.stringify(ed.markers);
    } catch (e) {
      if (mine !== loads) return;
      // Stopped, not failed: the window was hidden while the tracks were being prepared.
      if (e === "stopped") interrupted = true;
      else failure = String(e);
    }
  }

  // Which export this editor waits for; others may run before it.
  let ticket = 0;
  const unlisten = listen<[number, number]>("export-progress", (e) => {
    const [of, share] = e.payload;
    if (progress !== null && of === ticket) progress = share;
  });
  const unlistenPrep = listen<[string, Step]>("editor-progress", (e) => {
    if (e.payload[0] === id && !ed.data) preparing = e.payload[1];
  });
  // The filmstrip is made in the background the first time a clip opens.
  const unlistenStrip = listen<[string, string]>("filmstrip", (e) => {
    if (ed.data && e.payload[0] === id) ed.data.filmstrip = e.payload[1];
  });

  onDestroy(() => {
    ed.rest();
    // A long session's filmstrip and waveforms take a while; nobody needs them now.
    endEditorRound();
    unlisten.then((f) => f());
    unlistenPrep.then((f) => f());
    unlistenStrip.then((f) => f());
  });

  $effect(() => {
    if (!ed.playing) return;
    let frame = requestAnimationFrame(tick);

    function tick() {
      const video = ed.video;
      if (!ed.playing || !video) return;
      if (video.currentTime !== ed.current) ed.current = video.currentTime;
      // Removed parts are jumped over, as they will be in the export.
      const cut = ed.cuts.find(([a, b]) => ed.current >= a && ed.current < b - 0.02);
      if (cut && cut[1] < ed.playEnd) ed.seek(cut[1]);
      else if (ed.current >= ed.playEnd - 0.02) {
        ed.pause();
        ed.seek(ed.playStart);
        return;
      }
      ed.follow();
      frame = requestAnimationFrame(tick);
    }
    return () => cancelAnimationFrame(frame);
  });

  // Hidden in the tray or minimised, nobody is watching: stop decoding video and audio.
  /** The window was hidden since the filmstrip was last asked for. */
  let hiddenSince = false;
  /** This hide already ended the editor's round. */
  let endedForHide = false;

  /**
   * Where the preview was when the window hid: hidden, the video and audio are let go so
   * WebView2 can free their buffers, and coming back they load again from here.
   */
  let resumeAt: number | null = null;

  $effect(() => {
    if (!store.visible) {
      // Once per hide: pausing changes `playing`, which runs this again.
      if (!endedForHide) {
        endEditorRound();
        resumeAt = untrack(() => ed.current);
      }
      endedForHide = true;
      hiddenSince = true;
      if (ed.playing) ed.pause();
      return;
    }
    endedForHide = false;
    // Hiding ended the round and stopped what it was making; back on screen, ask in the new
    // one. The stop may only be reported after the window is back; this runs again then.
    if (interrupted && store.visible) {
      hiddenSince = false;
      load();
    } else if (hiddenSince && ed.data && !ed.data.filmstrip) {
      hiddenSince = false;
      api
        .openEditor(id, currentRound())
        .then((d) => ed.data && !ed.data.filmstrip && (ed.data.filmstrip = d.filmstrip))
        .catch(() => {});
    }
  });

  // Another program in front, perhaps a game: the preview stops, so the page draws nothing
  // until Moki is back.
  $effect(() => {
    if (!store.focused && untrack(() => ed.playing)) ed.pause();
  });

  const hasTimedTracks = $derived(ed.edits.some((e) => e && (e.start != null || e.end != null || (e.silent?.length ?? 0) > 0)));

  $effect(() => {
    // Only depend on `ed.current` (60–144 Hz during playback) when at least one track has
    // time-scoped start/end/silent intervals.
    const now = hasTimedTracks ? ed.current : 0;
    const master = ed.masterVolume;
    const hearing = ed.hearing;
    ed.audios.forEach((audio, i) => {
      if (!audio) return;
      const edit = ed.edits[i];
      // Outside its own start and end the track is silent, as it will be in the export.
      const heard =
        edit?.enabled &&
        !edit.removed &&
        (!hasTimedTracks || (now >= (edit.start ?? 0) && now <= (edit.end ?? Infinity) && !inRanges(edit.silent, now)));
      // The preview can't go above full volume; the export can. The player's own volume
      // (full screen) only changes what is heard here.
      const vol = heard ? Math.min(1, edit.volume * master) * hearing : 0;
      if (audio.volume !== vol) audio.volume = vol;
    });
  });

  // A slow part plays slower in the preview too; the sound keeps its pitch, as in the export.
  $effect(() => {
    const rate = ed.rate;
    if (ed.video && ed.video.playbackRate !== rate) ed.video.playbackRate = rate;
    for (const audio of ed.audios) if (audio && audio.playbackRate !== rate) audio.playbackRate = rate;
  });

  // Markers are part of the clip, not of a draft: a change is saved at once.
  $effect(() => {
    const now = JSON.stringify(ed.markers);
    if (!ed.data || now === savedMarkers) return;
    savedMarkers = now;
    const list = $state.snapshot(ed.markers);
    clearTimeout(markerTimer);
    markerTimer = window.setTimeout(() => {
      api.setMarkers(id, list).catch((e) => store.notify(t("Markers not saved"), String(e)));
    }, 300);
  });

  // Undo history. A quick run of changes (dragging a handle, moving a slider) settles into
  // one entry without running `JSON.stringify` on every drag frame. Bulky text overlay PNGs
  // are interned in `pngPool` so up to 100 history entries stay tiny in memory.
  const history = new History();
  const pngPool = new Map<string, string>();
  const pngIds = new Map<string, string>();
  let nextPngId = 0;
  let settle = 0;
  let dirtyUndo = $state(false);
  let restoring = false;

  function internPng(png: string): string {
    if (!png) return "";
    let key = pngIds.get(png);
    if (!key) {
      key = `@${++nextPngId}`;
      pngIds.set(png, key);
      pngPool.set(key, png);
    }
    return key;
  }

  function serializeState(): string {
    if (!ed.data) return "";
    const d = ed.draft();
    const texts = d.texts?.map((tx) => ({ ...tx, png: internPng(tx.png) }));
    return JSON.stringify({ ...d, texts, markers: $state.snapshot(ed.markers) });
  }

  /** Reads every editable field reactively (O(fields), zero serialization) to notice edits. */
  function touchEditable() {
    void ed.trimStart;
    void ed.trimEnd;
    void ed.vertical;
    void ed.crop.x;
    void ed.crop.y;
    void ed.crop.scale;
    void ed.masterVolume;
    for (const t of ed.edits) {
      void t.enabled;
      void t.volume;
      void t.start;
      void t.end;
      void t.removed;
      for (const s of t.silent ?? []) {
        void s[0];
        void s[1];
      }
    }
    for (const s of ed.splits) void s;
    for (const c of ed.cuts) {
      void c[0];
      void c[1];
    }
    for (const sp of ed.speeds) {
      void sp.start;
      void sp.end;
      void sp.factor;
    }
    for (const tx of ed.texts) {
      void tx.text;
      void tx.x;
      void tx.y;
      void tx.size;
      void tx.height;
      void tx.start;
      void tx.end;
      void tx.png;
    }
    for (const m of ed.markers) {
      void m.at;
      void m.name;
      void m.icon;
    }
  }

  $effect(() => {
    if (!ed.data) return;
    touchEditable();
    if (restoring) return;
    if (!history.committed) {
      history.reset(untrack(serializeState));
      dirtyUndo = false;
      return;
    }
    dirtyUndo = true;
    clearTimeout(settle);
    settle = window.setTimeout(commit, 400);
  });

  function commit() {
    clearTimeout(settle);
    if (!dirtyUndo && history.committed) return;
    history.commit(serializeState());
    dirtyUndo = false;
  }

  function restore(json: string | null) {
    if (json === null) return;
    const d = JSON.parse(json) as Draft & { markers?: Marker[] };
    if (d.texts) {
      for (const tx of d.texts) {
        if (tx.png.startsWith("@")) tx.png = pngPool.get(tx.png) ?? "";
      }
    }
    restoring = true;
    try {
      if (d.markers) ed.markers = d.markers;
      ed.apply(d);
      if (ed.current < ed.trimStart || ed.current > ed.trimEnd) ed.seek(ed.trimStart);
    } finally {
      dirtyUndo = false;
      queueMicrotask(() => (restoring = false));
    }
  }

  function undo() {
    commit();
    restore(history.undo());
  }

  function redo() {
    commit();
    restore(history.redo());
  }

  function togglePart() {
    if (ed.togglePart() === "last") store.notify(t("That's the last part"), t("A clip needs something left in it."));
  }

  function onKey(e: KeyboardEvent) {
    if (fullscreen && e.key === "Escape") {
      e.preventDefault();
      player?.toggleFullscreen();
      return;
    }
    // In full screen, up and down change how loud the preview plays, as in a video player.
    if (fullscreen && (e.key === "ArrowUp" || e.key === "ArrowDown") && !(e.target instanceof HTMLInputElement)) {
      e.preventDefault();
      ed.setListenVolume((ed.listenMuted ? 0 : ed.listenVolume) + (e.key === "ArrowUp" ? 0.1 : -0.1));
      return;
    }
    if (!e.ctrlKey && !e.metaKey && !e.altKey && e.key.toLowerCase() === "f" && !(e.target instanceof HTMLInputElement && e.target.type !== "range")) {
      e.preventDefault();
      player?.toggleFullscreen();
      return;
    }
    // Text fields keep their own undo; sliders don't.
    const target = e.target;
    if ((target instanceof Element && target.matches("input:not([type=range]), textarea")) || !ed.data) return;
    const arrow = e.key === "ArrowLeft" ? -1 : e.key === "ArrowRight" ? 1 : 0;
    // A slider with the focus moves itself with the arrows.
    if (arrow && target instanceof Element && target.matches("input[type=range], [role=slider]")) return;
    if (e.ctrlKey || e.metaKey) {
      const key = e.key.toLowerCase();
      if (arrow && !e.shiftKey) ed.seek(ed.current + arrow);
      else if (key === "z" && !e.shiftKey) undo();
      else if (key === "y" || (key === "z" && e.shiftKey)) redo();
      else if (key === "s") saveDraft();
      else return;
      e.preventDefault();
      return;
    }
    if (e.altKey) return;
    // The arrows go to the clip before or after this one in the library; with Shift they step
    // one frame, with Ctrl (above) one second.
    if (arrow) {
      e.preventDefault();
      if (e.shiftKey) ed.seek(ed.current + arrow / 30);
      else switchTo(arrow);
      return;
    }
    if (e.code === "Space") {
      e.preventDefault();
      ed.toggle();
    } else if (e.key === "i") ed.setStart(ed.current);
    else if (e.key === "o") ed.setEnd(ed.current);
    else if (e.key === "s") ed.splitHere();
    else if (e.key === "m") ed.toggleMarker();
    else if (e.key === ",") ed.jumpMarker(-1);
    else if (e.key === ".") ed.jumpMarker(1);
    else if (e.key === "Delete" || e.key === "Backspace") togglePart();
    else if (e.key === "Escape") back();
  }

  function back() {
    ed.pause();
    store.go(store.lastLibrary);
  }

  /** Opens the clip before (-1) or after (1) this one; at either end of the list nothing happens. */
  function switchTo(step: -1 | 1) {
    const next = store.neighbour(id, step);
    if (!next) return;
    ed.pause();
    store.go({ name: "editor", id: next });
  }

  async function saveDraft() {
    await api.saveDraft(id, ed.title.trim() || t("Untitled clip"), ed.draft());
    store.notify(t("Saved as draft"), t("Find it under Drafts."));
  }

  async function exportAs(preset: Preset) {
    ed.pause();
    progress = 0;
    try {
      ticket = Date.now() * 1000 + Math.floor(Math.random() * 1000);
      const out = await api.exportClip(id, ed.title.trim() || t("Clip"), { ...ed.draft(), preset }, ticket);
      const done = {
        original: t("Saved as MP4."),
        discord: t("Small enough for Discord."),
        gif: t("Saved as GIF."),
        tracks: t("Saved as MKV with every track on its own."),
      }[preset];
      store.notify(t("Export finished"), ed.vertical ? t("{done} Vertical 9:16.", { done }) : done, [
        { label: t("Copy"), icon: "copy", run: () => share.copy(out) },
        { label: t("Show in folder"), icon: "folder", run: () => api.revealPath(out) },
      ]);
    } catch (e) {
      if (String(e) !== "Export cancelled") store.notify(t("Export failed"), String(e));
    } finally {
      progress = null;
    }
  }

  async function saveFrame() {
    await api.saveFrame(id, ed.current);
    store.notify(t("Screenshot saved"), t("It's in your library."));
  }
</script>

<svelte:window onkeydown={onKey} />

<section class="editor">
  <Header {ed} {progress} onback={back} onsave={saveDraft} onexport={exportAs} oncancel={() => api.cancelExport(ticket)} />

  {#if failure}
    <div class="failure">
      <h2>{t("This clip can't be opened")}</h2>
      <p class="meta">{failure}</p>
    </div>
  {:else if ed.data}
    <Player
      bind:this={player}
      bind:viewer
      bind:fullscreen
      {ed}
      onready={() => {
        // A playhead already moved (keys pressed while the video was still loading) stays.
        ed.seek(resumeAt ?? (ed.current > 0 ? ed.current : ed.trimStart));
        resumeAt = null;
      }}
    />
    <Timeline {ed} playerRoom={() => Math.max(0, (viewer?.clientHeight ?? 0) - 120)}>
      {#snippet toolbar()}
        <Toolbar
          {ed}
          canUndo={history.canUndo || dirtyUndo}
          canRedo={history.canRedo}
          onundo={undo}
          onredo={redo}
          ontogglepart={togglePart}
          onframe={saveFrame}
        />
      {/snippet}
      {#snippet lanes()}
        <TextLane {ed} />
      {/snippet}
    </Timeline>
  {:else}
    <Preparing step={preparing} />
  {/if}
</section>

<style>
  .editor {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .failure {
    margin: auto;
    padding: var(--edge);
    text-align: center;
  }
  .failure h2 {
    margin: 0 0 4px;
    font-size: 15px;
    font-weight: 600;
  }
</style>
