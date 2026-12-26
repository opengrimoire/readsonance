<script lang="ts">
  import MusicIcon from "@lucide/svelte/icons/music";
  import DevicesIcon from "@lucide/svelte/icons/monitor-smartphone";
  import Plus from "@lucide/svelte/icons/plus";
  import Trash from "@lucide/svelte/icons/trash-2";

  import type { BookElsewhere } from "../backend/devices.ts";
  import type { AddedFile, Backend, BookEntry } from "../backend/types.ts";
  import type { DevicesView } from "../devices.svelte.ts";
  import { t } from "../i18n/index.svelte.ts";
  import type { Notices } from "../notices.svelte.ts";
  import Button from "../ui/Button.svelte";
  import Confirm from "../ui/Confirm.svelte";
  import IconButton from "../ui/IconButton.svelte";
  import BooksElsewhere from "./BooksElsewhere.svelte";
  import Cover from "./Cover.svelte";

  interface Props {
    backend: Backend;
    devices: DevicesView;
    notices: Notices;
    onopen: (book: BookEntry) => void;
    /** Shows the music. */
    onmusic: () => void;
    /** Shows the other devices of the person. */
    ondevices: () => void;
  }

  const { backend, devices, notices, onopen, onmusic, ondevices }: Props = $props();

  /** The books, or `null` until the backend answers. */
  let books = $state.raw<readonly BookEntry[] | null>(null);
  let elsewhere = $state.raw<readonly BookElsewhere[]>([]);
  let toRemove = $state.raw<BookEntry | null>(null);
  let filesOver = $state(false);

  function explain(reason: unknown): void {
    notices.explain(reason);
  }

  async function refresh(): Promise<void> {
    [books, elsewhere] = await Promise.all([backend.listBooks(), backend.booksElsewhere()]);
  }

  async function added(files: readonly AddedFile[]): Promise<void> {
    filesOver = false;
    notices.explainFiles(files);
    if (files.some((file) => file.new)) await refresh();
  }

  async function choose(): Promise<void> {
    await added(await backend.chooseBooks());
  }

  async function remove(): Promise<void> {
    const book = toRemove;
    toRemove = null;
    if (!book) return;
    await backend.removeBook(book.id);
    await refresh();
  }

  function percent(book: BookEntry): number {
    return Math.round((book.progress ?? 0) * 100);
  }

  function titleOf(book: BookEntry): string {
    return book.title ?? t("library.unknownTitle");
  }

  $effect(() => {
    refresh().catch(explain);
    const subscriptions = [
      backend.onBooksAdded((files) => {
        added(files).catch(explain);
      }),
      backend.onBooksChanged(() => {
        refresh().catch(explain);
      }),
      backend.onFilesOver((over) => {
        filesOver = over;
      }),
    ];
    return () => {
      for (const subscription of subscriptions) {
        subscription.then((unsubscribe) => {
          unsubscribe();
        }, explain);
      }
    };
  });
</script>

