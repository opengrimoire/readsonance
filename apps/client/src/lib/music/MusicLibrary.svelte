<script lang="ts">
  import ArrowLeft from "@lucide/svelte/icons/arrow-left";
  import ChevronRight from "@lucide/svelte/icons/chevron-right";
  import FolderPlus from "@lucide/svelte/icons/folder-plus";
  import Refresh from "@lucide/svelte/icons/refresh-cw";
  import Tags from "@lucide/svelte/icons/sliders-horizontal";
  import X from "@lucide/svelte/icons/x";
  import { SvelteSet } from "svelte/reactivity";

  import { AnalysisView } from "../analysis.svelte.ts";
  import type {
    Backend,
    MusicFolder,
    MusicOverview,
    ScanStatus,
    TrackEntry,
    TrackNames,
    VideoEntry,
  } from "../backend/types.ts";
  import { t } from "../i18n/index.svelte.ts";
  import { Latest } from "../latest.ts";
  import type { Notices } from "../notices.svelte.ts";
  import AnalysisState from "../ui/AnalysisState.svelte";
  import Button from "../ui/Button.svelte";
  import Confirm from "../ui/Confirm.svelte";
  import IconButton from "../ui/IconButton.svelte";
  import { YoutubeView } from "../youtube.svelte.ts";
  import type { Album } from "./albums.ts";
  import { albumsOf, findTracks } from "./albums.ts";
  import TagEditor from "./TagEditor.svelte";
  import Videos from "./Videos.svelte";
  import YoutubeSetup from "./YoutubeSetup.svelte";

  interface Props {
    backend: Backend;
    notices: Notices;
    onclose: () => void;
  }

  const { backend, notices, onclose }: Props = $props();

  /** The tracks whose tags are open. */
  interface Editing {
    readonly name: string;
    readonly tracks: readonly string[];
    readonly artists: readonly string[];
  }

  /** The search opens the albums of its results up to this number of tracks. */
  const MOST_OPEN = 200;

  let overview = $state.raw<MusicOverview | null>(null);
  let tracks = $state.raw<readonly TrackEntry[]>([]);
  let videos = $state.raw<readonly VideoEntry[]>([]);
  let blocked = $state.raw<readonly TrackNames[]>([]);
  let scan = $state.raw<ScanStatus>({ state: "idle" });
  let query = $state("");
  let toRemove = $state.raw<MusicFolder | null>(null);
  let editing = $state.raw<Editing | null>(null);
  /** The albums that the person opened. */
  const opened = new SvelteSet<string | null>();

  const found = $derived(findTracks(tracks, query));
  const albums = $derived(albumsOf(found));
  const isSearching = $derived(query.trim() !== "" && found.length <= MOST_OPEN);

  function explain(reason: unknown): void {
    notices.explain(reason);
  }

  // The backend is the same one while the app runs.
  // svelte-ignore state_referenced_locally
  const analysis = new AnalysisView(backend, "music", explain);
  $effect(() => analysis.follow());

  // svelte-ignore state_referenced_locally
  const youtube = new YoutubeView(backend, explain);
  $effect(() => youtube.follow());

  // A scan changes the tracks many times, and a large list takes a moment.
  const refresh = new Latest<object>(async () => {
    [overview, tracks, videos, blocked] = await Promise.all([
      backend.musicOverview(),
      backend.listTracks(),
      backend.listVideos(),
      backend.listBlocked(),
    ]);
  }, explain);

  $effect(() => {
    let isOpen = true;
    const changes = [
      backend.onTracksChanged(() => {
        refresh.set({});
      }),
      backend.onScanChanged((status) => {
        scan = status;
        // The files that failed do not change the tracks.
        if (status.state === "idle") refresh.set({});
      }),
    ];
    refresh.set({});
    backend.scanStatus().then((status) => {
      if (isOpen) scan = status;
    }, explain);
    return () => {
      isOpen = false;
      for (const change of changes) {
        change.then((stop) => {
          stop();
        }, explain);
      }
    };
  });

  async function addFolder(): Promise<void> {
    if (await backend.chooseMusicFolder()) refresh.set({});
  }

  async function removeFolder(): Promise<void> {
    const folder = toRemove;
    toRemove = null;
    if (!folder) return;
    await backend.removeMusicFolder(folder.id);
    refresh.set({});
  }

  function edit(name: string, all: readonly TrackEntry[]): void {
    const artists = [...new Set(all.flatMap((track) => track.artist ?? []))];
    editing = { name, tracks: all.map((track) => track.id), artists };
  }

  function nameOf(album: Album): string {
    return album.name ?? t("tracks.noAlbum");
  }

  /** Why a track does not play on its own. */
  function markOf(track: TrackEntry): string | null {
    if (track.blocked) return t("tracks.blocked");
    if (track.vocals === "lyrics") return t("tracks.lyrics");
    return track.vocals === "speech" ? t("tracks.speech") : null;
  }
