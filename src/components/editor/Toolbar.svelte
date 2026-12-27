<script lang="ts">
  import type { EditorSession } from "../../lib/editor/session.svelte";
  import { speedAt, speedLabel } from "../../lib/editor/timeline";
  import { position } from "../../lib/format";
  import { t, tParts } from "../../lib/i18n.svelte";
  import { tip } from "../../lib/tooltip";
  import { MediaQuery } from "svelte/reactivity";
  import Icon from "../Icon.svelte";
  import Segmented from "../Segmented.svelte";
  import Slider from "../Slider.svelte";

  let {
    ed,
    canUndo,
    canRedo,
    onundo,
    onredo,
    ontogglepart,
    onframe,
  }: {
    ed: EditorSession;
    canUndo: boolean;
    canRedo: boolean;
    onundo: () => void;
    onredo: () => void;
    ontogglepart: () => void;
    onframe: () => void;
  } = $props();

  /** No room for words beside the icons; pointing at one says what it does. */
  const narrow = new MediaQuery("max-width: 1240px");

  /** How fast the part under the playhead plays. */
  const partSpeed = $derived(ed.here ? speedAt(ed.speeds, (ed.here.start + ed.here.end) / 2) : 1);
</script>

<!-- What changes the clip on the left, playing it in the very middle, under the picture's own
     play button; the clock follows it, and how the clip comes out is on the right. -->