<main>
  <header>
    <h1>{t("library.title")}</h1>
    <IconButton icon={MusicIcon} label={t("music.title")} onclick={onmusic} />
    <IconButton icon={DevicesIcon} label={t("devices.title")} onclick={ondevices} />
    {#if books?.length !== 0}
      <Button
        onclick={() => {
          choose().catch(explain);
        }}
      >
        <Plus size={18} /><span class="word">{t("library.add")}</span>
      </Button>
    {/if}
  </header>

  {#if books?.length === 0}
    <section class="empty">
      <p>{t(backend.phone ? "library.emptyPhone" : "library.empty")}</p>
      <Button
        kind="main"
        onclick={() => {
          choose().catch(explain);
        }}
      >
        {t("library.add")}
      </Button>
    </section>
  {:else if books}
    <ul>
      {#each books as book (book.id)}
        <li>
          <button
            type="button"
            class="open"
            onclick={() => {
              onopen(book);
            }}
          >
            <span class="cover"><Cover {backend} {book} /></span>
            <span class="title">{titleOf(book)}</span>
            <span class="author">{book.authors.join(", ")}</span>
          </button>
          <div class="state">
            {#if book.progress !== null}
              <progress max="100" value={percent(book)}></progress>
              <span>{t("library.progress", { percent: percent(book) })}</span>
            {/if}
          </div>
          <div class="remove">
            <IconButton
              icon={Trash}
              label={`${t("action.remove")}: ${titleOf(book)}`}
              onclick={() => {
                toRemove = book;
              }}
            />
          </div>
        </li>
      {/each}
    </ul>
  {/if}

  {#if elsewhere.length > 0}
    <BooksElsewhere
      {backend}
      books={elsewhere}
      downloads={devices.state?.downloads ?? {}}
      onfail={explain}
    />
  {/if}
</main>

{#if filesOver}
  <div class="drop" role="status">{t("library.drop")}</div>
{/if}

{#if toRemove}
  <Confirm
    title={t("library.removeTitle", { title: titleOf(toRemove) })}
    text={devices.hasOthers
      ? `${t("library.removeText")} ${t("library.removeEverywhere")}`
      : t("library.removeText")}
    action={t("action.remove")}
    onclose={() => {
      toRemove = null;
    }}
    onconfirm={() => {
      remove().catch(explain);
    }}
  />
{/if}

<style>
  main {
    height: 100%;
    overflow-y: auto;
    padding: 0 clamp(16px, 4vw, 48px) 48px;
  }

  header {
    position: sticky;
    z-index: 1;
    top: 0;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 20px 0 16px;
    background: var(--surface);
  }

  h1 {
    flex: 1;
    margin: 0;
    font-size: 24px;
    letter-spacing: -0.01em;
  }

  /* A phone has room for the icon only. The word stays the name of the button. */
  @media (max-width: 440px) {
    .word {
      position: absolute;
      width: 1px;
      height: 1px;
      overflow: hidden;
      clip-path: inset(50%);
    }
  }

  .empty {
    display: grid;
    justify-items: center;
    gap: 16px;
    margin-top: 12vh;
    padding: 48px 24px;
    border: 1px dashed var(--line);
    border-radius: 12px;
    text-align: center;
  }

  .empty p {
    margin: 0;
    color: var(--text-soft);
  }

  ul {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(160px, 42vw), 1fr));
    gap: 32px 24px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    position: relative;
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .open {
    display: block;
    width: 100%;
    padding: 0;
    border: 0;
    border-radius: 6px;
    background: none;
    text-align: left;
  }

  .cover {
    display: block;
    aspect-ratio: 2 / 3;
    margin-bottom: 10px;
    overflow: hidden;
    border-radius: 6px;
    background: var(--surface-sunken);
    box-shadow: 0 2px 10px rgb(0 0 0 / 16%);
  }

  .title {
    display: -webkit-box;
    overflow: hidden;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    font-weight: 600;
    line-height: 1.3;
    overflow-wrap: anywhere;
  }

  .author {
    display: block;
    overflow: hidden;
    margin-top: 2px;
    color: var(--text-soft);
    font-size: 13px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .state {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 20px;
    margin-top: 6px;
    color: var(--text-soft);
    font-size: 12px;
    white-space: nowrap;
  }

  progress {
    flex: 1;
    min-width: 0;
    height: 3px;
    overflow: hidden;
    border: 0;
    border-radius: 2px;
    appearance: none;
    background: var(--line);
  }

  progress::-webkit-progress-bar {
    background: var(--line);
  }

  progress::-webkit-progress-value {
    background: var(--accent);
  }

  .remove {
    position: absolute;
    top: 6px;
    right: 6px;
    border-radius: var(--radius);
    background: var(--surface-raised);
    box-shadow: 0 1px 4px rgb(0 0 0 / 24%);
  }

  /* A mouse shows the button on demand. A touch screen has no such state, so the button is always
     there, below the cover. */
  @media (hover: none) {
    .remove {
      inset: auto -8px -8px auto;
      background: none;
      box-shadow: none;
    }

    li {
      padding-right: 28px;
      padding-bottom: 8px;
    }

    .cover {
      margin-right: -28px;
    }
  }

  @media (hover: hover) {
    .remove {
      opacity: 0;
    }

    li:is(:hover, :focus-within) .remove {
      opacity: 1;
    }
  }

  .drop {
    position: fixed;
    inset: 12px;
    display: grid;
    place-items: center;
    border: 2px dashed var(--accent);
    border-radius: 12px;
    background: color-mix(in srgb, var(--surface) 88%, transparent);
    color: var(--accent);
    font-size: 20px;
    font-weight: 600;
    pointer-events: none;
  }
</style>
