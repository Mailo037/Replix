<script lang="ts">
  import { listen } from "@tauri-apps/api/event";
  import { onMount } from "svelte";
  import { api } from "../lib/api";
  import { store } from "../lib/store.svelte";
  import { t } from "../lib/i18n.svelte";
  import { isMac, isWindows } from "../lib/platform";

  // Live microphone level while it is on screen, drawn as a row of bars like the two in the mark.
  let { device }: { device: string | null } = $props();

  let width = $state(0);
  /** As many bars as fit, each as wide as the bars of the band and as far from the next. */
  const CELLS = $derived(Math.max(1, Math.floor((width + 3) / 8)));
  /** Above this cell the signal is close to clipping. */
  const HOT = $derived(Math.floor(CELLS * 0.88));

  let root = $state<HTMLDivElement>();
  let inView = $state(false);
  let level = $state(0);
  let peak = $state(0);
  let clippedAt = $state(0);
  let soundAt = $state(0);
  let signalAt = $state(0);
  let startedAt = $state(performance.now());
  let now = $state(performance.now());

  $effect(() => {
    const node = root;
    if (!node) return;
    const observer = new IntersectionObserver((entries) => {
      inView = entries.some((e) => e.isIntersecting);
    });
    observer.observe(node);
    return () => observer.disconnect();
  });

  $effect(() => {
    // Only capture the microphone while Replix is visible AND the meter is scrolled into view.
    if (!store.visible || !inView) return;
    api.startMicTest(device);
    startedAt = performance.now();
    soundAt = 0;
    signalAt = 0;
    const timer = setInterval(() => {
      const at = performance.now();
      if (at - signalAt >= 400) now = at;
    }, 500);
    return () => {
      api.stopMicTest();
      clearInterval(timer);
    };
  });

  onMount(() => {
    const unlisten = listen<number>("mic-level", (e) => {
      const at = performance.now();
      const db = 20 * Math.log10(Math.max(e.payload, 1e-5));
      // -60 dB to 0 dB across the bar.
      const v = Math.min(1, Math.max(0, (db + 60) / 60));
      level = Math.max(v, level - 0.07);
      peak = Math.max(v, peak - 0.015);
      signalAt = at;
      if (db > -50) soundAt = at;
      if (e.payload >= 0.98) clippedAt = at;
      now = at;
    });
    return () => {
      unlisten.then((f) => f());
    };
  });

  const filled = $derived(Math.round(level * CELLS));
  const peakCell = $derived(Math.min(CELLS - 1, Math.round(peak * CELLS) - 1));

  const message = $derived.by(() => {
    // The stream itself stopped or never started: unplugged, in use, or blocked by the system.
    if (now - Math.max(signalAt, startedAt) > 2500)
      return {
        text: isWindows
          ? t("No signal from this mic. Check it's plugged in and allowed in the Windows privacy settings.")
          : isMac
            ? t("No signal from this mic. Check it's plugged in and allowed under System Settings › Privacy & Security › Microphone.")
            : t("No signal from this mic. Check it's plugged in and not muted in the sound settings."),
        warn: true,
      };
    if (clippedAt && now - clippedAt < 1200) return { text: t("Too loud. Turn the volume down a little."), warn: true };
    if (soundAt && now - soundAt < 2500) return { text: t("Hearing you."), warn: false };
    if (now - startedAt > 8000) return { text: t("Nothing heard yet. If you're talking, check the mic isn't muted."), warn: false };
    return { text: t("Say something and watch the bar."), warn: false };
  });
</script>

<div class="meter" bind:this={root}>
  <div
    class="cells"
    bind:clientWidth={width}
    role="meter"
    aria-label={t("Microphone level")}
    aria-valuemin={0}
    aria-valuemax={100}
    aria-valuenow={Math.round(level * 100)}
  >
    {#each { length: CELLS } as _, i (i)}<i class:on={i < filled} class:hot={i >= HOT} class:peak={i === peakCell && i >= filled}></i>{/each}
  </div>
  <span class="meta" class:warn={message.warn} role="status">{message.text}</span>
</div>

<style>
  .meter {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .cells {
    display: flex;
    align-items: center;
    justify-content: space-between;
    height: 22px;
  }
  .cells i {
    width: 5px;
    height: 100%;
    border-radius: var(--radius-sm);
    background: var(--hover);
    transform: scaleY(0.4);
    transition: background-color 80ms linear, transform 120ms var(--travel);
  }
  .cells .on {
    background: var(--accent);
    transform: none;
  }
  .cells .on.hot {
    background: var(--danger);
  }
  .cells .peak {
    background: var(--ghost);
    transform: scaleY(0.7);
  }
  .meta.warn {
    color: var(--danger);
  }
</style>
