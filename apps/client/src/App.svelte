<script lang="ts">
  import type { AddedFile, Backend, BookEntry } from "./lib/backend/types.ts";
  import { t } from "./lib/i18n/index.svelte.ts";
  import Library from "./lib/library/Library.svelte";
  import MusicLibrary from "./lib/music/MusicLibrary.svelte";
  import { Notices } from "./lib/notices.svelte.ts";
  import { Preferences } from "./lib/preferences.svelte.ts";
  import Reader from "./lib/reading/Reader.svelte";
  import NoticeList from "./lib/ui/NoticeList.svelte";

  const { backend }: { backend: Backend } = $props();

  // The backend is the same one while the app runs.
  // svelte-ignore state_referenced_locally
  const preferences = new Preferences(backend);
  const notices = new Notices();

  /** The book that is open, or `null` for the library. */
  let reading = $state.raw<BookEntry | null>(null);
  /** The page with the music goes in front of the book, and back returns to the book. */
  let showsMusic = $state(false);

  async function openFile(file: AddedFile | null): Promise<void> {
    if (!file) return;
    if (file.error) notices.explainFiles([file]);
    const books = await backend.listBooks();
    reading = books.find((book) => book.id === file.book) ?? null;
  }

  async function start(): Promise<void> {
    await preferences.load();
    await openFile(await backend.openedWith());
  }

  $effect(() => {
    start().catch((reason: unknown) => {
      notices.explain(reason);
    });
  });

  $effect(() => {
    const changes = backend.onVideoAdded(() => {
      if (!showsMusic) notices.add(t("videos.fromBrowser"));
    });
    const fail = (reason: unknown): void => {
      notices.explain(reason);
    };
    return () => {
      changes.then((stop) => {
        stop();
      }, fail);
    };
  });
</script>

{#if showsMusic}
  <MusicLibrary
    {backend}
    {notices}
    onclose={() => {
      showsMusic = false;
    }}
  />
{:else if reading}
  <Reader
    {backend}
    {preferences}
    {notices}
    book={reading}
    onclose={() => {
      reading = null;
    }}
    onmusic={() => {
      showsMusic = true;
    }}
  />
{:else}
  <Library
    {backend}
    {notices}
    onopen={(book) => {
      reading = book;
    }}
    onmusic={() => {
      showsMusic = true;
    }}
  />
{/if}

<NoticeList {notices} />