</script>

{#snippet online()}
  {#if backend.phone}
    <section class="youtube">
      <h2>YouTube</h2>
      <p class="soft">{t("youtube.phone")}</p>
    </section>
  {:else}
    <YoutubeSetup {youtube} onfail={explain} />
  {/if}
  <!-- Another device can add videos that this one cannot play. -->
  {#if youtube.overview || videos.length > 0}
    <Videos
      {backend}
      {videos}
      onedit={(video) => {
        editing = { name: video.title, tracks: [video.track], artists: [] };
      }}
      onfail={explain}
    />
  {/if}
  {#if blocked.length > 0}
    <details>
      <summary>{t("tracks.blockedList", { count: blocked.length })}</summary>
      <ul>
        {#each blocked as track (track.id)}
          <li>
            <span>
              {[track.title, track.artist].filter((name) => name !== null).join(", ")}
            </span>
            <button
              type="button"
              class="link"
              aria-label={`${t("tracks.unblock")}: ${track.title}`}
              onclick={() => {
                backend
                  .correctTracks([track.id], [{ field: "blocked", value: false }])
                  .catch(explain);
              }}
            >
              {t("tracks.unblock")}
            </button>
          </li>
        {/each}
      </ul>
    </details>
  {/if}
{/snippet}

<main>
  <header>
    <IconButton icon={ArrowLeft} label={t("action.back")} onclick={onclose} />
    <h1>{t("music.title")}</h1>
    {#if overview && overview.folders.length > 0}
      <Button
        onclick={() => {
          addFolder().catch(explain);
        }}
      >
        <FolderPlus size={18} />{t("tracks.add")}
      </Button>
    {/if}
  </header>

  {#if overview?.folders.length === 0}
    <section class="empty">
      <p>{t("tracks.empty")}</p>
      <Button
        kind="main"
        onclick={() => {
          addFolder().catch(explain);
        }}
      >
        {t("tracks.add")}
      </Button>
    </section>
    {@render online()}
  {:else if overview}
    <ul class="folders">
      {#each overview.folders as folder (folder.id)}
        <li>
          <span>{folder.path}</span>
          <IconButton
            icon={X}
            label={`${t("action.remove")}: ${folder.path}`}
            onclick={() => {
              toRemove = folder;
            }}
          />
        </li>
      {/each}
    </ul>

    <div class="state" role="status">
      {#if scan.state === "scanning"}
        {scan.total === 0
          ? t("tracks.looking")
          : t("tracks.scanning", { done: scan.done, total: scan.total })}
      {:else}
        {scan.state === "failed" ? t("tracks.scanFailed") : ""}
        <button
          type="button"
          class="link"
          onclick={() => {
            backend.scanMusic().catch(explain);
          }}
        >
          <Refresh size={14} />{t("tracks.refresh")}
        </button>
      {/if}
    </div>

    {@render online()}

    {#if !["idle", "complete"].includes(analysis.status.state)}
      <section class="analysis"><AnalysisState subject="music" {analysis} /></section>
    {/if}

    {#if overview.failed.length > 0}
      <details>
        <summary>{t("tracks.failed", { count: overview.failed.length })}</summary>
        <ul>
          {#each overview.failed as file (file.path)}
            <li>
              <span>{file.path}</span>
              <span class="soft">{t(`tracks.failed.${file.problem}`)}</span>
            </li>
          {/each}
        </ul>
      </details>
    {/if}

    {#if tracks.length > 0}
      <input
        type="search"
        placeholder={t("tracks.search")}
        aria-label={t("tracks.search")}
        maxlength="100"
        bind:value={query}
      />
      {#if found.length === 0}
        <p class="soft">{t("tracks.noResults")}</p>
      {/if}
      <ul class="albums">
        {#each albums as album (album.name)}
          {const isOpen = $derived(isSearching || opened.has(album.name))}
          <li>
            <div class="album">
              <button
                type="button"
                aria-expanded={isOpen}
                onclick={() => {
                  if (!opened.delete(album.name)) opened.add(album.name);
                }}
              >
                <span class={["arrow", { open: isOpen }]}><ChevronRight size={18} /></span>
                <span class="name">{nameOf(album)}</span>
                <span class="soft">{album.tracks.length}</span>
              </button>
              {#if album.name !== null}
                <IconButton
                  icon={Tags}
                  label={t("tracks.editAlbum", { name: album.name })}
                  onclick={() => {
                    // A search shows a part of the album, and the change is about all of it.
                    const all = tracks.filter((track) => track.album === album.name);
                    edit(nameOf(album), all);
                  }}
                />
              {/if}
            </div>
            {#if isOpen}
              <ol>
                {#each album.tracks as track (track.id)}
                  {const mark = $derived(markOf(track))}
                  <li>
                    <button
                      type="button"
                      onclick={() => {
                        edit(track.title, [track]);
                      }}
                    >
                      <span class="number">{track.number ?? ""}</span>
                      <span class={["name", { off: mark !== null }]}>{track.title}</span>
                      {#if mark}<span class="soft">{mark}</span>{/if}
                    </button>
                  </li>
                {/each}
              </ol>
            {/if}
          </li>
        {/each}
      </ul>
    {/if}
  {/if}
</main>

{#if toRemove}
  <Confirm
    title={t("tracks.removeTitle")}
    text={t("tracks.removeText", { path: toRemove.path })}
    action={t("action.remove")}
    onclose={() => {
      toRemove = null;
    }}
    onconfirm={() => {
      removeFolder().catch(explain);
    }}
  />
{/if}

{#if editing}
  <TagEditor
    {backend}
    name={editing.name}
    tracks={editing.tracks}
    artists={editing.artists}
    onclose={() => {
      editing = null;
    }}
    onfail={explain}
  />
{/if}

<style>
  main {
    height: 100%;
    overflow-y: auto;
    padding: 0 max(16px, (100% - 760px) / 2) 48px;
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

  ul,
  ol {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .soft {
    color: var(--text-soft);
    font-size: 13px;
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

  .folders li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding-left: 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--surface-raised);
  }

  .folders li + li {
    margin-top: 8px;
  }

  .folders span,
  details span {
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .state {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 12px;
    min-height: 40px;
    color: var(--text-soft);
    font-size: 13px;
    font-variant-numeric: tabular-nums;
  }

  .link {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 6px 0;
    border: 0;
    background: none;
    color: var(--accent);
  }

  .analysis,
  .youtube {
    margin-bottom: 16px;
    padding: 16px;
    border-radius: 12px;
    background: var(--surface-raised);
    border: 1px solid var(--line);
  }

  .youtube h2 {
    margin: 0 0 4px;
    font-size: 16px;
  }

  .youtube p {
    margin: 0;
  }

  details {
    margin-bottom: 16px;
    font-size: 14px;
  }

  summary {
    width: fit-content;
    cursor: pointer;
  }

  details li {
    display: flex;
    justify-content: space-between;
    gap: 16px;
    padding: 6px 0;
  }

  details .soft {
    flex: none;
    max-width: 40%;
  }

  input {
    width: 100%;
    min-height: var(--control);
    margin-bottom: 12px;
    padding: 0 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--surface-raised);
  }

  .albums > li {
    border-bottom: 1px solid var(--line);
    /* The browser does not lay out the albums that are far from the screen. */
    content-visibility: auto;
    contain-intrinsic-height: auto 49px;
  }

  .album {
    display: flex;
    align-items: center;
  }

  .album > button,
  ol button {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 8px;
    width: 100%;
    min-width: 0;
    min-height: 48px;
    padding: 6px 8px 6px 4px;
    border: 0;
    border-radius: var(--radius);
    background: none;
    text-align: left;
  }

  .album > button:hover,
  ol button:hover {
    background: var(--surface-sunken);
  }

  .album .name {
    font-weight: 600;
  }

  .name {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .off {
    color: var(--text-soft);
  }

  .arrow {
    display: grid;
    color: var(--text-soft);
  }

  .arrow.open {
    transform: rotate(90deg);
  }

  ol {
    padding-bottom: 8px;
  }

  ol button {
    min-height: 40px;
  }

  .number {
    width: 30px;
    color: var(--text-soft);
    font-size: 13px;
    font-variant-numeric: tabular-nums;
    text-align: right;
  }
</style>
