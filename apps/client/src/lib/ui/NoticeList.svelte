<script lang="ts">
  import X from "@lucide/svelte/icons/x";

  import { t } from "../i18n/index.svelte.ts";
  import type { Notices } from "../notices.svelte.ts";
  import IconButton from "./IconButton.svelte";

  const { notices }: { notices: Notices } = $props();
</script>

<div role="status">
  <ul>
    {#each notices.all as notice (notice.id)}
      <li>
        <span>{notice.text}</span>
        <IconButton
          icon={X}
          label={t("action.close")}
          onclick={() => {
            notices.close(notice.id);
          }}
        />
      </li>
    {/each}
  </ul>
</div>

<style>
  ul {
    position: fixed;
    z-index: 10;
    right: 16px;
    bottom: 16px;
    display: grid;
    gap: 8px;
    width: min(400px, calc(100vw - 32px));
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 4px 4px 4px 16px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--surface-raised);
    box-shadow: var(--shadow);
  }

  span {
    flex: 1;
    min-width: 0;
    padding: 8px 0;
    overflow-wrap: anywhere;
  }
</style>
