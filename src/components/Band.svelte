<script lang="ts" module>
  import type { Settings, Status } from "../lib/api";

  /** The lengths a clip can have; picking on the band lands on one of them. */
  export const LENGTHS = [15, 30, 60, 120, 300, 600];

  /** The last seconds are kept, would be once something runs, or are not kept at all. */
  type Keeps = "now" | "soon" | "off";

  /** What the band shows of the recorder. What is being recorded may have a clip length of its own. */
  export function kept({ state, clipSeconds }: Status, settings: Settings | null): { seconds: number; keeps: Keeps } {
    const chosen = settings?.bufferSeconds ?? 30;
    if (state === "recording") return { seconds: clipSeconds ?? chosen, keeps: "now" };
    return { seconds: chosen, keeps: state === "off" || state === "error" ? "off" : "soon" };
  }
</script>

<script lang="ts">
  import { onDestroy, untrack } from "svelte";
  import { lengthLabel } from "../lib/format";
  import { t } from "../lib/i18n.svelte";
  import { fade } from "../lib/motion";

  // The mark, drawn out: behind the play symbol stands what has just passed. The tall bars are
  // what a clip would hold, the short ones are gone. Filled, they are being kept right now;
  // as outlines they would be once something runs; all short, nothing is kept.
  // With `onpick` the band is also the control: a click or a drag says how far back to keep.
  let {
    seconds,
    keeps,
    label = false,
    onpick,
    pointed = $bindable(null),
    note = true,
  }: {
    /** How far back a clip reaches. */
    seconds: number;
    keeps: Keeps;
    /** Writes the length over the first tall bar, where no words beside the band say it. */
    label?: boolean;
    /** Makes the band a slider; called once with the length it is let go on. */
    onpick?: (seconds: number) => void;
    /** The length under the pointer, before it is picked. */
    pointed?: number | null;
    /** Names that length over the band; off where words beside it do. */
    note?: boolean;
  } = $props();

  // From the shortest clip, 15 seconds, to the longest, 10 minutes, the length doubles about
  // five times. Each doubling adds the same few bars, so every choice looks different and the
  // longest fills the band.
  const COUNT = 34;
  /** From one bar to the next: its width and the gap. */
  const STEP = 8;
  const LEAST = 4;
  const [SHORTEST, LONGEST] = [15, 600];
  function bars(length: number) {
    const reach = Math.log2(Math.max(length, SHORTEST) / SHORTEST) / Math.log2(LONGEST / SHORTEST);
    return Math.min(COUNT, Math.round(LEAST + reach * (COUNT - LEAST)));
  }

  let node = $state<HTMLElement>();
  let dragging = $state(false);
  /** What was picked, shown until the recorder says the same or did not take it. */
  let picked = $state<number | null>(null);
  let settling = 0;

  $effect(() => {
    void seconds;
    untrack(() => {
      if (!dragging) picked = null;
    });
  });
  onDestroy(() => clearTimeout(settling));

  const length = $derived(picked ?? seconds);
  // Nothing is kept while recording is off, but the length being picked still shows.
  const looks = $derived(keeps === "off" && picked !== null ? "soon" : keeps);
  const tall = $derived(looks === "off" ? 0 : bars(length));
  const ahead = $derived(pointed === null || dragging ? 0 : bars(pointed));

  /** The length whose end lies nearest to the pointer. */
  function under(e: PointerEvent) {
    const box = node!.getBoundingClientRect();
    const count = COUNT - (e.clientX - box.left) / STEP;
    return LENGTHS.reduce((best, n) => (Math.abs(bars(n) - count) < Math.abs(bars(best) - count) ? n : best));
  }

  function choose(next: number) {
    clearTimeout(settling);
    if (next === seconds) {
      picked = null;
      return;
    }
    picked = next;
    settling = window.setTimeout(() => (picked = null), 1200);
    onpick?.(next);
  }

  function onDown(e: PointerEvent) {
    if (e.button !== 0) return;
    clearTimeout(settling);
    node!.setPointerCapture(e.pointerId);
    dragging = true;
    picked = pointed = under(e);
  }
  function onMove(e: PointerEvent) {
    pointed = under(e);
    if (dragging) picked = pointed;
  }
  function onUp() {
    if (!dragging) return;
    dragging = false;
    choose(picked ?? seconds);
  }
  function onCancel() {
    dragging = false;
    picked = pointed = null;
  }

  function onKey(e: KeyboardEvent) {
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    let next: number | undefined;
    if (e.key === "ArrowRight" || e.key === "ArrowUp") next = LENGTHS.find((n) => n > length) ?? length;
    else if (e.key === "ArrowLeft" || e.key === "ArrowDown") next = LENGTHS.filter((n) => n < length).at(-1) ?? length;
    else if (e.key === "Home") next = LENGTHS[0];
    else if (e.key === "End") next = LENGTHS[LENGTHS.length - 1];
    if (next === undefined) return;
    e.preventDefault();
    // In the setup the arrows also turn the page.
    e.stopPropagation();
    choose(next);
  }

  const slider = $derived(
    onpick && {
      role: "slider",
      tabindex: 0,
      "aria-label": t("Clip length"),
      "aria-valuemin": SHORTEST,
      "aria-valuemax": LONGEST,
      "aria-valuenow": length,
      "aria-valuetext": lengthLabel(length),
      onpointerdown: onDown,
      onpointermove: onMove,
      onpointerup: onUp,
      onpointercancel: onCancel,
      onpointerleave: () => dragging || (pointed = null),
      onkeydown: onKey,
    },
  );
