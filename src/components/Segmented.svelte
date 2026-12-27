<script lang="ts" generics="T extends string | number">
  // One choice out of a few, side by side. The chosen one lies on a lighter fill that slides
  // over to the next choice.
  let {
    options,
    value,
    label,
    onchange,
  }: {
    options: { value: T; label: string }[];
    value: T;
    label: string;
    onchange: (v: T) => void;
  } = $props();

  let group = $state<HTMLDivElement>();
  let at = $state<{ x: number; y: number; w: number; h: number } | null>(null);
  /** Slides once a choice has been made here; when first shown it just lies where it belongs. */
  let slides = $state(false);

  $effect(() => {
    void value;
    void options;
    const node = group;
    if (!node) return;
    const measure = () => {
      const button = node.querySelector<HTMLElement>('[aria-pressed="true"]');
      at = button ? { x: button.offsetLeft, y: button.offsetTop, w: button.offsetWidth, h: button.offsetHeight } : null;
    };
    measure();
    const resize = new ResizeObserver(measure);
    resize.observe(node);
    return () => resize.disconnect();
  });
</script>

<div class="segmented" role="group" aria-label={label} bind:this={group}>
  {#if at}
    <span class="chosen" class:slides aria-hidden="true" style:transform="translate({at.x}px, {at.y}px)" style:width="{at.w}px" style:height="{at.h}px"></span>
  {/if}
  {#each options as option (option.value)}
    <button
      type="button"
      aria-pressed={option.value === value}
      onclick={() => {
        slides = true;
        onchange(option.value);
      }}
    >
      <span>{option.label}</span>
      <!-- Keeps the bold word's width free, so choosing does not shift the others. -->
      <span class="room" aria-hidden="true">{option.label}</span>
    </button>
  {/each}
</div>

<style>
  .segmented {
    position: relative;
    display: flex;
    flex-wrap: wrap;
    gap: 1px;
  }
  .chosen {
    position: absolute;
    left: 0;
    top: 0;
    border-radius: var(--radius);
    background: var(--chosen);
  }
  .chosen.slides {
    transition: transform 220ms var(--travel), width 220ms var(--travel);
  }
  button {
    position: relative;
    display: inline-grid;
    place-items: center;
    height: 28px;
    padding: 0 10px;
    border: 0;
    border-radius: var(--radius);
    background: transparent;
    color: var(--ghost);
    font-size: 13px;
    font-weight: 500;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    transition: color 200ms ease;
  }
  button:hover {
    color: var(--ink);
  }
  button[aria-pressed="true"] {
    color: var(--ink);
    font-weight: 600;
  }
  button > span {
    grid-area: 1 / 1;
  }
  .room {
    height: 0;
    overflow: hidden;
    visibility: hidden;
    font-weight: 600;
  }
</style>
