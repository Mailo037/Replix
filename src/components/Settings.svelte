<script lang="ts">
  import { open as openDialog } from "@tauri-apps/plugin-dialog";
  import { onMount, tick, untrack } from "svelte";
  import { appChoices } from "../lib/appIcons.svelte";
  import {
    api,
    type AppWindow,
    type Codec,
    type EncoderOption,
    type InputDevice,
    type Monitor,
    type Settings,
    type StorageInfo,
  } from "../lib/api";
  import { lengthLabel, onColor, size, markDefault } from "../lib/format";
  import { playsHevc } from "../lib/media";
  import { store } from "../lib/store.svelte";
  import { updates } from "../lib/updates.svelte";
  import Band, { kept, LENGTHS } from "./Band.svelte";
  import Bars from "./Bars.svelte";
  import Icon from "./Icon.svelte";
  import MicMeter from "./MicMeter.svelte";
  import Profiles from "./Profiles.svelte";
  import Privacy from "./Privacy.svelte";
  import { languages, t } from "../lib/i18n.svelte";
  import { tip } from "../lib/tooltip";
  import { fade, unfold } from "../lib/motion";
  import { isWindows } from "../lib/platform";
  import Select from "./Select.svelte";
  import HotkeyDialog from "./HotkeyDialog.svelte";
  import { defaultAccent, themeOf, themes } from "../lib/themes";
  import Slider from "./Slider.svelte";
  import Switch from "./Switch.svelte";
  import TrackDefaults from "./TrackDefaults.svelte";

  let monitors = $state<Monitor[]>([]);
  let encoders = $state<EncoderOption[]>([]);
  let codecs = $state<Codec[]>(["h264"]);
  let apps = $state<AppWindow[]>([]);
  let choosingApp = $state(false);
  let recording = $state<keyof Settings["hotkeys"] | null>(null);

  let mics = $state<InputDevice[]>([]);

  const s = $derived(store.settings!);
  /** HEVC is offered where a graphics card records it and the editor can play it; once chosen it stays, so it can be switched back. */
  const offerHevc = $derived((codecs.includes("hevc") && playsHevc()) || s.codec === "hevc");
  /** The band beside the clip length: what a clip holds with the length chosen here. It is only
      filled when what is being recorded really keeps that much; a game can have its own length. */
  const held = $derived.by(() => {
    const now = kept(store.status, s);
    if (now.seconds === s.bufferSeconds) return now;
    return { seconds: s.bufferSeconds, keeps: now.keeps === "now" ? ("soon" as const) : now.keeps };
  });
  // Its own derived so the mic test restarts only when the device really changes.
  const micDevice = $derived(store.settings?.micDevice ?? null);
  const defaultMic = $derived(mics.find((m) => m.default));
  const micOptions = $derived([
    { value: null, label: isWindows ? t("Windows default") : t("System default"), hint: defaultMic?.name },
    ...mics.map((m) => ({ value: m.id as string | null, label: m.name })),
    ...(s.micDevice && !mics.some((m) => m.id === s.micDevice) ? [{ value: s.micDevice, label: t("Not connected") }] : []),
  ]);
  const accents = [defaultAccent, "#91B9EE", "#C5F26B", "#FF9EC0", "#FFC56B", "#7EF0C0", "#9FD8FF", "#C9B6FF", "#FF8A7A"];

  let storage = $state<StorageInfo | null>(null);
  const usedShare = $derived.by(() => {
    if (!storage) return 0;
    const used = storage.clips + storage.exports;
    const whole = s.storageLimitGb ? s.storageLimitGb * 1024 ** 3 : used + storage.free;
    return whole ? Math.min(1, used / whole) : 0;
  });

  onMount(async () => {
    [monitors, encoders, codecs, mics, storage] = await Promise.all([
      api.listMonitors(),
      api.getEncoders(),
      api.getCodecs(),
      api.listMics(),
      api.storageInfo(),
    ]);
  });

  const updateText = $derived.by(() => {
    const v = updates.version ? t("Version {version}", { version: updates.version }) : t("This version");
    switch (updates.phase) {
      case "checking":
        return t("Looking for a new version…");
      case "current":
        return t("{v} · up to date", { v });
      case "available":
        return t("Version {version} is ready to install", { version: updates.next?.version ?? "" });
      case "downloading":
        return updates.progress === null
          ? t("Downloading…")
          : t("Downloading {percent}%", { percent: Math.round(updates.progress * 100) });
      case "failed":
        return t("{v} · couldn't reach the update server", { v });
      default:
        return v;
    }
  });

  async function refreshMics() {
    mics = await api.listMics();
  }

  function update(patch: Partial<Settings>) {
    store.save({ ...s, ...patch });
  }

  async function chooseFolder() {
    const dir = await openDialog({ directory: true, defaultPath: s.clipsDir, title: t("Folder for clips") });
    if (typeof dir === "string") update({ clipsDir: dir });
  }

  /** "One app" with none picked yet asks which one right away; it is recorded once picked. */
  let appSelect = $state<Select<string | null>>();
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

  const pickingApp = $derived(s?.source === "app" || choosingApp);
  async function loadApps() {
    apps = await api.listApps().catch(() => apps);
  }
  $effect(() => {
    if (pickingApp) loadApps();
  });

  const hotkeyRows: { key: keyof Settings["hotkeys"]; icon: string; label: string; hint?: string }[] = $derived([
    { key: "clip", icon: "clips", label: t("Save clip") },
    { key: "screenshot", icon: "screenshots", label: t("Screenshot") },
    { key: "session", icon: "sessions", label: t("Start or stop session"), hint: t("Records until you press it again") },
    { key: "marker", icon: "flag", label: t("Add marker"), hint: t("Marks a moment to find it again in the editor") },
  ]);

  // One section at a time, picked in the rail. Each is a few panels of what belongs together.
  const sections = $derived([
    { id: "recording", label: t("Recording"), icon: "record" },
    { id: "sound", label: t("Audio"), icon: "speaker" },
    { id: "programs", label: t("Games & apps"), icon: "game" },
    { id: "hotkeys", label: t("Hotkeys"), icon: "bolt" },
    { id: "storage", label: t("Storage"), icon: "folder" },
    { id: "general", label: t("General"), icon: "settings" },
  ]);
  const compact = $derived(store.compactSidebar);
  let body = $state<HTMLDivElement>();
  let active = $state("recording");

  /** Opens a section; its first heading takes the focus, so the keyboard goes on from there. */
  async function show(id: string) {
    active = id;
    await tick();
    if (!body) return;
    body.scrollTop = 0;
    body.querySelector<HTMLElement>("h2")?.focus({ preventScroll: true });
  }

  // Opened for one section (a note about hotkeys, an update that is ready).
  $effect(() => {
    const wanted = store.view.name === "settings" ? store.view.section : undefined;
    if (body && wanted) untrack(() => show(wanted));
  });
