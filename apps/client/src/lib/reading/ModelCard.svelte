<script lang="ts">
  import { formatSize, t } from "../i18n/index.svelte.ts";
  import Button from "../ui/Button.svelte";

  interface Props {
    /** Size of the download. */
    bytes: number;
    onaccept: () => void;
    ondecline: () => void;
  }

  const { bytes, onaccept, ondecline }: Props = $props();
  const id = $props.id();
</script>

<section aria-labelledby="{id}-title">
  <h2 id="{id}-title">{t("analysis.ask")}</h2>
  <p>{t("analysis.book.ask", { size: formatSize(bytes) })}</p>
  <div>
    <Button onclick={ondecline}>{t("analysis.notNow")}</Button>
    <Button kind="main" onclick={onaccept}>{t("analysis.download")}</Button>
  </div>
</section>

<style>
  section {
    position: absolute;
    z-index: 2;
    right: 16px;
    bottom: 44px;
    width: min(400px, calc(100% - 32px));
    padding: 20px;
    border: 1px solid var(--line);
    border-radius: 12px;
    background: var(--surface-raised);
    box-shadow: var(--shadow);
  }

  h2 {
    margin: 0 0 6px;
    font-size: 16px;
  }

  p {
    margin: 0 0 16px;
    color: var(--text-soft);
    font-size: 14px;
  }

  div {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
</style>
