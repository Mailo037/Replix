import { cubicOut } from "svelte/easing";
import { fade as fadeTo, fly, slide } from "svelte/transition";

/** The app's one easing for scripts, as --travel in app.css. */
export const TRAVEL = "cubic-bezier(0.22, 0.61, 0.36, 1)";

// Nothing on the page just appears or vanishes. With motion reduced, things only fade, briefly.
export const still = () => matchMedia("(prefers-reduced-motion: reduce)").matches;

/** Menus and popovers grow out of the thing they belong to (their transform-origin) and leave faster than they came. */
export function pop(node: Element) {
  const own = getComputedStyle(node).transform.replace("none", "");
  return ({ direction }: { direction?: "in" | "out" | "both" } = {}) => ({
    duration: still() ? 60 : direction === "out" ? 110 : 170,
    easing: cubicOut,
    css: (t: number, u: number) => (still() ? `opacity:${t}` : `opacity:${t};transform:${own} translateY(${u * -4}px) scale(${1 - u * 0.04})`),
  });
}

/** A part that belongs to the row above it opens up below it, and what follows makes room. */
export function unfold(node: Element) {
  if (still()) return fadeTo(node, { duration: 60 });
  const { css, ...timing } = slide(node, { duration: 220, easing: cubicOut });
  return { ...timing, css: (t: number, u: number) => `${css!(t, u)};opacity:${t}` };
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
