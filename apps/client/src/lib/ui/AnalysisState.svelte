<script lang="ts">
  import type { AnalysisView } from "../analysis.svelte.ts";
  import type { Subject } from "../backend/types.ts";
  import { formatSize, t } from "../i18n/index.svelte.ts";
  import Button from "./Button.svelte";

  interface Props {
    /** What the analysis is about. */
    subject: Subject;
    analysis: AnalysisView;
  }

  const { subject, analysis }: Props = $props();
  const id = $props.id();

  const status = $derived(analysis.status);
  const text = $derived.by(() => {
    switch (status.state) {
      case "idle":
        return "";
      case "needs-model":
        return t(`analysis.${subject}.ask`, { size: formatSize(status.bytes) });
      case "downloading":
        return t("analysis.downloading", {
          done: formatSize(status.done),
          total: formatSize(status.total),
        });
      case "working":
      case "waiting":
        return t(`analysis.${subject}.${status.state}`, {
          percent: Math.floor(status.done * 100),
        });
      case "stopped":
      case "complete":
        return t(`analysis.${subject}.${status.state}`);
      case "failed":
        return status.problem === "content"
          ? t(`analysis.${subject}.content`)
          : t(`analysis.failed.${status.problem}`);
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
    <Button onclick={analysis.stop}>{t("analysis.stop")}</Button>
  {:else if status.state === "needs-model"}
    <Button kind="main" onclick={analysis.resume}>{t("analysis.download")}</Button>
  {:else if status.state === "stopped"}
    <Button onclick={analysis.resume}>{t("analysis.continue")}</Button>
  {:else if status.state === "failed"}
    <Button onclick={analysis.resume}>{t("analysis.retry")}</Button>
  {/if}
</div>

<style>
  div {
    display: grid;
    justify-items: start;
    gap: 12px;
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