</script>

<section class="settings">
  {#if s}
    <nav class="side" class:compact aria-label={t("Settings")}>
      <button type="button" class="side-row" aria-label={t("Library")} use:tip={compact ? t("Library") : null} onclick={() => store.go({ name: "library", filter: "all", game: null })}>
        <Icon name="back" /><span class="side-word">{t("Library")}</span>
      </button>
      <div class="side-group">
        {#each sections as x (x.id)}
          <button type="button" class="side-row" aria-label={x.label} use:tip={compact ? x.label : null} aria-current={active === x.id ? "page" : undefined} onclick={() => show(x.id)}>
            <Bars on={active === x.id} /><Icon name={x.icon} /><span class="side-word">{x.label}</span>
          </button>
        {/each}
      </div>
    </nav>
    <div class="sheet">
      <header class="topline" data-tauri-drag-region>
        <h1 data-tauri-drag-region>{t("Settings")}</h1>
        <span class="grow" data-tauri-drag-region></span>
      </header>
      <div class="scroll body set-page" bind:this={body}>
        {#key active}
          <div class="panels" in:fade>
            {#if active === "recording"}
              <div class="panel">
                <h2 tabindex="-1">{t("Recording")}</h2>
                <div class="set">
                  <div class="set-row">
                    <span class="set-icon"><Icon name="record" /></span>
                    <div class="set-text">
                      <span>{t("Record")}</span>
                      {#if s.source === "game" && !pickingApp}
                        <span class="meta">{t("Replix starts when a game is in front and stops when it closes. Nothing else is recorded.")}</span>
                      {/if}
                    </div>
                    <div class="pick">
                      <Select
                        label={t("Record")}
                        value={choosingApp ? "app" : s.source}
                        options={markDefault([
                          { value: "game", label: t("Games") },
                          { value: "screen", label: t("Whole screen") },
                          { value: "app", label: t("One app") },
                        ], "game")}
                        onchange={chooseSource}
                      />
                    </div>
                  </div>
                  {#if pickingApp}
                    <div class="set-row" transition:unfold>
                      <span class="set-icon"><Icon name="app" /></span>
                      <div class="set-text">{t("App to record")}</div>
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
                  {:else if s.source === "screen" && monitors.length > 1}
                    <div class="set-row" transition:unfold>
                      <span class="set-icon"><Icon name="desktop" /></span>
                      <div class="set-text">{t("Display")}</div>
                      <div class="pick">
                        <Select
                          label={t("Display")}
                          value={s.monitor}
                          options={monitors.map((m) => ({
                            value: m.index,
                            label: m.primary ? t("Display {n} (main)", { n: m.index + 1 }) : t("Display {n}", { n: m.index + 1 }),
                          }))}
                          onchange={(v) => update({ monitor: v })}
                        />
                      </div>
                    </div>
                  {/if}
                  <div class="set-row">
                    <span class="set-icon"><Icon name="clock" /></span>
                    <div class="set-text">{t("Clip length")}</div>
                    <div class="holds"><Band {...held} onpick={(n) => update({ bufferSeconds: n })} /></div>
                    <div class="pick">
                      <Select
                        label={t("Clip length")}
                        value={s.bufferSeconds}
                        options={markDefault(LENGTHS.map((n) => ({ value: n, label: lengthLabel(n) })), 30)}
                        onchange={(v) => update({ bufferSeconds: v })}
                      />
                    </div>
                  </div>
                </div>
              </div>
              <div class="panel">
                <h2>{t("Video")}</h2>
                <div class="set">
                  <div class="set-row">
                    <span class="set-icon"><Icon name="gauge" /></span>
                    <div class="set-text">{t("Frame rate")}</div>
                    <div class="pick">
                      <Select
                        label={t("Frame rate")}
                        value={s.fps}
                        options={markDefault([30, 60, 120].map((n) => ({ value: n, label: t("{n} fps", { n }) })), 60)}
                        onchange={(v) => update({ fps: v })}
                      />
                    </div>
                  </div>
                  <div class="set-row">
                    <span class="set-icon"><Icon name="sparkle" /></span>
                    <div class="set-text"><span>{t("Quality")}</span><span class="meta">{t("Higher looks better and takes more space")}</span></div>
                    <div class="pick">
                      <Select
                        label={t("Quality")}
                        value={s.quality}
                        options={markDefault([
                          { value: "low", label: t("Low") },
                          { value: "medium", label: t("Medium") },
                          { value: "high", label: t("High") },
                        ], "medium")}
                        onchange={(v) => update({ quality: v })}
                      />
                    </div>
                  </div>
                  <div class="set-row">
                    <span class="set-icon"><Icon name="chip" /></span>
                    <div class="set-text">
                      <span>{t("Encoder")}</span>
                      <span class="meta">{store.status.encoder ? t("Using {encoder}", { encoder: store.status.encoder }) : t("Picked automatically")}</span>
                    </div>
                    <div class="pick">
                      <Select
                        label={t("Encoder")}
                        value={s.encoder}
                        options={markDefault([{ value: "auto", label: t("Automatic") }, ...encoders.map((enc) => ({ value: enc.id, label: enc.label }))], "auto")}
                        onchange={(v) => update({ encoder: v })}
                      />
                    </div>
                  </div>
                  {#if offerHevc}
                    <div class="set-row">
                      <span class="set-icon"><Icon name="film" /></span>
                      <div class="set-text">
                        <span>{t("Video format")}</span>
                        <span class="meta">
                          {s.codec === "hevc"
                            ? t("About half the space. Exports are still H.264, which plays everywhere.")
                            : t("H.264 plays everywhere. HEVC needs about half the space for the same picture.")}
                        </span>
                      </div>
                      <div class="pick">
                        <Select
                          label={t("Video format")}
                          value={s.codec}
                          options={markDefault([
                            { value: "h264", label: "H.264" },
                            { value: "hevc", label: "HEVC" },
                          ], "h264")}
                          onchange={(v) => update({ codec: v })}
                        />
                      </div>
                    </div>
                  {/if}
                  <div class="set-row">
                    <span class="set-icon"><Icon name="cursor" /></span>
                    <div class="set-text"><span>{t("Show mouse cursor")}</span></div>
                    <Switch checked={s.captureCursor} label={t("Show mouse cursor")} onchange={(v) => update({ captureCursor: v })} />
                  </div>
                </div>
              </div>
            {:else if active === "sound"}
              <div class="panel">
                <h2 tabindex="-1">{t("Microphone")}</h2>
                <div class="set">
                  <div class="set-row">
                    <span class="set-icon"><Icon name="mic" /></span>
                    <div class="set-text"><span>{t("Record microphone")}</span><span class="meta">{t("Your voice on its own track")}</span></div>
                    <Switch checked={s.recordMic} label={t("Record microphone")} onchange={(v) => update({ recordMic: v })} />
                  </div>
                  {#if s.recordMic}
                    <div class="set-row" transition:unfold>
                      <span class="set-icon"><Icon name="headset" /></span>
                      <div class="set-text">
                        <span>{t("Device")}</span>
                        <span class="meta">{s.micDevice ? t("Stays on this mic") : defaultMic ? (isWindows ? t("Follows Windows · {device}", { device: defaultMic.name }) : t("Follows the system · {device}", { device: defaultMic.name })) : isWindows ? t("Follows Windows") : t("Follows the system")}</span>
                      </div>
                      <div class="pick">
                        <Select
                          label={t("Microphone")}
                          value={s.micDevice}
                          options={micOptions}
                          onopen={refreshMics}
                          onchange={(v) => update({ micDevice: v })}
                        />
                      </div>
                    </div>
                    <div class="set-row" transition:unfold>
                      <span class="set-icon"><Icon name="speaker" /></span>
                      <div class="set-text"><span>{t("Volume")}</span></div>
                      <div class="volume">
                        <Slider
                          label={t("Microphone volume")}
                          min={0}
                          max={200}
                          step={5}
                          value={Math.round(s.micVolume * 100)}
                          valuetext="{Math.round(s.micVolume * 100)}%"
                          oninput={(v) => update({ micVolume: v / 100 })}
                        />
                        <span class="mono percent">{Math.round(s.micVolume * 100)}%</span>
                      </div>
                    </div>
                    <div class="set-row" transition:unfold>
                      <span class="set-icon"><Icon name="waves" /></span>
                      <div class="set-text"><span>{t("Noise suppression")}</span><span class="meta">{t("Filters out fans, hum and keyboard clatter")}</span></div>
                      <Switch
                        checked={s.micNoiseSuppression}
                        label={t("Noise suppression")}
                        onchange={(v) => update({ micNoiseSuppression: v })}
                      />
                    </div>
                    <div class="set-row test" transition:unfold><MicMeter device={micDevice} /></div>
                  {/if}
                </div>
              </div>
              <div class="panel">
                <h2 tabindex="-1">{t("Track volume")}</h2>
                <p class="meta intro">{t("How loud each track starts when you open a clip in the editor. A saved draft keeps its own.")}</p>
                <TrackDefaults />
              </div>
            {:else if active === "programs"}
              <div class="panel">
                <h2 tabindex="-1">{t("Games & apps")}</h2>
                <p class="meta intro">{t("Give a game or app its own settings. Anything you add here also counts as a game.")}</p>
                <Profiles />
              </div>
              <div class="panel">
                <h2 tabindex="-1">{t("Privacy")}</h2>
                <p class="meta intro">
                  {t("These programs never end up in a recording. Replix doesn't record them as a game or app, gives their sound no track, and on the whole screen it turns only their windows black, while the rest of the screen is recorded as usual.")}
                </p>
                <Privacy />
              </div>
            {:else if active === "hotkeys"}
              <div class="panel">
                <h2 tabindex="-1">{t("Hotkeys")}</h2>
                <div class="set">
                  {#each hotkeyRows as h (h.key)}
                    <div class="set-row">
                      <span class="set-icon"><Icon name={h.icon} /></span>
                      <div class="set-text">
                        <span>{h.label}</span>
                        {#if store.conflicts.includes(s.hotkeys[h.key])}
                          <span class="meta taken">{t("Used by another program. Pick a different key.")}</span>
                        {:else if h.hint}
                          <span class="meta">{h.hint}</span>
                        {/if}
                      </div>
                      <button
                        type="button"
                        class="key"
                        class:taken={store.conflicts.includes(s.hotkeys[h.key])}
                        aria-label={t("Change the hotkey for {name}", { name: h.label })}
                        onclick={() => (recording = h.key)}
                      >
                        {#each s.hotkeys[h.key].split("+").filter(Boolean) as part, i (i)}<kbd>{part}</kbd>{:else}<span class="unset">{t("Not set")}</span>{/each}
                      </button>
                    </div>
                  {/each}
                </div>

                {#if recording}
                  {@const row = hotkeyRows.find((r) => r.key === recording)!}
                  <HotkeyDialog
                    label={row.label}
                    current={s.hotkeys[row.key]}
                    others={hotkeyRows.filter((r) => r.key !== row.key).map((r) => ({ label: r.label, keys: s.hotkeys[r.key] }))}
                    onclose={() => (recording = null)}
                    onsave={(keys) => {
                      update({ hotkeys: { ...s.hotkeys, [row.key]: keys } });
                      recording = null;
                    }}
                  />
                {/if}
              </div>
            {:else if active === "storage"}
              <div class="panel">
                <h2 tabindex="-1">{t("Storage")}</h2>
                <div class="set">
                  {#if storage}
                    <div class="set-row">
                      <span class="set-icon"><Icon name="drive" /></span>
                      <div class="stack">
                        <div class="set-text space">
                          <span>{t("Space used")}</span>
                          <span class="meta">
                            {t("{clips} in clips · {exports} in exports · {free} free on this drive", { clips: size(storage.clips), exports: size(storage.exports), free: size(storage.free) })}
                          </span>
                        </div>
                        <div
                          class="usage"
                          role="img"
                          aria-label={s.storageLimitGb
                            ? t("{percent}% of the limit used", { percent: Math.round(usedShare * 100) })
                            : t("{percent}% of the drive used", { percent: Math.round(usedShare * 100) })}
                        >
                          <span style:width="{Math.max(usedShare * 100, 0.8)}%"></span>
                          </div>
                    </div>
                      {#if s.storageLimitGb}
                        <span class="meta">{t("{percent}% of the {limit} GB limit", { percent: Math.round(usedShare * 100), limit: s.storageLimitGb })}</span>
                      {/if}
                    </div>
                  {/if}
                  <div class="set-row">
                    <span class="set-icon"><Icon name="clips" /></span>
                    <div class="set-text"><span>{t("Clips folder")}</span><span class="meta path mono">{s.clipsDir}</span></div>
                    <div class="inline">
                      <button type="button" class="icon-btn" aria-label={t("Open folder")} use:tip={t("Open folder")} onclick={() => api.openClipsFolder()}><Icon name="folder" /></button>
                      <button type="button" class="btn well" onclick={chooseFolder}>{t("Change")}</button>
                    </div>
                  </div>
                  <div class="set-row">
                    <span class="set-icon"><Icon name="gauge" /></span>
                    <div class="set-text">
                      <span>{t("Space limit")}</span>
                      <span class="meta">{isWindows ? t("When full, the oldest clips go to the recycle bin. Favorites, drafts and imported videos stay.") : t("When full, the oldest clips go to the trash. Favorites, drafts and imported videos stay.")}</span>
                    </div>
                    <div class="pick">
                      <Select
                        label={t("Space limit")}
                        value={s.storageLimitGb}
                        options={markDefault([0, 25, 50, 100, 250].map((n) => ({ value: n, label: n ? t("{n} GB", { n }) : t("No limit") })), 0)}
                        onchange={(v) => update({ storageLimitGb: v })}
                      />
                    </div>
                  </div>
                </div>
              </div>
            {:else if active === "general"}
              <div class="panel">
                <h2 tabindex="-1">{t("General")}</h2>
                <div class="set">
                  <div class="set-row">
                    <span class="set-icon"><Icon name="globe" /></span>
                    <div class="set-text"><span>{t("Language")}</span></div>
                    <div class="pick">
                      <Select
                        label={t("Language")}
                        value={s.language ?? "auto"}
                        options={[{ value: "auto", label: isWindows ? t("Same as Windows") : t("Same as the system") }, ...languages.map((l) => ({ value: l.code as string, label: l.name }))]}
                        onchange={(v) => update({ language: v })}
                      />
                    </div>
                  </div>
                  <div class="set-row">
                    <span class="set-icon"><Icon name="power" /></span>
                    <div class="set-text"><span>{isWindows ? t("Start with Windows") : t("Start when you log in")}</span><span class="meta">{t("Opens quietly in the tray")}</span></div>
                    <Switch checked={s.launchAtStartup} label={isWindows ? t("Start with Windows") : t("Start when you log in")} onchange={(v) => update({ launchAtStartup: v })} />
                  </div>
                  <div class="set-row">
                    <span class="set-icon"><Icon name="app" /></span>
                    <div class="set-text"><span>{t("Keep running when closed")}</span><span class="meta">{t("Closing the window leaves Replix recording in the tray")}</span></div>
                    <Switch checked={s.closeToTray} label={t("Keep running when closed")} onchange={(v) => update({ closeToTray: v })} />
                  </div>
                  <div class="set-row">
                    <span class="set-icon"><Icon name="refresh" /></span>
                    <div class="set-text"><span>{t("Updates")}</span><span class="meta" role="status">{updateText}</span></div>
                    {#if updates.phase === "available" || updates.phase === "downloading"}
                      <button type="button" class="btn primary" disabled={updates.phase === "downloading"} onclick={() => updates.install()}>
                        {updates.phase === "downloading" ? t("Updating…") : t("Update")}
                      </button>
                    {:else}
                      <button type="button" class="btn well" disabled={updates.phase === "checking"} onclick={() => updates.check()}>{t("Check now")}</button>
                    {/if}
                  </div>
                </div>
              </div>
              <div class="panel">
                <h2>{t("Notifications")}</h2>
                <div class="set">
                  <div class="set-row">
                    <span class="set-icon"><Icon name="bell" /></span>
                    <div class="set-text">
                      <span>{t("Show notifications")}</span>
                      <span class="meta">{t("Messages like “Clip saved” in a corner of your screen. Off shows none at all.")}</span>
                    </div>
                    <Switch checked={s.showToast} label={t("Show notifications")} onchange={(v) => update({ showToast: v })} />
                  </div>
                  {#if s.showToast}
                    <div class="set-row" transition:unfold>
                      <span class="set-icon"><Icon name="corner" /></span>
                      <div class="set-text"><span>{t("Notification corner")}</span></div>
                      <div class="pick">
                        <Select
                          label={t("Notification corner")}
                          value={s.toastPosition}
                          options={markDefault([
                            { value: "topLeft", label: t("Top left") },
                            { value: "topRight", label: t("Top right") },
                            { value: "bottomLeft", label: t("Bottom left") },
                            { value: "bottomRight", label: t("Bottom right") },
                          ], "topRight")}
                          onchange={(v) => store.save({ ...s, toastPosition: v }).then((saved) => void (saved && api.previewToast()))}
                        />
                      </div>
                    </div>
                    <div class="set-row">
                      <span class="set-icon"><Icon name="expand" /></span>
                      <div class="set-text"><span>{t("Notification size")}</span></div>
                      <div class="pick">
                        <Select
                          label={t("Notification size")}
                          value={s.toastSize ?? "medium"}
                          options={markDefault([
                            { value: "small", label: t("Small") },
                            { value: "medium", label: t("Medium") },
                            { value: "large", label: t("Large") },
                          ], "medium")}
                          onchange={(v) => store.save({ ...s, toastSize: v }).then((saved) => void (saved && api.previewToast()))}
                        />
                      </div>
                    </div>
                  {/if}
                  <div class="set-row">
                    <span class="set-icon"><Icon name="speaker" /></span>
                    <div class="set-text">
                      <span>{t("Sound")}</span>
                      <span class="meta">{t("A short sound when a clip, screenshot or marker is taken, so you know without looking")}</span>
                    </div>
                    <Switch
                      checked={s.saveSound}
                      label={t("Sound")}
                      onchange={(v) => store.save({ ...s, saveSound: v }).then((saved) => void (saved && v && api.previewSound()))}
                    />
                  </div>
                </div>
              </div>
              <div class="panel">
                <h2 tabindex="-1">{t("Appearance")}</h2>
                <div class="set">
                  <div class="set-row">
                    <span class="set-icon"><Icon name="drop" /></span>
                    <div class="set-text"><span>{t("Accent colour")}</span></div>
                    <div class="swatches" role="group" aria-label={t("Accent colour")}>
                      {#each accents as c (c)}
                        <button
                          type="button"
                          class="swatch"
                          style:background={c}
                          style:color={onColor(c)}
                          aria-label={c}
                          aria-pressed={s.accent.toLowerCase() === c.toLowerCase()}
                          onclick={() => update({ accent: c })}
                        >{#if s.accent.toLowerCase() === c.toLowerCase()}<span transition:fade><Icon name="check" size={14} /></span>{/if}</button>
                      {/each}
                    </div>
                  </div>
                  <div class="set-row">
                    <span class="set-icon"><Icon name="moon" /></span>
                    <div class="set-text"><span>{t("Background")}</span></div>
                    <div class="swatches" role="group" aria-label={t("Background")}>
                      {#each themes as theme (theme.id)}
                        <button
                          type="button"
                          class="swatch theme"
                          style:background="linear-gradient(135deg, {theme.colors.canvas} 50%, {theme.colors.raised} 50%)"
                          aria-label={theme.name}
                          aria-pressed={themeOf(s.theme).id === theme.id}
                          use:tip={theme.name}
                          onclick={() => update({ theme: theme.id })}
                        >{#if themeOf(s.theme).id === theme.id}<span transition:fade><Icon name="check" size={14} /></span>{/if}</button>
                      {/each}
                    </div>
                  </div>
                </div>
              </div>
            {/if}
          </div>
        {/key}
      </div>
    </div>
  {/if}
</section>

<style>
  .settings {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
  }
  .sheet {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  header {
    --start: var(--lead-side);
  }
  .body {
    flex: 1;
    min-height: 0;
    padding: 12px 12px 28px;
  }
  /* One below the other in the middle of the page, and never so wide that a name is far from its
     control. */
  .panels {
    display: grid;
    grid-template-columns: minmax(0, 720px);
    justify-content: center;
    align-items: start;
    gap: 24px;
  }
  /* A heading, and below it the box with what belongs to it. */
  .panel {
    min-width: 0;
  }
  .panel > :global(.set) {
    padding: 6px 16px;
    border-radius: var(--radius);
    background: color-mix(in srgb, var(--ink) 4%, var(--canvas));
  }
  h2 {
    width: fit-content;
    margin: 0 0 6px 4px;
    border-radius: var(--radius-sm);
    font-size: 15px;
    font-weight: 600;
    line-height: 22px;
  }
  .intro {
    max-width: 76ch;
    margin: -2px 4px 8px;
    text-wrap: pretty;
  }
  /* The band stands between the name and the length, or below them where there is no room. */
  .holds {
    margin: -3px 0 -3px auto;
  }
  .holds + .pick {
    margin-left: 0;
  }
  .stack {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 8px;
  }
  .space {
    flex: none;
  }
  .test {
    display: block;
    padding-top: 12px;
  }
  .path {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .inline {
    display: flex;
    align-items: center;
    gap: 4px;
    margin-block: -3px;
  }
  .usage {
    height: 6px;
    border-radius: var(--radius-sm);
    background: var(--hover);
    overflow: hidden;
  }
  .usage span {
    display: block;
    height: 100%;
    border-radius: var(--radius-sm);
    background: var(--accent);
    transition: width 400ms var(--travel);
  }
  /* As wide as the choice needs, so a long name (a microphone's, a translation) fits; short ones
     share a width, so they line up below one another. */
  .pick {
    flex: 0 1 auto;
    min-width: 160px;
    max-width: min(440px, 100%);
    margin: -3px 0 -3px auto;
  }
  .volume {
    display: flex;
    align-items: center;
    gap: 12px;
    flex: 0 1 300px;
  }
  .percent {
    flex: none;
    width: 34px;
    text-align: right;
    color: var(--muted);
    font-size: 12px;
  }
  /* A hotkey: its keys end where every other choice ends. */
  .key {
    display: flex;
    align-items: center;
    gap: 4px;
    flex: none;
    height: 30px;
    margin: -3px -4px -3px 0;
    padding: 0 4px;
    border: 0;
    border-radius: var(--radius);
    background: transparent;
    transition: background-color 160ms ease;
  }
  .key:hover {
    background: var(--well);
  }
  .key kbd {
    min-width: 26px;
    background: var(--well);
  }
  .unset {
    color: var(--ghost);
  }
  .key.taken kbd {
    color: var(--danger);
    text-decoration: line-through;
  }
  .meta.taken {
    color: var(--danger);
  }
  .swatches {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .swatch {
    width: 24px;
    height: 24px;
    padding: 0;
    display: grid;
    place-items: center;
    border: 0;
    border-radius: var(--radius-sm);
    transition: transform 160ms var(--travel);
  }
  .swatch > span {
    display: grid;
  }
  /* The themes are nearly as dark as the page; a hair of a line shows where they end. */
  .swatch.theme {
    box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.2);
    color: var(--ink);
  }
  .swatch:active {
    transform: scale(0.9);
  }
</style>
