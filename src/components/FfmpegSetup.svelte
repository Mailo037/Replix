<script lang="ts">
  import { listen } from "@tauri-apps/api/event";
  import { onMount } from "svelte";
  import { api, type FfmpegSetup } from "../lib/api";
  import { t } from "../lib/i18n.svelte";
  import { rise } from "../lib/motion";

  // FFmpeg is not in the installer: on first start Replix downloads it, and records once it is there.
  let setup = $state<FfmpegSetup>({ state: "ready" });

  onMount(() => {
    const unlisten = listen<FfmpegSetup>("ffmpeg-setup", (e) => (setup = e.payload));
    // Asked after listening, so a change in between is not missed.
    unlisten.then(() => api.ffmpegSetup().then((s) => (setup = s)));
    return () => {
      unlisten.then((f) => f());
    };
  });

  const mb = (bytes: number) => Math.round(bytes / 1024 / 1024);
  const share = $derived(setup.state === "downloading" && setup.total > 0 ? setup.done / setup.total : 0);
</script>

{#if setup.state !== "ready"}
  <div class="setup" role="status" aria-live="polite" transition:rise>
    <span class="text">
      {#if setup.state === "failed"}
        <strong>{t("FFmpeg is missing")}</strong>
        <span class="error" title={setup.error}>{setup.error}</span>
      {:else}
        <strong>{t("Getting FFmpeg ready")}</strong>
        <span>
          {#if setup.state === "downloading"}
            {t("Downloading, {done} of {total} MB. Recording starts when it is done.", { done: mb(setup.done), total: mb(setup.total) })}
          {:else if setup.state === "unpacking"}
            {t("Unpacking…")}
          {:else}
            {t("Checking…")}
          {/if}
        </span>
      {/if}
    </span>
    {#if setup.state === "failed"}
      <button type="button" class="btn primary" onclick={() => api.retryFfmpeg()}>{t("Try again")}</button>
    {:else}
      <span class="bar" aria-hidden="true"><span class="fill" style:width="{Math.round(share * 100)}%"></span></span>
    {/if}
  </div>
{/if}

<style>
  .setup {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 16px;
    z-index: 55;
    width: min(500px, calc(100% - 32px));
    margin-inline: auto;
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 8px 14px;
    border-radius: var(--radius);
    background: var(--raised);
    box-shadow: var(--float);
  }
  .text {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .text strong {
    font-weight: 600;
  }
  .text span {
    font-size: 12px;
    color: var(--muted);
  }
  .text .error {
    color: var(--danger);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .bar {
    flex: none;
    width: 96px;
    height: 4px;
    border-radius: var(--radius-sm);
    background: var(--hover);
    overflow: hidden;
  }
  .fill {
    display: block;
    height: 100%;
    border-radius: inherit;
    background: var(--accent);
    transition: width 200ms linear;
  }
</style>
