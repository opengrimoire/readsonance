<script lang="ts">
  import Check from "@lucide/svelte/icons/check";
  import Copy from "@lucide/svelte/icons/copy";

  import { t } from "../i18n/index.svelte.ts";
  import IconButton from "./IconButton.svelte";

  interface Props {
    text: string;
    onfail: (reason: unknown) => void;
  }

  const { text, onfail }: Props = $props();

  /** How long the button shows that it worked. */
  const SHOWN_MS = 1500;

  let isCopied = $state(false);

  async function copy(): Promise<void> {
    await navigator.clipboard.writeText(text);
    isCopied = true;
    setTimeout(() => {
      isCopied = false;
    }, SHOWN_MS);
  }
</script>

<div>
  <code>{text}</code>
  <IconButton
    icon={isCopied ? Check : Copy}
    label={isCopied ? t("action.copied") : `${t("action.copy")}: ${text}`}
    onclick={() => {
      copy().catch(onfail);
    }}
  />
</div>

<style>
  div {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding-left: 12px;
    border-radius: var(--radius);
    background: var(--surface-sunken);
  }

  code {
    min-width: 0;
    font-size: 13px;
    overflow-wrap: anywhere;
    user-select: all;
  }
</style>
