<script lang="ts">
  import type { AnalysisStatus } from "../backend/types.ts";
  import { formatSize, t } from "../i18n/index.svelte.ts";
  import Button from "../ui/Button.svelte";

  interface Props {
    status: AnalysisStatus;
    onresume: () => void;
    onstop: () => void;
  }

  const { status, onresume, onstop }: Props = $props();
  const id = $props.id();

  const text = $derived.by(() => {
    switch (status.state) {
      case "idle":
        return "";
      case "needs-model":
        return t("music.askText", { size: formatSize(status.bytes) });
      case "downloading":
        return t("music.downloading", {
          done: formatSize(status.done),
          total: formatSize(status.total),
        });
      case "working":
        return t("music.reading", { percent: Math.floor(status.done * 100) });
      case "waiting":
        return t("music.waiting", { percent: Math.floor(status.done * 100) });
      case "stopped":
        return t("music.stopped");
      case "complete":
        return t("music.complete");
      case "failed":
        return t(`music.failed.${status.problem}`);
    }
  });
  /** How much is done, from 0 to 1, while something runs. */
  const done = $derived.by(() => {
    if (status.state === "downloading") return status.done / status.total;
    return status.state === "working" || status.state === "waiting" ? status.done : null;
  });
</script>

<div>
  <p id="{id}-text">{text}</p>
  {#if done !== null}
    <progress value={done} aria-labelledby="{id}-text"></progress>
    <Button onclick={onstop}>{t("music.stop")}</Button>
  {:else if status.state === "needs-model"}
    <Button kind="main" onclick={onresume}>{t("music.download")}</Button>
  {:else if status.state === "stopped"}
    <Button onclick={onresume}>{t("music.continue")}</Button>
  {:else if status.state === "failed"}
    <Button onclick={onresume}>{t("music.retry")}</Button>
  {/if}
</div>

<style>
  div {
    display: grid;
    justify-items: start;
    gap: 12px;
    padding: 4px 20px 20px;
  }

  p {
    margin: 0;
    font-size: 14px;
    font-variant-numeric: tabular-nums;
  }

  progress {
    width: 100%;
    height: 6px;
    border: 0;
    border-radius: 999px;
    overflow: hidden;
    appearance: none;
    background: var(--surface-sunken);
  }

  progress::-webkit-progress-bar {
    background: var(--surface-sunken);
  }

  progress::-webkit-progress-value {
    background: var(--accent);
  }
</style>
