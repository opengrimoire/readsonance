<script lang="ts">
  import type { Backend, BookEntry } from "./lib/backend/types.ts";
  import ConversionLine from "./lib/converting/ConversionLine.svelte";
  import { Conversions } from "./lib/converting/conversions.svelte.ts";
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
  let reader = $state.raw<{ goBackInside(): boolean } | null>(null);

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

  /** Leaves what is in front, as the back button of a phone does everywhere. */
  async function goBack(): Promise<void> {
    const dialog = [...document.querySelectorAll<HTMLDialogElement>("dialog[open]")].at(-1);
    if (dialog) dialog.close();
    else if (front) front = null;
    else if (reader?.goBackInside()) return;
    else if (reading) reading = null;
    else await backend.phone?.leave();
  }

  // svelte-ignore state_referenced_locally
  const devices = new DevicesView(backend, explain);
  $effect(() => devices.follow());

  // svelte-ignore state_referenced_locally
  const conversions = new Conversions(backend, explain);
  $effect(() => conversions.follow());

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
      backend.phone?.onBack(() => {
        goBack().catch(explain);
      }),
    ];
    return () => {
      for (const change of changes) {
        change?.then((stop) => {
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
      bind:this={reader}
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

<div class="corner">
  <NoticeList {notices} />
  <ConversionLine {conversions} />
</div>

<style>
  .corner {
    position: fixed;
    z-index: 10;
    right: 16px;
    bottom: 16px;
    display: grid;
    gap: 8px;
    width: min(400px, calc(100vw - 32px));
    pointer-events: none;
  }

  .corner > :global(*) {
    pointer-events: auto;
  }
</style>
