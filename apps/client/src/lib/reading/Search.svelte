<script lang="ts">
  import type { Found } from "../backend/types.ts";
  import { t } from "../i18n/index.svelte.ts";

  interface Props {
    search: (query: string) => Promise<readonly Found[]>;
    onopen: (found: Found) => void;
    onfail: (reason: unknown) => void;
  }

  const { search, onopen, onfail }: Props = $props();

  /** Time without typing before a search starts, in milliseconds. */
  const PAUSE = 250;
  /** Rust stops at this number of results. */
  const MOST_RESULTS = 200;

  let query = $state("");
  let results = $state.raw<readonly Found[] | null>(null);
  let opened = $state.raw<Found | null>(null);

  $effect(() => {
    const text = query.trim();
    if (!text) {
      results = null;
      return;
    }
    let isCurrent = true;
    const timer = setTimeout(() => {
      search(text).then((found) => {
        if (isCurrent) results = found;
      }, onfail);
    }, PAUSE);
    return () => {
      isCurrent = false;
      clearTimeout(timer);
    };
  });

  function focus(field: HTMLInputElement): void {
    field.focus();
  }
</script>

<div class="field">
  <input
    type="search"
    placeholder={t("reader.searchField")}
    aria-label={t("reader.searchField")}
    maxlength="100"
    bind:value={query}
    {@attach focus}
  />
</div>

{#if results}
  {#if results.length === 0}
    <p>{t("reader.noResults")}</p>
  {:else}
    {#if results.length >= MOST_RESULTS}
      <p>{t("reader.manyResults", { count: results.length })}</p>
    {/if}
    <ol>
      {#each results as found, index (index)}
        <li>
          <button
            type="button"
            aria-current={found === opened ? "location" : undefined}
            onclick={() => {
              opened = found;
              onopen(found);
            }}
          >
            {found.before}<mark>{found.text}</mark>{found.after}
          </button>
        </li>
      {/each}
    </ol>
  {/if}
{/if}

<style>
  .field {
    padding: 0 16px 12px;
  }

  input {
    width: 100%;
    min-height: var(--control);
    padding: 0 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--surface);
  }

  p {
    margin: 0;
    padding: 4px 20px 8px;
    color: var(--text-soft);
  }

  ol {
    margin: 0;
    padding: 0 8px 16px;
    list-style: none;
  }

  button {
    display: block;
    width: 100%;
    padding: 9px 12px;
    border: 0;
    border-radius: var(--radius);
    background: none;
    color: var(--text-soft);
    text-align: left;
    overflow-wrap: anywhere;
  }

  button:is(:hover, [aria-current]) {
    background: var(--surface-sunken);
  }

  mark {
    background: none;
    color: var(--text);
    font-weight: 600;
  }
</style>
