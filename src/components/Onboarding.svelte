<script lang="ts">
  import { onDestroy, onMount, tick } from "svelte";
  import { api, type AppWindow, type InputDevice, type Settings } from "../lib/api";
  import { appChoices } from "../lib/appIcons.svelte";
  import { lengthLabel } from "../lib/format";
  import { t } from "../lib/i18n.svelte";
  import { isWindows } from "../lib/platform";
  import { fade, unfold } from "../lib/motion";
  import { store } from "../lib/store.svelte";
  import Band, { kept } from "./Band.svelte";
  import Icon from "./Icon.svelte";
  import Mark from "./Mark.svelte";
  import MicMeter from "./MicMeter.svelte";
  import Segmented from "./Segmented.svelte";
  import Select from "./Select.svelte";
  import Switch from "./Switch.svelte";

  // First start, in two steps: what Replix keeps, then the one key that saves it.
  // Everything else waits in Settings.
  const steps = ["setup", "key"] as const;
  let step = $state(0);
  let mics = $state<InputDevice[]>([]);
  let apps = $state<AppWindow[]>([]);

  const s = $derived(store.settings!);
  const current = $derived(steps[step]);
  const micDevice = $derived(store.settings?.micDevice ?? null);
  const micOptions = $derived([
    { value: null, label: isWindows ? t("Windows default") : t("System default"), hint: mics.find((m) => m.default)?.name },
    ...mics.map((m) => ({ value: m.id as string | null, label: m.name })),
  ]);
  /** "1 of 2": the words the picture viewer puts after a size, without the dot before them. */
  const stepOf = $derived(t(" · {n} of {total}", { n: step + 1, total: steps.length }).replace(/^\s*·\s*/, ""));
  const clipKeys = $derived(s.hotkeys.clip ? s.hotkeys.clip.split("+") : [t("Not set")]);

  onMount(async () => {
    mics = await api.listMics();
  });

  function update(patch: Partial<Settings>) {
    store.save({ ...s, ...patch });
  }

  /** "One app" with none picked yet asks which one right away, as in Settings; it is recorded once picked. */
  let appSelect = $state<Select<string | null>>();
  let choosingApp = $state(false);
  const pickingApp = $derived(s.source === "app" || choosingApp);
  async function chooseSource(source: Settings["source"]) {
    if (source === "app" && !s.appExe) {
      choosingApp = true;
      await tick();
      appSelect?.show();
      return;
    }
    choosingApp = false;
    update({ source });
  }
  async function loadApps() {
    apps = await api.listApps().catch(() => apps);
  }
  $effect(() => {
    if (pickingApp) loadApps();
  });

  // Trying the key on the page shows what it does; the real one only acts in a game.
  let tried = $state(false);
  let pressed = $state(false);
  let pressTimer: ReturnType<typeof setTimeout> | undefined;
  function tryKeys() {
    clearTimeout(pressTimer);
    pressed = true;
    pressTimer = setTimeout(() => {
      pressed = false;
      tried = true;
    }, 140);
  }
  onDestroy(() => clearTimeout(pressTimer));

  function next() {
    if (step < steps.length - 1) step += 1;
    else finish();
  }

  function back() {
    if (step > 0) step -= 1;
  }

  function finish() {
    update({ onboarded: true });
    store.go({ name: "library", filter: "all", game: null });
  }

  function onKey(e: KeyboardEvent) {
    if ((e.target as HTMLElement).closest("input, textarea, [role='listbox'], [aria-haspopup]")) return;
    if (e.key === "ArrowRight" || e.key === "Enter") {
      if (e.key === "Enter" && (e.target as HTMLElement).closest("button")) return;
      e.preventDefault();
      next();
    } else if (e.key === "ArrowLeft") {
      e.preventDefault();
      back();
    }
  }
</script>

<svelte:window onkeydown={onKey} />

