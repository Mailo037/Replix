<script lang="ts">
  import { api, type AppWindow, type Profile, type Quality } from "../lib/api";
  import { appChoice, appIcon } from "../lib/appIcons.svelte";
  import { endsWithExe } from "../lib/platform";
  import { lengthLabel } from "../lib/format";
  import { t } from "../lib/i18n.svelte";
  import { unfold } from "../lib/motion";
  import { store } from "../lib/store.svelte";
  import Icon from "./Icon.svelte";
  import Select from "./Select.svelte";
  import Switch from "./Switch.svelte";

  // Games and apps with their own clip length, quality and so on.
  const s = $derived(store.settings!);
  let open = $state<string | null>(null);
  let apps = $state<AppWindow[]>([]);

  /** In the choices, "same as the general setting". */
  const SAME = "same";
  /** Says what the general setting is right now. */
  const same = (now: string) => ({ value: SAME, label: `${t("Default")} (${now})` }) as const;

  const key = (exe: string) => exe.toLowerCase();

  function save(profiles: Profile[]) {
    store.save({ ...s, profiles });
  }

  function change(exe: string, patch: Partial<Profile>) {
    save(s.profiles.map((p) => (key(p.exe) === key(exe) ? { ...p, ...patch } : p)));
  }

  function remove(exe: string) {
    save(s.profiles.filter((p) => key(p.exe) !== key(exe)));
    open = null;
  }

  async function loadApps() {
    apps = await api.listApps().catch(() => apps);
  }
  loadApps();

  function add(app: AppWindow) {
    if (!s.profiles.some((p) => key(p.exe) === key(app.exe))) {
      save([
        ...s.profiles,
        { exe: app.exe, name: app.name, path: app.path || null, ignore: false, bufferSeconds: null, fps: null, quality: null, recordMic: null },
      ]);
    }
    open = key(app.exe);
  }

  const qualityLabel: Record<Quality, string> = $derived({ low: t("Low"), medium: t("Medium"), high: t("High") });

  function summary(p: Profile): string {
    if (p.ignore) return t("Never recorded");
    const parts = [
      p.bufferSeconds !== null && lengthLabel(p.bufferSeconds),
      p.fps !== null && t("{n} fps", { n: p.fps }),
      p.quality !== null && t("{quality} quality", { quality: qualityLabel[p.quality] }),
      p.recordMic !== null && (p.recordMic ? t("Mic on") : t("Mic off")),
    ].filter(Boolean);
    return parts.length ? parts.join(" · ") : t("Default");
  }

  /** Where a program lives, for its icon: as added, else from a running window or a recorded track. */
  function pathOf(p: Profile): string | null {
    if (p.path) return p.path;
    const running = apps.find((a) => key(a.exe) === key(p.exe));
    if (running?.path) return running.path;
    for (const item of store.items) {
      for (const track of item.tracks) if (track.exe && endsWithExe(track.exe, p.exe)) return track.exe;
    }
    return null;
  }

  const free = $derived(apps.filter((a) => !s.profiles.some((p) => key(p.exe) === key(a.exe))));
</script>

