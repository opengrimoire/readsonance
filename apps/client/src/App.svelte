<script lang="ts">
  import type { Backend, BookEntry } from "./lib/backend/types.ts";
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

  /** Opens the file that the person chose in the system. */
  async function openGiven(): Promise<void> {
    const file = await backend.openedWith();
    if (!file) return;
    if (file.error) notices.explainFiles([file]);
    const books = await backend.listBooks();
    const book = books.find(({ id }) => id === file.book);
    if (!book) return;
    reading = book;
    showsMusic = false;
  }

  function explain(reason: unknown): void {
    notices.explain(reason);
  }

  $effect(() => {
    preferences.load().then(openGiven).catch(explain);
  });

  $effect(() => {
    const changes = [
      backend.onVideoAdded(() => {
        if (!showsMusic) notices.add(t("videos.fromBrowser"));
      }),
      backend.onBookOpened(() => {
        openGiven().catch(explain);
      }),
    ];
    return () => {
      for (const change of changes) {
        change.then((stop) => {
          stop();
        }, explain);
      }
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
  {#key reading.id}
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
  {/key}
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
