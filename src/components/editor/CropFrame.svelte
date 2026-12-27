<script lang="ts">
  import { follow, wheel } from "../../lib/editor/actions";
  import { frameBox, placed, resized, zoomed, type Corner } from "../../lib/editor/crop";
  import type { EditorSession } from "../../lib/editor/session.svelte";
  import { t } from "../../lib/i18n.svelte";

  /** The 9:16 frame over the preview: drag it to move, pull a corner or scroll to resize. */
  let { ed, preview }: { ed: EditorSession; preview: HTMLElement } = $props();

  const box = $derived(frameBox(ed.cropShare, ed.crop));

  function move(e: PointerEvent) {
    const rect = preview.getBoundingClientRect();
    let last = { x: e.clientX, y: e.clientY };
    follow(e, (ev) => {
      const now = frameBox(ed.cropShare, ed.crop);
      ed.crop = placed(ed.cropShare, now.left + (ev.clientX - last.x) / rect.width, now.top + (ev.clientY - last.y) / rect.height, ed.crop.scale);
      last = { x: ev.clientX, y: ev.clientY };
    });
  }

  function resize(corner: Corner, e: PointerEvent) {
    const rect = preview.getBoundingClientRect();
    const start = { ...ed.crop };
    follow(e, (ev) => (ed.crop = resized(ed.cropShare, start, corner, (ev.clientX - rect.left) / rect.width, (ev.clientY - rect.top) / rect.height)), { stop: true });
  }

  function key(e: KeyboardEvent) {
    const d = 0.05;
    if (e.key === "ArrowLeft" || e.key === "ArrowRight") ed.crop = placed(ed.cropShare, box.left + (e.key === "ArrowLeft" ? -d : d) * (1 - box.width), box.top, ed.crop.scale);
    else if (e.key === "ArrowUp" || e.key === "ArrowDown") ed.crop = placed(ed.cropShare, box.left, box.top + (e.key === "ArrowUp" ? -d : d) * (1 - box.height), ed.crop.scale);
    else if (e.key === "+" || e.key === "-") ed.crop = zoomed(ed.cropShare, ed.crop, ed.crop.scale + (e.key === "+" ? d : -d));
    else return;
    e.preventDefault();
    e.stopPropagation();
  }
</script>

<!-- Four bounded dim regions replace a 9999px box-shadow over the playing video. -->
<span class="shade" aria-hidden="true" style:left="0" style:top="0" style:right="0" style:height="{box.top * 100}%"></span>
<span class="shade" aria-hidden="true" style:left="0" style:bottom="0" style:right="0" style:height="{(1 - box.top - box.height) * 100}%"></span>
<span class="shade" aria-hidden="true" style:left="0" style:top="{box.top * 100}%" style:width="{box.left * 100}%" style:height="{box.height * 100}%"></span>
<span class="shade" aria-hidden="true" style:right="0" style:top="{box.top * 100}%" style:width="{(1 - box.left - box.width) * 100}%" style:height="{box.height * 100}%"></span>
<button
  type="button"
  class="crop"
  style:left="{box.left * 100}%"
  style:top="{box.top * 100}%"
  style:width="{box.width * 100}%"
  style:height="{box.height * 100}%"
  aria-label={t("9:16 frame. Drag or use the arrow keys to move it; drag a corner, scroll or press + and - to resize it")}
  use:wheel={(e) => {
    // Up makes the frame smaller: it zooms in.
    if (e.deltaY) ed.crop = zoomed(ed.cropShare, ed.crop, ed.crop.scale * (e.deltaY < 0 ? 0.95 : 1 / 0.95));
  }}
  onpointerdown={move}
  onkeydown={key}
>
  {#each ["nw", "ne", "sw", "se"] as const as c (c)}
    <span class="corner {c}" role="presentation" onpointerdown={(e) => resize(c, e)}></span>
  {/each}
</button>

<style>
  .shade {
    position: absolute;
    background: color-mix(in srgb, var(--canvas) 78%, transparent);
    pointer-events: none;
  }
  .crop {
    position: absolute;
    padding: 0;
    border: 1px solid color-mix(in srgb, var(--accent) 55%, transparent);
    border-radius: var(--radius-sm);
    background: transparent;
    cursor: grab;
    touch-action: none;
  }
  .crop:focus-visible {
    outline-offset: -4px;
  }
  .crop:active {
    cursor: grabbing;
  }
  /* The corners of a viewfinder, as in the screenshot icon. The target is larger than the line. */
  .corner {
    position: absolute;
    width: 28px;
    height: 28px;
    touch-action: none;
  }
  .corner::after {
    content: "";
    position: absolute;
    inset: 0 8px 8px 0;
    border: solid var(--accent);
    border-width: 4px 0 0 4px;
    border-radius: var(--radius-sm) 0 0 0;
  }
  .corner.nw {
    top: -1px;
    left: -1px;
    cursor: nwse-resize;
  }
  .corner.se {
    bottom: -1px;
    right: -1px;
    transform: rotate(180deg);
    cursor: nwse-resize;
  }
  .corner.ne {
    top: -1px;
    right: -1px;
    transform: rotate(90deg);
    cursor: nesw-resize;
  }
  .corner.sw {
    bottom: -1px;
    left: -1px;
    transform: rotate(-90deg);
    cursor: nesw-resize;
  }
</style>
