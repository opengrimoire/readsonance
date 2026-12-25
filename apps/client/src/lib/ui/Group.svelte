<script lang="ts">
  import type { Snippet } from "svelte";

  import { t } from "../i18n/index.svelte.ts";

  interface Props {
    /** What the choices are about. */
    label: string;
    /** Goes back to the choice of the app. Without it, there is no such button. */
    onreset?: (() => void) | undefined;
    children: Snippet;
  }

  const { label, onreset, children }: Props = $props();
</script>

<fieldset>
  <legend>{label}</legend>
  {#if onreset}
    <button type="button" aria-label="{t('action.reset')}: {label}" onclick={onreset}>
      {t("action.reset")}
    </button>
  {/if}
  {@render children()}
</fieldset>

<style>
  fieldset {
    position: relative;
    margin: 0;
    padding: 0;
    border: 0;
    min-width: 0;
  }

  legend {
    padding: 0 0 6px;
    color: var(--text-soft);
    font-size: 13px;
  }

  button {
    position: absolute;
    top: -26px;
    right: 0;
    padding: 2px 6px;
    border: 0;
    border-radius: 6px;
    background: none;
    color: var(--accent);
    font-size: 13px;
  }

  button:hover {
    background: var(--surface-sunken);
  }
</style>
