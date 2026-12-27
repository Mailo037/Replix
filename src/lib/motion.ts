import { cubicOut } from "svelte/easing";
import { fade as fadeTo, fly } from "svelte/transition";

// Nothing on the page just appears or vanishes. With motion reduced, things only fade, briefly.
const still = () => matchMedia("(prefers-reduced-motion: reduce)").matches;

/** Menus and popovers fade in and out with a small drop. */
export function pop(node: Element) {
  return fly(node, { y: still() ? 0 : -4, duration: still() ? 60 : 140, easing: cubicOut });
}

/** Notes at the bottom of the window come up and go down again. */
export function rise(node: Element) {
  return fly(node, { y: still() ? 0 : 8, duration: still() ? 60 : 220, easing: cubicOut });
}

/** One thing takes the place of another: it fades in where the old one was. */
export function fade(node: Element) {
  return fadeTo(node, { duration: still() ? 60 : 180, easing: cubicOut });
}

/** An icon that changes with a state: the old one blurs out while the new one comes into focus. */
export function swap(_node: Element) {
  const blur = still() ? 0 : 1.6;
  return { duration: still() ? 60 : 180, easing: cubicOut, css: (t: number) => `opacity:${t};filter:blur(${(1 - t) * blur}px)` };
}