<div class="set">
  {#each s.profiles as p (key(p.exe))}
    {@const expanded = open === key(p.exe)}
    {@const icon = appIcon(pathOf(p))}
    <div class="profile" class:open={expanded}>
      <button type="button" class="head set-line" aria-expanded={expanded} onclick={() => (open = expanded ? null : key(p.exe))}>
        {#if icon}
          <span class="sign" class:off={p.ignore}><img src={icon} alt="" /></span>
        {:else}
          <span class="sign" class:off={p.ignore}><Icon name="app" /></span>
        {/if}
        <span class="set-text"><span>{p.name}</span><span class="meta">{summary(p)}</span></span>
        <span class="chevron"><Icon name="chevronDown" size={16} /></span>
      </button>
      {#if expanded}
        <div class="body set" transition:unfold>
          <div class="set-row">
            <span class="set-icon"><Icon name="record" /></span>
            <span class="set-text"><span>{t("Record {name}", { name: p.name })}</span><span class="meta">{t("Off: Replix leaves it alone, even when it looks like a game")}</span></span>
            <Switch checked={!p.ignore} label={t("Record {name}", { name: p.name })} onchange={(v) => change(p.exe, { ignore: !v })} />
          </div>
          {#if !p.ignore}
            <div class="set-row">
              <span class="set-icon"><Icon name="clock" /></span>
              <span class="set-text">{t("Clip length")}</span>
              <div class="pick">
                <Select
                  label={t("Clip length")}
                  value={p.bufferSeconds ?? SAME}
                  options={[same(lengthLabel(s.bufferSeconds)), ...[15, 30, 60, 120, 300].map((n) => ({ value: n, label: lengthLabel(n) }))]}
                  onchange={(v) => change(p.exe, { bufferSeconds: v === SAME ? null : Number(v) })}
                />
              </div>
            </div>
            <div class="set-row">
              <span class="set-icon"><Icon name="gauge" /></span>
              <span class="set-text">{t("Frame rate")}</span>
              <div class="pick">
                <Select
                  label={t("Frame rate")}
                  value={p.fps ?? SAME}
                  options={[same(t("{n} fps", { n: s.fps })), ...[30, 60, 120].map((n) => ({ value: n, label: t("{n} fps", { n }) }))]}
                  onchange={(v) => change(p.exe, { fps: v === SAME ? null : Number(v) })}
                />
              </div>
            </div>
            <div class="set-row">
              <span class="set-icon"><Icon name="sparkle" /></span>
              <span class="set-text">{t("Quality")}</span>
              <div class="pick">
                <Select
                  label={t("Quality")}
                  value={p.quality ?? SAME}
                  options={[same(qualityLabel[s.quality]), ...(["low", "medium", "high"] as const).map((q) => ({ value: q, label: qualityLabel[q] }))]}
                  onchange={(v) => change(p.exe, { quality: v === SAME ? null : (v as Quality) })}
                />
              </div>
            </div>
            <div class="set-row">
              <span class="set-icon"><Icon name="mic" /></span>
              <span class="set-text">{t("Microphone")}</span>
              <div class="pick">
                <Select
                  label={t("Microphone")}
                  value={p.recordMic === null ? SAME : p.recordMic ? "on" : "off"}
                  options={[same(s.recordMic ? t("On") : t("Off")), { value: "on", label: t("On") }, { value: "off", label: t("Off") }]}
                  onchange={(v) => change(p.exe, { recordMic: v === SAME ? null : v === "on" })}
                />
              </div>
            </div>
          {/if}
          <div class="foot">
            <span class="meta mono">{p.exe}</span>
            <button type="button" class="btn danger" onclick={() => remove(p.exe)}>{t("Remove")}</button>
          </div>
        </div>
      {/if}
    </div>
  {/each}

  <div class="add-row set-line">
    <span class="sign"><Icon name="plus" /></span>
    <div class="add-select">
      <Select
        label={t("Add a game or app")}
        placeholder={t("Add a game or app…")}
        value={null}
        options={free.length
          ? free.map(appChoice)
          : [{ value: "", label: t("No other open windows"), hint: t("Start the game first") }]}
        onopen={loadApps}
        onchange={(exe) => {
          const app = free.find((a) => a.exe === exe);
          if (app) add(app);
        }}
      />
    </div>
    <span class="meta">{t("Open the game or app first.")}</span>
  </div>
</div>

<style>
  .sign {
    width: 20px;
    flex: none;
    display: grid;
    place-items: center;
    color: var(--muted);
  }
  .sign img {
    width: 20px;
    height: 20px;
  }
  /* A program Replix leaves alone looks switched off. */
  .sign.off {
    filter: grayscale(1);
    opacity: 0.5;
  }
  .head {
    width: calc(100% + 24px);
    gap: 12px;
    padding-block: 6px;
    border: 0;
    color: var(--ghost);
    text-align: left;
  }
  .head:not(:hover) {
    background: transparent;
  }
  /* The open one is lifted off the page with all that belongs to it. */
  .profile {
    margin: 0 -12px;
    padding: 0 12px;
    border-radius: var(--radius);
    transition: background-color 160ms ease;
  }
  .profile.open {
    background: color-mix(in srgb, var(--ink) 4%, transparent);
  }
  .chevron {
    display: flex;
    transition: transform 200ms var(--travel);
  }
  .open .chevron {
    transform: rotate(180deg);
  }
  .head .set-text > span:first-child {
    color: var(--ink);
  }
  .set-text {
    flex-basis: 120px;
  }
  .body {
    padding: 0 0 8px;
  }
  .pick {
    min-width: 160px;
    margin: -3px 0 -3px auto;
  }
  /* Below the names, which stand after their icons. */
  .foot {
    padding-left: 32px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    min-height: 40px;
  }
  .foot .btn {
    margin-right: -8px;
    padding: 0 8px;
  }
  .foot .mono {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .add-row {
    gap: 2px;
  }
  /* Wide enough for the longest translation of its prompt; the note beside it gives way. */
  .add-select {
    flex: 0 0 auto;
    max-width: 360px;
  }
  .add-row .meta {
    min-width: 0;
    margin-left: auto;
    padding-left: 12px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
