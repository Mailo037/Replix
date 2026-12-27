<script lang="ts">
  import { outside } from "../../lib/editor/actions";
  import { markerIcon, markerIcons } from "../../lib/editor/labels";
  import type { EditorSession } from "../../lib/editor/session.svelte";
  import { position } from "../../lib/format";
  import { t } from "../../lib/i18n.svelte";
  import { pop } from "../../lib/motion";
  import { tip } from "../../lib/tooltip";
  import Icon from "../Icon.svelte";

  /** Names a marker, gives it an icon or takes it away. */
  let { ed, at, x, y, onclose }: { ed: EditorSession; at: number; x: number; y: number; onclose: () => void } = $props();

  const marker = $derived(ed.markers.find((m) => m.at === at));
</script>

{#if marker}
  {@const m = marker}
  <div class="marker-menu menu" role="dialog" aria-label={t("Marker at {time}", { time: position(m.at) })} style:left="{x}px" style:top="{y}px" use:outside={onclose} transition:pop>
    <!-- svelte-ignore a11y_autofocus -->
    <input
      class="marker-input field"
      aria-label={t("Marker name")}
      placeholder={t("Name this moment")}
      maxlength="80"
      spellcheck="false"
      autofocus
      value={m.name ?? ""}
      oninput={(e) => ed.editMarker(at, { name: e.currentTarget.value.trim() ? e.currentTarget.value : undefined })}
      onkeydown={(e) => e.key === "Enter" && onclose()}
    />
    <div class="marker-icons" role="radiogroup" aria-label={t("Icon")}>
      {#each markerIcons() as icon (icon.name)}
        <button
          type="button"
          role="radio"
          aria-checked={markerIcon(m) === icon.name}
          aria-label={icon.label}
          use:tip={icon.label}
          onclick={() => ed.editMarker(at, { icon: icon.name === "flag" ? undefined : icon.name })}
        >
          <Icon name={icon.name} size={16} />
        </button>
      {/each}
    </div>
    <button
      type="button"
      class="menu-row danger"
      onclick={() => {
        ed.removeMarker(at);
        onclose();
      }}
    >
      <Icon name="trash" size={16} />{t("Remove marker")}
    </button>
  </div>
{/if}

<style>
  .marker-menu {
    position: fixed;
    z-index: 50;
    width: 252px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .marker-icons {
    display: grid;
    grid-template-columns: repeat(9, 1fr);
  }
  .marker-icons button {
    height: 26px;
    padding: 0;
    display: grid;
    place-items: center;
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--ghost);
    transition: background-color 160ms ease, color 160ms ease;
  }
  .marker-icons button:hover {
    color: var(--ink);
  }
  .marker-icons button[aria-checked="true"] {
    background: var(--chosen);
    color: var(--mark);
  }
</style>