<div class="toolbar">
  <div class="tools">
    <button type="button" class="tool" aria-label={t("Split")} use:tip={t("Split at the playhead · S")} onclick={() => ed.splitHere()}>
      <Icon name="scissors" size={16} />{#if !narrow.current}{t("Split")}{/if}
    </button>
    <button
      type="button"
      class="tool"
      disabled={!ed.here || ed.parts.length < 2}
      aria-label={ed.here?.removed ? t("Put back") : t("Remove")}
      use:tip={ed.here?.removed ? t("Put this part back · Del") : t("Remove the part under the playhead · Del")}
      onclick={ontogglepart}
    >
      <Icon name={ed.here?.removed ? "restore" : "trash"} size={16} />{#if !narrow.current}{ed.here?.removed ? t("Put back") : t("Remove")}{/if}
    </button>
    <button
      type="button"
      class="tool"
      class:on={partSpeed < 1}
      disabled={!ed.here || ed.here.removed}
      aria-label={t("Speed of this part: {speed}", { speed: speedLabel(partSpeed) })}
      use:tip={t("Play the part under the playhead slower · ½×, ¼×, then normal again")}
      onclick={() => ed.cycleSpeed()}
    >
      <Icon name="gauge" size={16} /><span class="mono">{speedLabel(partSpeed)}</span>
    </button>
    <button type="button" class="tool" aria-label={t("Text")} use:tip={t("Add text at the playhead")} onclick={() => ed.addText(t("Your text"))}>
      <Icon name="text" size={16} />{#if !narrow.current}{t("Text")}{/if}
    </button>
    <button
      type="button"
      class="tool"
      class:on={ed.onMarker}
      aria-label={ed.onMarker ? t("Unmark") : t("Mark")}
      aria-pressed={ed.onMarker}
      use:tip={ed.onMarker ? t("Remove the marker here · M") : t("Mark this moment · M")}
      onclick={() => ed.toggleMarker()}
    >
      <Icon name="flag" size={16} filled={ed.onMarker} />{#if !narrow.current}{ed.onMarker ? t("Unmark") : t("Mark")}{/if}
    </button>
    <span class="gap"></span>
    <button type="button" class="tool icon" aria-label={t("Undo")} use:tip={t("Undo · Ctrl + Z")} disabled={!canUndo} onclick={onundo}>
      <Icon name="undo" size={16} />
    </button>
    <button type="button" class="tool icon" aria-label={t("Redo")} use:tip={t("Redo · Ctrl + Y")} disabled={!canRedo} onclick={onredo}>
      <Icon name="redo" size={16} />
    </button>
  </div>

  <div class="playing">
    <button
      type="button"
      class="tool icon"
      aria-label={t("Previous marker")}
      use:tip={t("Previous marker · ,")}
      disabled={!ed.hasPrevMarker}
      onclick={() => ed.jumpMarker(-1)}
    >
      <Icon name="prevMarker" size={16} />
    </button>
    <button
      type="button"
      class="tool icon main"
      aria-label={ed.playing ? t("Pause") : t("Play")}
      use:tip={ed.playing ? t("Pause · Space") : t("Play · Space")}
      onclick={() => ed.toggle()}
    >
      <Icon name={ed.playing ? "pause" : "play"} />
    </button>
    <button
      type="button"
      class="tool icon"
      aria-label={t("Next marker")}
      use:tip={t("Next marker · .")}
      disabled={!ed.hasNextMarker}
      onclick={() => ed.jumpMarker(1)}
    >
      <Icon name="nextMarker" size={16} />
    </button>
  </div>

  <div class="tools end">
    <span class="clock mono"><span class="ink">{position(ed.current)}</span> / {position(ed.duration)}</span>
    <span class="length mono">
      <span class="parts">{ed.parts.length > 1 ? `${t("{kept} of {parts} parts", { kept: ed.kept.length, parts: ed.parts.length })} · ` : ""}</span>{#each tParts("{time} long") as part}{#if part === "{time}"}<span class="ink">{position(ed.length)}</span>{:else}{part}{/if}{/each}
    </span>
    <Segmented
      label={t("Format")}
      value={ed.vertical ? "tall" : "wide"}
      options={[
        { value: "wide", label: "16:9" },
        { value: "tall", label: "9:16" },
      ]}
      onchange={(v) => (ed.vertical = v === "tall")}
    />
    <div class="master" use:tip={t("Volume of all tracks together")}>
      <button
        type="button"
        class="tool icon"
        aria-label={ed.masterVolume ? t("Mute all") : t("Unmute all")}
        onclick={() => (ed.masterVolume = ed.masterVolume ? 0 : 1)}
      >
        <Icon name={ed.masterVolume ? "speaker" : "mute"} size={16} />
      </button>
      <span class="master-slider">
        <Slider
          label={t("Volume of all tracks")}
          value={Math.round(ed.masterVolume * 100)}
          max={200}
          step={5}
          valuetext="{Math.round(ed.masterVolume * 100)}%"
          oninput={(v) => (ed.masterVolume = v / 100)}
        />
      </span>
      <span class="meta master-value">{Math.round(ed.masterVolume * 100)}%</span>
    </div>
    <button type="button" class="tool icon" aria-label={t("Save this frame as a screenshot")} use:tip={t("Save this frame as a screenshot")} onclick={onframe}>
      <Icon name="camera" size={16} />
    </button>
  </div>
</div>

<style>
  .toolbar {
    display: grid;
    grid-template-columns: minmax(max-content, 1fr) auto minmax(max-content, 1fr);
    align-items: center;
    gap: 8px;
    height: 40px;
    /* The icons at both ends stand on the lanes' edges. */
    margin: 0 -8px;
  }
  .tools,
  .playing,
  .master {
    display: flex;
    align-items: center;
  }
  .end {
    justify-content: flex-end;
    gap: 4px;
  }
  .tool {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 30px;
    padding: 0 8px;
    border: 0;
    border-radius: var(--radius);
    background: transparent;
    color: var(--muted);
    font-weight: 500;
    white-space: nowrap;
    transition: background-color 160ms ease, color 160ms ease;
  }
  .tool:hover:not(:disabled) {
    background: var(--surface);
    color: var(--ink);
  }
  .tool:disabled {
    opacity: 0.4;
    cursor: default;
  }
  .tool.on {
    color: var(--mark);
  }
  .tool.icon {
    width: 32px;
    padding: 0;
    justify-content: center;
  }
  .tool.main {
    color: var(--ink);
  }
  .gap {
    width: 8px;
  }
  .clock,
  .length {
    font-size: 12px;
    color: var(--ghost);
    white-space: nowrap;
  }
  /* Beside the play buttons but not part of them, so their middle stays the window's. */
  .clock {
    margin: 0 auto 0 -4px;
  }
  .length {
    padding-right: 6px;
  }
  .ink {
    color: var(--ink);
  }
  .master-slider {
    width: 80px;
  }
  .master-value {
    width: 38px;
    text-align: right;
  }
  @media (max-width: 1180px) {
    .master-slider {
      width: 48px;
    }
    .master-value,
    .parts {
      display: none;
    }
  }
</style>
