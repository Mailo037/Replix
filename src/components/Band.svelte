<script lang="ts" module>
  import type { Settings, Status } from "../lib/api";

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
  import { lengthLabel } from "../lib/format";
  import { fade } from "../lib/motion";

  // The mark, drawn out: behind the play symbol stands what has just passed. The tall bars are
  // what a clip would hold, the short ones are gone. Filled, they are being kept right now;
  // as outlines they would be once something runs; all short, nothing is kept.
  let {
    seconds,
    keeps,
    label = false,
  }: {
    /** How far back a clip reaches. */
    seconds: number;
    keeps: Keeps;
    /** Writes the length over the first tall bar, where no words beside the band say it. */
    label?: boolean;
  } = $props();

  // From the shortest clip, 15 seconds, to the longest, 10 minutes, the length doubles about
  // five times. Each doubling adds the same few bars, so every choice looks different and the
  // longest fills the band.
  const COUNT = 34;
  const LEAST = 4;
  const [SHORTEST, LONGEST] = [15, 600];
  const reach = $derived(Math.log2(Math.max(seconds, SHORTEST) / SHORTEST) / Math.log2(LONGEST / SHORTEST));
  const tall = $derived(keeps === "off" ? 0 : Math.min(COUNT, Math.round(LEAST + reach * (COUNT - LEAST))));
</script>

<div class="band {keeps}" class:label={label && tall > 0} aria-hidden="true" style:--short={COUNT - tall}>
  {#each { length: COUNT } as _, i (i)}
    <i class:tall={i >= COUNT - tall} style:--behind={COUNT - 1 - i}></i>
  {/each}
  <svg viewBox="452 246 396 532"><path d="M524 318V706L776 512Z" stroke="currentColor" stroke-width="144" stroke-linejoin="round" /></svg>
  {#if label && tall}<span class="length meta" in:fade>{lengthLabel(seconds)}</span>{/if}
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
  }
</style>
