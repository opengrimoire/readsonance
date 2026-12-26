<script lang="ts" module>
  /** A track in the list. */
  export interface FoundTrack {
    readonly id: string;
    readonly title: string;
    /** What else the person must know about it. */
    readonly about: readonly (string | null)[];
  }
</script>

<script lang="ts">
  import Check from "@lucide/svelte/icons/check";

  import { t } from "../i18n/index.svelte.ts";

  interface Props {
    search: (query: string) => Promise<readonly FoundTrack[]>;
    /** The tracks that are chosen, when the person can choose many. */
    chosen?: readonly string[];
    onchoose: (track: string) => void;
    onfail: (reason: unknown) => void;
  }

  const { search, chosen, onchoose, onfail }: Props = $props();

  /** Time without typing before a search starts, in milliseconds. */
  const PAUSE = 250;

  let query = $state("");
  let tracks = $state.raw<readonly FoundTrack[] | null>(null);

  $effect(() => {
    const text = query.trim();
    let isCurrent = true;
    const start = (): void => {
      search(text).then((found) => {
        if (isCurrent) tracks = found;
      }, onfail);
    };
    // The first list comes at once.
    const timer = setTimeout(start, text === "" ? 0 : PAUSE);
    return () => {
      isCurrent = false;
      clearTimeout(timer);
    };
  });

  function focus(field: HTMLInputElement): void {
    field.focus({ preventScroll: true });
  }
</script>

<div>
  <input
    type="search"
    placeholder={t("scenes.search")}
    aria-label={t("scenes.search")}
    maxlength="100"
    bind:value={query}
    {@attach focus}
  />
  {#if tracks?.length === 0}
    <p>{t("reader.noResults")}</p>
  {:else if tracks}
    <ul>
      {#each tracks as track (track.id)}
        <li>
          <button
            type="button"
            aria-pressed={chosen?.includes(track.id)}
            onclick={() => {
              onchoose(track.id);
            }}
          >
            <span>
              {track.title}
              <small>{track.about.filter((part) => part !== null).join(" · ")}</small>
            </span>
            {#if chosen?.includes(track.id)}<Check size={16} />{/if}
          </button>
        </li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  div {
    border: 1px solid var(--line);
    border-radius: var(--radius);
    overflow: hidden;
  }

  input {
    width: 100%;
    min-height: var(--control);
    padding: 0 12px;
    border: 0;
    background: var(--surface);
  }

  p {
    margin: 0;
    padding: 8px 12px 12px;
    color: var(--text-soft);
    font-size: 14px;
  }

  ul {
    max-height: 240px;
    margin: 0;
    padding: 4px;
    border-top: 1px solid var(--line);
    overflow-y: auto;
    list-style: none;
  }

  button {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    width: 100%;
    padding: 7px 8px;
    border: 0;
    border-radius: 6px;
    background: none;
    font-size: 14px;
    text-align: left;
    overflow-wrap: anywhere;
  }

  button > :global(svg) {
    flex: none;
  }

  button:hover {
    background: var(--surface-sunken);
  }

  small {
    display: block;
    color: var(--text-soft);
    font-size: 12px;
  }
</style>
