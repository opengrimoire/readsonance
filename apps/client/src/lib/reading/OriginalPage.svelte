<script lang="ts">
  import ChevronLeft from "@lucide/svelte/icons/chevron-left";
  import ChevronRight from "@lucide/svelte/icons/chevron-right";
  import ZoomIn from "@lucide/svelte/icons/zoom-in";

  import type { Backend } from "../backend/types.ts";
  import { OriginalPages } from "../converting/original.ts";
  import { t } from "../i18n/index.svelte.ts";
  import { Latest } from "../latest.ts";
  import type { Place } from "../reader/view.ts";
  import IconButton from "../ui/IconButton.svelte";

  interface Props {
    backend: Backend;
    /** The ID of the open book. */
    book: string;
    /** What the person sees now. Each movement shows its page again. */
    place: Place | null;
    /** Finds the page of the original for what the person sees, from 0. */
    find: () => Promise<number | null>;
    onfail: (reason: unknown) => void;
  }

  const { backend, book, place, find, onfail }: Props = $props();

  let pages = $state.raw<OriginalPages | null>(null);
  /** The page to show, from 0. */
  let page = $state<number | null>(null);
  /** The page on the screen. Its address is `null` when the page cannot be shown. */
  let shown = $state.raw<{ readonly page: number; readonly address: string | null } | null>(null);
  /** Whether the file cannot be read. */
  let isBroken = $state(false);
  let isLarge = $state(false);

  $effect(() => {
    const closing = new AbortController();
    OriginalPages.open(backend, book, closing.signal).then(
      (opened) => {
        pages = opened;
      },
      (reason: unknown) => {
        if (closing.signal.aborted) return;
        console.error(reason);
        isBroken = true;
      },
    );
    return () => {
      closing.abort();
      pages = null;
    };
  });

  $effect(() => {
    if (!place) return;
    let isCurrent = true;
    find().then((found) => {
      if (isCurrent) page = found ?? 0;
    }, onfail);
    return () => {
      isCurrent = false;
    };
  });

  const painting = new Latest<{ readonly from: OriginalPages; readonly page: number }>(
    async ({ from, page }) => {
      const picture = await from.page(page);
      if (from === pages) shown = { page, address: picture && URL.createObjectURL(picture) };
    },
    (reason) => {
      if (!pages) return;
      console.error(reason);
      isBroken = true;
    },
  );
  $effect(() => {
    if (pages && page !== null) painting.set({ from: pages, page });
  });
  $effect(() => {
    const address = shown?.address;
    return () => {
      if (address) URL.revokeObjectURL(address);
    };
  });
</script>

<div class="tools">
  <IconButton
    icon={ChevronLeft}
    label={t("original.previous")}
    disabled={!pages || !page}
    onclick={() => {
      page = (page ?? 0) - 1;
    }}
  />
  <span role="status">
    {pages && page !== null ? t("original.number", { page: page + 1, count: pages.count }) : ""}
  </span>
  <IconButton
    icon={ChevronRight}
    label={t("original.next")}
    disabled={!pages || page === null || page + 1 >= pages.count}
    onclick={() => {
      page = (page ?? 0) + 1;
    }}
  />
  <IconButton
    icon={ZoomIn}
    label={t("original.larger")}
    pressed={isLarge}
    onclick={() => {
      isLarge = !isLarge;
    }}
  />
</div>
{#if shown?.address && !isBroken}
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <div class="page" tabindex="0" role="region" aria-label={t("reader.original")}>
    <img
      class={{ large: isLarge }}
      src={shown.address}
      alt={t("original.number", { page: shown.page + 1, count: pages?.count ?? 0 })}
    />
  </div>
{:else if shown || isBroken}
  <p>{t("original.failed")}</p>
{/if}

<style>
  .tools {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 0 8px 8px;
  }

  span {
    min-width: 110px;
    color: var(--text-soft);
    font-size: 13px;
    font-variant-numeric: tabular-nums;
    text-align: center;
  }

  .tools > :global(:last-child) {
    margin-left: auto;
  }

  .page {
    flex: 1;
    min-height: 0;
    overflow: auto;
    border-top: 1px solid var(--line);
    border-radius: 0 0 11px 11px;
  }

  img {
    display: block;
    width: 100%;
  }

  .large {
    width: 200%;
  }

  p {
    margin: 0;
    padding: 0 20px 20px;
    color: var(--text-soft);
  }
</style>