<section class="onboarding" aria-label={t("Set up Replix")}>
  <div class="frame">
    <!-- The mark fills up in the two steps: the bars for what Replix keeps, then the play symbol
         for the key that saves it. Trying the key makes it beat once. -->
    <div class="progress">
      <span class="sign" class:beat={tried} role="progressbar" aria-label={t("Setup")} aria-valuemin={1} aria-valuemax={steps.length} aria-valuenow={step + 1}>
        <Mark size={34} lit={[1, 1, step > 0 ? 1 : 0.42]} />
      </span>
      <span class="meta" aria-hidden="true">{stepOf}</span>
    </div>

    {#key current}
      <div class="copy scroll" in:fade>
        <div class="inner">
          {#if current === "setup"}
            <h1>{t("Never miss the moment")}</h1>
            <p>{t("Replix quietly keeps the last few seconds of what you play. When something great happens, you keep it. Nothing to start, nothing to stop.")}</p>
            <div class="set">
              <div class="set-row">
                <span class="set-text">
                  <span>{t("Record")}</span>
                  {#if !pickingApp}
                    <span class="meta">
                      {s.source === "game" ? t("Starts by itself when a game is in front. Nothing else is recorded.") : t("Everything on your main display.")}
                    </span>
                  {/if}
                </span>
                <Segmented
                  label={t("Record")}
                  value={choosingApp ? "app" : s.source}
                  options={[
                    { value: "game", label: t("Games") },
                    { value: "screen", label: t("Whole screen") },
                    { value: "app", label: t("One app") },
                  ]}
                  onchange={chooseSource}
                />
              </div>
              {#if pickingApp}
                <div class="set-row" transition:unfold>
                  <span class="set-text">{t("App to record")}</span>
                  <div class="pick">
                    <Select
                      bind:this={appSelect}
                      label={t("App to record")}
                      placeholder={t("Choose an open app…")}
                      value={s.source === "app" ? s.appExe : null}
                      options={appChoices(apps, s.appExe)}
                      onopen={loadApps}
                      onchange={(exe) => {
                        choosingApp = false;
                        update({ source: "app", appExe: exe });
                      }}
                    />
                  </div>
                </div>
              {/if}
              <div class="set-row">
                <span class="set-text">{t("Clip length")}</span>
                <Segmented
                  label={t("Clip length")}
                  value={s.bufferSeconds}
                  options={[15, 30, 60, 120].map((n) => ({ value: n, label: lengthLabel(n) }))}
                  onchange={(v) => update({ bufferSeconds: v })}
                />
              </div>
              <div class="set-row">
                <span class="set-text">{t("Record my voice")}</span>
                <Switch checked={s.recordMic} label={t("Record my voice")} onchange={(v) => update({ recordMic: v })} />
              </div>
              {#if s.recordMic}
                <div class="set-row" transition:unfold>
                  <span class="set-text">{t("Microphone")}</span>
                  <div class="pick">
                    <Select label={t("Microphone")} value={s.micDevice} options={micOptions} onchange={(v) => update({ micDevice: v })} />
                  </div>
                </div>
                <div class="meter">
                  <MicMeter device={micDevice} />
                </div>
              {/if}
            </div>
          {:else}
            <h1>{t("One key, and it's saved")}</h1>
            <p>{t("Press it in any game. Replix saves what just happened, and the game keeps running.")}</p>
            <div class="drawn"><Band {...kept(store.status, s)} label onpick={(n) => update({ bufferSeconds: n })} /></div>
            <button type="button" class="keys" class:pressed class:tried disabled={!s.hotkeys.clip} onclick={tryKeys}>
              {#each clipKeys as key, i (i)}
                {#if i > 0}<span class="plus">+</span>{/if}
                <span class="cap">{key}</span>
              {/each}
            </button>
            <div class="result" role="status">
              {#if tried}
                <span class="saved" in:fade><Icon name="check" size={16} />{t("That's it. In a game, this saves a {length} clip.", { length: lengthLabel(s.bufferSeconds) })}</span>
              {:else if s.hotkeys.clip}
                <span class="hint">{t("Click the keys to try it.")}</span>
              {/if}
            </div>
            {#if store.conflicts.length}
              <p class="warn">{t("{names} is taken by another program. Pick a different key in Settings.", { names: store.conflicts.join(", ") })}</p>
            {/if}
            <div class="set">
              <div class="set-row">
                <span class="set-text">{isWindows ? t("Start with Windows") : t("Start when you log in")}</span>
                <Switch checked={s.launchAtStartup} label={isWindows ? t("Start with Windows") : t("Start when you log in")} onchange={(v) => update({ launchAtStartup: v })} />
              </div>
            </div>
          {/if}
        </div>
      </div>
    {/key}

    <div class="nav">
      {#if step > 0}
        <button type="button" class="btn ghost first" onclick={back}>{t("Back")}</button>
      {:else}
        <button type="button" class="btn ghost first" onclick={finish}>{t("Skip setup")}</button>
      {/if}
      <button type="button" class="btn primary" onclick={next}>
        {current === "key" ? t("Open my library") : t("Next")}
      </button>
    </div>
  </div>
</section>

<style>
  .onboarding {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: grid;
    place-items: center;
    padding: var(--bar) 24px 24px;
  }
  /* The same height on both steps, so the mark and the buttons stay where they are. */
  .frame {
    width: min(500px, 100%);
    height: min(540px, 100%);
    display: flex;
    flex-direction: column;
  }
  .progress {
    display: flex;
    align-items: center;
    gap: 14px;
    margin-bottom: 20px;
  }
  .sign {
    display: flex;
  }
  .beat {
    animation: beat 420ms var(--travel);
  }
  @keyframes beat {
    35% {
      transform: scale(1.12);
    }
  }
  .copy {
    flex: 1;
    min-height: 0;
    /* Room for the fills that reach past the words. */
    margin: 0 -18px;
    padding: 0 18px;
  }
  .inner {
    padding-bottom: 8px;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
  }
  .set {
    align-self: stretch;
    margin-top: 16px;
  }
  h1 {
    margin: 0 0 6px;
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
    text-wrap: pretty;
  }
  .warn {
    margin-top: 8px;
    color: var(--danger);
  }
  /* Grows for a long microphone name; the label beside it gives way. */
  .pick {
    flex: 0 1 auto;
    min-width: 0;
    max-width: 65%;
    margin: -3px -10px -3px 0;
  }
  .meter {
    padding-top: 4px;
  }
  .drawn {
    margin-top: 20px;
  }
  .keys {
    margin-top: 24px;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 0;
    border: 0;
    border-radius: var(--radius);
    background: transparent;
    color: var(--ink);
  }
  .keys:disabled {
    cursor: default;
  }
  .cap {
    display: grid;
    place-items: center;
    min-width: 56px;
    height: 56px;
    padding: 0 18px;
    border-radius: var(--radius);
    background: var(--surface);
    font-size: 18px;
    font-weight: 500;
    transition:
      transform 120ms var(--travel),
      background-color 200ms ease,
      color 200ms ease;
  }
  .keys:not(:disabled, .tried, .pressed):hover .cap {
    background: var(--hover);
  }
  .keys.tried .cap,
  .keys.pressed .cap {
    background: var(--accent);
    color: var(--on-accent);
  }
  .keys.pressed .cap {
    transform: scale(0.94);
  }
  .plus {
    font-size: 15px;
    color: var(--ghost);
  }
  .result {
    height: 44px;
    display: flex;
    align-items: center;
  }
  .hint {
    color: var(--ghost);
  }
  .saved {
    margin-left: -2px;
    display: inline-flex;
    align-items: center;
    gap: 8px;
    font-weight: 500;
  }
  .nav {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 8px;
    padding-top: 16px;
  }
  /* The way back, or past all this, stands apart from the way on. */
  .first {
    margin: 0 auto 0 -10px;
  }
</style>
