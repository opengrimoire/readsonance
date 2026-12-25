<script lang="ts">
  import Download from "@lucide/svelte/icons/download";
  import X from "@lucide/svelte/icons/x";

  import type { BookElsewhere, DevicesState } from "../backend/devices.ts";
  import type { Backend } from "../backend/types.ts";
  import { formatSize, t } from "../i18n/index.svelte.ts";
  import Button from "../ui/Button.svelte";
  import IconButton from "../ui/IconButton.svelte";

  interface Props {
    backend: Backend;
    books: readonly BookElsewhere[];
    downloads: DevicesState["downloads"];
    onfail: (reason: unknown) => void;
  }

  const { backend, books, downloads, onfail }: Props = $props();
  const id = $props.id();

  function titleOf(book: BookElsewhere): string {
    return book.title ?? t("library.unknownTitle");
  }
</script>

<section aria-labelledby="{id}-title">
  <h2 id="{id}-title">{t("elsewhere.title")}</h2>
  <ul>
    {#each books as book (book.id)}
      {const download = $derived(downloads[book.id])}
      <li>
        <div class="book">
          <p class="title">{titleOf(book)}</p>
          {#if book.authors.length > 0}<p class="soft">{book.authors.join(", ")}</p>{/if}
          {#if download?.trouble}
            <p class="soft" role="status">{t(`devices.trouble.${download.trouble}`)}</p>
          {:else if download}
            <div class="state">
              <progress
                aria-label={titleOf(book)}
                max={download.bytes || 1}
                value={download.bytes === 0 ? undefined : download.here}
              ></progress>
              <span class="soft">
                {download.bytes === 0
                  ? t("elsewhere.waiting")
                  : t("elsewhere.progress", {
                      done: formatSize(download.here),
                      total: formatSize(download.bytes),
                    })}
              </span>
            </div>
          {/if}
        </div>
        {#if !download || download.trouble}
          <Button
            onclick={() => {
              backend.fetchBook(book.id).catch(onfail);
            }}
          >
            <Download size={18} />{t(download ? "analysis.retry" : "elsewhere.fetch")}
          </Button>
        {/if}
        {#if download}
          <IconButton
            icon={X}
            label={`${t(download.trouble ? "action.close" : "analysis.stop")}: ${titleOf(book)}`}
            onclick={() => {
              backend.stopFetching(book.id).catch(onfail);
            }}
          />
        {/if}
      </li>
    {/each}
  </ul>
</section>

<style>
  section {
    margin-top: 40px;
  }

  h2 {
    margin: 0 0 12px;
    font-size: 16px;
  }

  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 60px;
    padding: 10px 0;
    border-bottom: 1px solid var(--line);
  }

  .book {
    display: grid;
    flex: 1;
    gap: 2px;
    min-width: 0;
  }

  p {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .title {
    font-weight: 600;
  }

  .soft {
    color: var(--text-soft);
    font-size: 13px;
    font-variant-numeric: tabular-nums;
  }

  .state {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  progress {
    flex: 1;
    min-width: 0;
    max-width: 240px;
    accent-color: var(--accent);
  }
</style>
