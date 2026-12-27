<script lang="ts">
  import type { TrackDefault } from "../lib/api";
  import { appIcon } from "../lib/appIcons.svelte";
  import { t } from "../lib/i18n.svelte";
  import { store } from "../lib/store.svelte";
  import { KINDS, withDefault } from "../lib/trackDefaults";
  import Icon from "./Icon.svelte";
  import Slider from "./Slider.svelte";

  // How each track starts out in the editor when a clip has no draft: one row per kind of
  // track, and one per program given its own in the editor's track menu.
  const s = $derived(store.settings!);
  const list = $derived(s.trackDefaults ?? []);
  const kinds: readonly string[] = KINDS;
  const programs = $derived(list.filter((d) => !kinds.includes(d.key)));

  const kindRows = $derived([
    { key: "game", label: t("Game"), hint: "", icon: "game" },
    { key: "app", label: t("Apps"), hint: t("Programs with a track of their own"), icon: "app" },
    { key: "desktop", label: t("Desktop"), hint: t("Everything else you hear"), icon: "desktop" },
    { key: "mic", label: t("Microphone"), hint: "", icon: "mic" },
  ]);

  const current = (key: string): TrackDefault => list.find((d) => d.key === key) ?? { key, name: "", enabled: true, volume: 1 };

  function change(key: string, patch: Partial<TrackDefault>) {
    store.save({ ...s, trackDefaults: withDefault(list, { ...current(key), ...patch }) });
  }

  function remove(key: string) {
    store.save({ ...s, trackDefaults: list.filter((d) => d.key !== key) });
  }
</script>

{#snippet controls(d: TrackDefault, name: string)}
  <button
    type="button"
    class="icon-btn"
    aria-pressed={!d.enabled}
    aria-label={d.enabled ? t("Mute {name}", { name }) : t("Unmute {name}", { name })}
    onclick={() => change(d.key, { enabled: !d.enabled })}
  >
    <Icon name={d.enabled ? "speaker" : "mute"} size={16} />
  </button>
  <div class="volume">
    <Slider
      label={t("{name} volume", { name })}
      min={0}
      max={100}
      step={5}
      value={Math.round(d.volume * 100)}
      valuetext="{Math.round(d.volume * 100)}%"
      disabled={!d.enabled}
      oninput={(v) => change(d.key, { volume: v / 100 })}
    />
    <span class="mono percent">{d.enabled ? `${Math.round(d.volume * 100)}%` : t("Off")}</span>
  </div>
{/snippet}

<div class="set">
  {#each kindRows as k (k.key)}
    <div class="track set-line">
      <span class="sign"><Icon name={k.icon} /></span>
      <span class="set-text"><span>{k.label}</span>{#if k.hint}<span class="meta">{k.hint}</span>{/if}</span>
      {@render controls(current(k.key), k.label)}
      {#if programs.length}<span class="room"></span>{/if}
    </div>
  {/each}
  {#each programs as d (d.key)}
    {@const icon = appIcon(d.path ?? null)}
    <div class="track set-line">
      {#if icon}
        <span class="sign"><img src={icon} alt="" /></span>
      {:else}
        <span class="sign"><Icon name="app" /></span>
      {/if}
      <span class="set-text"><span>{d.name || d.key}</span><span class="meta mono">{d.key}</span></span>
      {@render controls(d, d.name || d.key)}
      <button
        type="button"
        class="icon-btn"
        aria-label={t("Forget the default for {name}", { name: d.name || d.key })}
        onclick={() => remove(d.key)}
      >
        <Icon name="close" size={14} />
      </button>
    </div>
  {/each}
  <p class="meta hint set-whole">{t("Right-click a track in the editor to give one program its own default.")}</p>
</div>

<style>
  .track {
    gap: 12px;
    padding-block: 4px;
  }
  .set-text .mono {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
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
  /* The same share of every row, so all sliders stand below one another. */
  .volume {
    display: flex;
    align-items: center;
    gap: 12px;
    flex: 0 0 min(300px, 42%);
    margin-left: -8px;
  }
  /* Where a program's cross stands in the rows below. */
  .room {
    width: 32px;
    flex: none;
  }
  .percent {
    flex: none;
    width: 34px;
    text-align: right;
    color: var(--muted);
    font-size: 12px;
  }
  .hint {
    margin: 6px 0 0;
  }
</style>
