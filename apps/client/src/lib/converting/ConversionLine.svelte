<script lang="ts">
  import X from "@lucide/svelte/icons/x";

  import { t } from "../i18n/index.svelte.ts";
  import IconButton from "../ui/IconButton.svelte";
  import type { Conversions } from "./conversions.svelte.ts";

  const { conversions }: { conversions: Conversions } = $props();
  const current = $derived(conversions.current);
</script>

<!-- The place stays, so that a screen reader says the text when it comes. -->
<div role="status">
  {#if current}
    <p>
      <span id="conversion">{t("converting.name", { name: current.name })}</span>
      <progress aria-labelledby="conversion" max="1" value={current.done}></progress>
      <IconButton
        icon={X}
        label={t("converting.stop")}
        onclick={() => {
          conversions.stop();
        }}
      />
    </p>
  {/if}
</div>

<style>
  p {
    display: grid;
    grid-template-columns: 1fr auto;
    align-items: center;
    gap: 0 8px;
    margin: 0;
    padding: 4px 4px 12px 16px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--surface-raised);
    box-shadow: var(--shadow);
  }

  span {
    min-width: 0;
    padding: 8px 0;
    overflow-wrap: anywhere;
  }

  progress {
    grid-row: 2;
    grid-column: 1 / -1;
    width: calc(100% - 12px);
    height: 4px;
    border: 0;
    border-radius: 2px;
    background: var(--surface-sunken);
    accent-color: var(--accent);
    appearance: none;
  }

  progress::-webkit-progress-bar {
    border-radius: 2px;
    background: var(--surface-sunken);
  }

  progress::-webkit-progress-value {
    border-radius: 2px;
    background: var(--accent);
  }
</style>
