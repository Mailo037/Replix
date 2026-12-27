<script lang="ts">
  import { api, type AppWindow, type Excluded } from "../lib/api";
  import { appChoice, appIcon } from "../lib/appIcons.svelte";
  import { t } from "../lib/i18n.svelte";
  import { unfold } from "../lib/motion";
  import { store } from "../lib/store.svelte";
  import Icon from "./Icon.svelte";
  import Select from "./Select.svelte";

  // Programs that never end up in a recording.
  const s = $derived(store.settings!);
  let apps = $state<AppWindow[]>([]);

  const key = (exe: string) => exe.toLowerCase();

  function save(excluded: Excluded[]) {
    store.save({ ...s, excluded });
  }

  async function loadApps() {
    apps = await api.listApps().catch(() => apps);
  }
  loadApps();

  function add(app: AppWindow) {
    if (!s.excluded.some((e) => key(e.exe) === key(app.exe))) {
      save([...s.excluded, { exe: app.exe, name: app.name, path: app.path || null }]);
    }
  }

  function remove(exe: string) {
    save(s.excluded.filter((e) => key(e.exe) !== key(exe)));
  }

  const free = $derived(apps.filter((a) => !s.excluded.some((e) => key(e.exe) === key(a.exe))));
</script>

<div class="set">
  {#each s.excluded as e (key(e.exe))}
    {@const icon = appIcon(e.path ?? apps.find((a) => key(a.exe) === key(e.exe))?.path ?? null)}
    <div class="program set-line" transition:unfold>
      {#if icon}
        <span class="sign"><img src={icon} alt="" /></span>
      {:else}
        <span class="sign"><Icon name="app" /></span>
      {/if}
      <span class="set-text"><span>{e.name}</span><span class="meta mono">{e.exe}</span></span>
      <button type="button" class="btn danger" aria-label={t("Stop keeping {name} out", { name: e.name })} onclick={() => remove(e.exe)}>
        {t("Remove")}
      </button>
    </div>
  {/each}

  <div class="add-row set-line">
    <span class="sign"><Icon name="plus" /></span>
    <div class="add-select">
      <Select
        label={t("Keep a program out")}
        placeholder={t("Keep a program out…")}
        value={null}
        options={free.length
          ? free.map(appChoice)
          : [{ value: "", label: t("No other open windows"), hint: t("Open the program first") }]}
        onopen={loadApps}
        onchange={(exe) => {
          const app = free.find((a) => a.exe === exe);
          if (app) add(app);
        }}
      />
    </div>
    <span class="meta">{t("Open the program first.")}</span>
  </div>
</div>

<style>
  .program {
    gap: 12px;
    padding-block: 6px;
  }
  .program .btn {
    margin-right: -8px;
    padding: 0 8px;
  }
  .set-text .meta {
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
