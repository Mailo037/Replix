<script lang="ts">
  // The Replix mark: a play symbol with two bars behind it, the moment that has just passed.
  // The same shape as the app icon (scripts/icons.mjs), in one flat colour. How much each part
  // is lit (0 to 1) can say something: the recorder's state, or how far the setup is.
  let {
    size = 19,
    color = "var(--accent)",
    lit = [1, 1, 1],
  }: {
    size?: number;
    color?: string;
    /** The far bar, the near bar and the play symbol. */
    lit?: [number, number, number];
  } = $props();
</script>

<svg width={(size * 688) / 532} height={size} viewBox="160 246 688 532" aria-hidden="true" fill={color}>
  <rect x="160" y="398" width="92" height="228" rx="46" style:opacity={lit[0]} />
  <rect x="304" y="308" width="92" height="408" rx="46" style:opacity={lit[1]} />
  <path d="M524 318V706L776 512Z" stroke={color} stroke-width="144" stroke-linejoin="round" style:opacity={lit[2]} />
</svg>

<style>
  svg {
    flex: none;
    transition: fill 200ms ease;
  }
  rect,
  path {
    transition: opacity 320ms ease, stroke 200ms ease;
  }
</style>
