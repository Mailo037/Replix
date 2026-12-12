<script lang="ts" generics="T extends string | number">
  let {
    options,
    value,
    label,
    onchange,
    track = "var(--canvas)",
  }: {
    options: { value: T; label: string }[];
    value: T;
    label: string;
    onchange: (v: T) => void;
    track?: string;
  } = $props();
</script>

<div class="segmented" role="group" aria-label={label} style:background={track}>
  {#each options as option (option.value)}
    <button
      type="button"
      aria-pressed={option.value === value}
      class:active={option.value === value}
      onclick={() => onchange(option.value)}
    >
      {option.label}
    </button>
  {/each}
</div>

<style>
  .segmented {
    display: grid;
    grid-auto-flow: column;
    grid-auto-columns: minmax(0, 1fr);
    gap: 2px;
    padding: 4px;
    border-radius: 999px;
  }
  button {
    min-height: 30px;
    padding: 4px 6px;
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: var(--muted);
    font-size: 12.5px;
    font-weight: 500;
    overflow-wrap: anywhere;
    transition: background-color 220ms ease, color 220ms ease;
  }
  button:hover {
    color: var(--ink);
  }
  button.active {
    font-weight: 650;
    background: var(--accent);
    color: var(--on-accent);
  }
</style>
