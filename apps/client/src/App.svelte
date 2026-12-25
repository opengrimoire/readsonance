<script lang="ts">
  import type { Backend, BookEntry } from "./lib/backend/types.ts";
  import { t } from "./lib/i18n/index.svelte.ts";
  import Devices from "./lib/devices/Devices.svelte";
  import { DevicesView } from "./lib/devices.svelte.ts";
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
  /** The page in front of the book or the library. Back returns to what is behind. */
  let front = $state<"music" | "devices" | null>(null);

  /** Opens the file that the person chose in the system. */
  async function openGiven(): Promise<void> {
    const file = await backend.openedWith();
    if (!file) return;
    if (file.error) notices.explainFiles([file]);
    const books = await backend.listBooks();
    const book = books.find(({ id }) => id === file.book);
    if (!book) return;
    reading = book;
    front = null;
  }

  function explain(reason: unknown): void {
    notices.explain(reason);
  }

  // svelte-ignore state_referenced_locally
  const devices = new DevicesView(backend, explain);
  $effect(() => devices.follow());

  $effect(() => {
    preferences.load().then(openGiven).catch(explain);
  });

  $effect(() => {
    const changes = [
      backend.onVideoAdded(() => {
        if (front !== "music") notices.add(t("videos.fromBrowser"));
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

{#if front === "music"}
  <MusicLibrary
    {backend}
    {notices}
    onclose={() => {
      front = null;
    }}
  />
{:else if front === "devices"}
  <Devices
    {backend}
    {devices}
    {notices}
    onclose={() => {
      front = null;
    }}
  />
{:else if reading}
  {#key reading.id}
    <Reader
      {backend}
      {preferences}
      {devices}
      {notices}
      book={reading}
      onclose={() => {
        reading = null;
      }}
      onmusic={() => {
        front = "music";
      }}
    />
  {/key}
{:else}
  <Library
    {backend}
    {devices}
    {notices}
    onopen={(book) => {
      reading = book;
    }}
    onmusic={() => {
      front = "music";
    }}
    ondevices={() => {
      front = "devices";
    }}
  />
{/if}

<NoticeList {notices} />
