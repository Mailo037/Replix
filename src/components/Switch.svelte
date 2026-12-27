<script lang="ts">
  let { checked, label, onchange }: { checked: boolean; label: string; onchange: (v: boolean) => void } = $props();
</script>

<button
  type="button"
  role="switch"
  aria-checked={checked}
  aria-label={label}
  class="switch"
  class:on={checked}
  onclick={() => onchange(!checked)}
>
  <span></span>
</button>

<style>
  .switch {
    position: relative;
    flex: none;
    width: 34px;
    height: 20px;
    padding: 0;
    border: 0;
    border-radius: var(--radius);
    background: var(--hover);
    transition: background-color 220ms ease;
  }
  /* The target is taller than what is drawn, so it is easy to hit. */
  .switch::before {
    content: "";
    position: absolute;
    inset: -6px -4px;
  }
  .switch span {
    position: absolute;
    top: 3px;
    left: 3px;
    width: 14px;
    height: 14px;
    border-radius: 7px;
    background: var(--ghost);
    transition: transform 220ms var(--travel), width 160ms var(--travel), background-color 220ms ease;
  }
  .switch:hover span {
    background: var(--ink);
  }
  .switch.on {
    background: var(--accent);
  }
  .switch.on span {
    transform: translateX(14px);
    background: var(--on-accent);
  }
  /* Held down, the knob leans towards the other side. */
  .switch:active span {
    width: 17px;
  }
  .switch.on:active span {
    transform: translateX(11px);
  }
</style>
