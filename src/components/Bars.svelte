<script lang="ts">
  // The two bars of the mark, a short one and a tall one: they stand in front of the page that
  // is open. A row keeps their place free, so nothing moves when they come and go.
  let { on }: { on: boolean } = $props();
</script>

<span class="bars" class:on aria-hidden="true"><i class="short"></i><i></i></span>

<style>
  /* In the free place before the row's icon, on its middle line. */
  .bars {
    position: absolute;
    inset: 0 auto 0 4px;
    display: flex;
    align-items: center;
    gap: 2px;
  }
  i {
    width: 3px;
    height: 14px;
    border-radius: var(--radius-sm);
    background: var(--accent);
    opacity: 0;
    transform: scaleY(0.3);
    transition: opacity 160ms ease, transform 220ms var(--travel);
  }
  .short {
    height: 8px;
  }
  .on i {
    opacity: 1;
    transform: none;
  }
  /* The tall one follows the short one, towards the icon. */
  @media (prefers-reduced-motion: no-preference) {
    .on i + i {
      transition-delay: 50ms;
    }
  }
</style>
