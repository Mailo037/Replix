<script lang="ts">
  import type { Settings } from "../lib/api";
  import { t } from "../lib/i18n.svelte";
  import { isWindows } from "../lib/platform";
  import { store } from "../lib/store.svelte";
  import Band, { kept } from "./Band.svelte";
  import Mark from "./Mark.svelte";
  import Segmented from "./Segmented.svelte";
  import Switch from "./Switch.svelte";

  // First start, on one screen: what Moki does, the one key that saves a clip, and the three
  // things worth deciding now. Everything is set already, so the button is all it takes; the
  // rest (one app, which microphone, other keys) waits in Settings.
  const s = $derived(store.settings!);
  const clipKeys = $derived(s.hotkeys.clip ? s.hotkeys.clip.split("+") : [t("Not set")]);
  const atLogin = $derived(isWindows ? t("Start with Windows") : t("Start when you log in"));

  function update(patch: Partial<Settings>) {
    store.save({ ...s, ...patch });
  }

  function finish() {
    update({ onboarded: true });
    store.go({ name: "library", filter: "all", game: null });
  }

  function onKey(e: KeyboardEvent) {
    // On a control Enter belongs to the control.
    if (e.key !== "Enter" || (e.target as HTMLElement).closest("button, [role='slider']")) return;
    e.preventDefault();
    finish();
  }
</script>

<svelte:window onkeydown={onKey} />

<section class="onboarding scroll" aria-label={t("Set up Moki")}>
  <div class="frame">
    <Mark size={34} />
    <h1>{t("Never miss the moment")}</h1>
    <p>{t("Moki quietly keeps the last seconds. Press this key and they're saved as a clip.")}</p>

    <div class="keys">
      {#each clipKeys as key, i (i)}
        {#if i > 0}<span class="plus">+</span>{/if}
        <kbd class="cap">{key}</kbd>
      {/each}
    </div>
    {#if store.conflicts.length}
      <p class="warn">{t("{names} is taken by another program. Pick a different key in Settings.", { names: store.conflicts.join(", ") })}</p>
    {/if}
    <div class="drawn"><Band {...kept(store.status, s)} label onpick={(n) => update({ bufferSeconds: n })} /></div>

    <div class="set">
      <div class="set-row">
        <span class="set-text">{t("Record")}</span>
        <Segmented
          label={t("Record")}
          value={s.source}
          options={[
            { value: "game", label: t("Games") },
            { value: "screen", label: t("Whole screen") },
          ]}
          onchange={(source) => update({ source })}
        />
      </div>
      <div class="set-row">
        <span class="set-text">{t("Record my voice")}</span>
        <Switch checked={s.recordMic} label={t("Record my voice")} onchange={(v) => update({ recordMic: v })} />
      </div>
      <div class="set-row">
        <span class="set-text">{atLogin}</span>
        <Switch checked={s.launchAtStartup} label={atLogin} onchange={(v) => update({ launchAtStartup: v })} />
      </div>
    </div>

    <button type="button" class="btn primary go" onclick={finish}>{t("Open my library")}</button>
  </div>
</section>

<style>
  .onboarding {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: grid;
    /* Centred while it fits; in a low window it starts at the top and scrolls. */
    place-items: safe center;
    padding: var(--bar) 24px 24px;
  }
  .frame {
    width: min(460px, 100%);
    display: flex;
    flex-direction: column;
    align-items: flex-start;
  }
  h1 {
    margin: 20px 0 6px;
    font-size: 22px;
    line-height: 1.2;
    font-weight: 600;
    letter-spacing: -0.02em;
    text-wrap: balance;
  }
  p {
    margin: 0;
    max-width: 58ch;
    color: var(--muted);
    line-height: 1.5;
    text-wrap: balance;
  }
  .warn {
    margin-top: 10px;
    color: var(--danger);
  }
  .keys {
    margin-top: 20px;
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .cap {
    display: grid;
    place-items: center;
    min-width: 48px;
    height: 48px;
    padding: 0 16px;
    border-radius: var(--radius);
    background: var(--surface);
    font: inherit;
    font-size: 16px;
    font-weight: 500;
  }
  .plus {
    font-size: 15px;
    color: var(--ghost);
  }
  .drawn {
    margin-top: 22px;
  }
  .set {
    align-self: stretch;
    margin-top: 18px;
  }
  .go {
    margin-top: 20px;
    align-self: flex-end;
  }
</style>