</script>

<div
  bind:this={node}
  class="band {looks}"
  class:label={label && tall > 0}
  class:grab={!!onpick}
  class:dragging
  aria-hidden={onpick ? undefined : "true"}
  style:--short={COUNT - tall}
  {...slider}
>
  {#each { length: COUNT } as _, i (i)}
    <i class:tall={i >= COUNT - tall} class:ahead={i >= COUNT - ahead} class:spare={ahead > 0 && i < COUNT - ahead} style:--behind={COUNT - 1 - i}></i>
  {/each}
  <svg viewBox="452 246 396 532"><path d="M524 318V706L776 512Z" stroke="currentColor" stroke-width="144" stroke-linejoin="round" /></svg>
  {#if label && tall}<span class="length meta" in:fade>{lengthLabel(length)}</span>{/if}
  {#if note && pointed !== null && !(dragging && label)}
    <!-- Which length the pointer is on, over the bar where it ends and never past the band. -->
    <span class="says" style:left="max(20px, {(COUNT - bars(pointed)) * STEP + 2.5}px)" aria-hidden="true" transition:fade>{lengthLabel(pointed)}</span>
  {/if}
</div>

<style>
  /* The measures of the mark at a height of 30 px, on whole pixels so every bar is as sharp
     as the next. */
  .band {
    position: relative;
    display: flex;
    align-items: center;
    gap: 3px;
    width: max-content;
    height: 30px;
    color: var(--accent);
  }
  .band.label {
    margin-top: 18px;
  }
  .grab {
    cursor: pointer;
    touch-action: none;
    border-radius: var(--radius-sm);
    transition: margin-top 240ms var(--travel);
  }
  /* Easy to hit above and below the bars too. */
  .grab::before {
    content: "";
    position: absolute;
    inset: -4px -6px;
  }
  .grab > * {
    pointer-events: none;
  }
  /* Mixed from the text's colour, so it shows on the page and on a menu in every theme. */
  i {
    width: 5px;
    height: 12px;
    border-radius: var(--radius-sm);
    background: color-mix(in srgb, var(--ink) 16%, transparent);
    transition: height 240ms var(--travel), background-color 240ms ease, box-shadow 240ms ease;
  }
  .tall {
    height: 22px;
    background: currentColor;
  }
  /* Waiting: grey as the mark is then, and only outlined. */
  .soon {
    color: var(--muted);
  }
  .soon .tall {
    background: transparent;
    box-shadow: inset 0 0 0 1.25px currentColor;
  }
  .off {
    color: var(--ghost);
  }
  /* Under the pointer: the bars a longer clip would add rise a little, and the ones a shorter
     one would give up step back. */
  .ahead:not(.tall) {
    height: 17px;
    background: color-mix(in srgb, currentColor 45%, transparent);
  }
  .now .spare.tall {
    background: color-mix(in srgb, currentColor 45%, transparent);
  }
  .soon .spare.tall {
    box-shadow: inset 0 0 0 1.25px color-mix(in srgb, currentColor 45%, transparent);
  }
  .grab > svg {
    transition: color 240ms ease, transform 160ms var(--travel);
  }
  .dragging > svg {
    transform: scale(0.92);
  }
  /* Looks like the app's tooltip, but follows the bars. */
  .says {
    position: absolute;
    bottom: calc(100% + 2px);
    z-index: 1;
    padding: 3px 7px;
    border-radius: var(--radius-sm);
    background: var(--hover);
    color: var(--ink);
    font-size: 12px;
    font-weight: 500;
    line-height: 1.35;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    box-shadow: 0 6px 18px rgb(0 0 0 / 0.4);
    transform: translateX(-50%);
    transition: left 140ms var(--travel);
  }
  svg {
    flex: none;
    height: 100%;
    fill: currentColor;
    transition: color 240ms ease;
  }
  .length {
    position: absolute;
    bottom: 100%;
    left: calc(var(--short) * 8px);
    line-height: 16px;
    white-space: nowrap;
    transition: left 240ms var(--travel);
  }
  /* A new length runs out from the play symbol. */
  @media (prefers-reduced-motion: no-preference) {
    i {
      transition-delay: calc(var(--behind) * 6ms);
    }
    /* Under the hand the bars follow at once. */
    .grab:hover i,
    .dragging i {
      transition-duration: 140ms;
      transition-delay: 0ms;
    }
  }
</style>
