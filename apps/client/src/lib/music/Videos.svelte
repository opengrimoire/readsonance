<script lang="ts">
  import ChevronRight from "@lucide/svelte/icons/chevron-right";

  import type { Backend, NewVideo, TrackNames, VideoEntry } from "../backend/types.ts";
  import { t } from "../i18n/index.svelte.ts";
  import Button from "../ui/Button.svelte";
  import AddVideos from "./AddVideos.svelte";
  import QuickTags from "./QuickTags.svelte";

  interface Props {
    backend: Backend;
    /** The videos of the person, the newest first. */
    videos: readonly VideoEntry[];
    /** Opens every tag of a video. */
    onedit: (video: VideoEntry) => void;
    onfail: (reason: unknown) => void;
  }

  const { backend, videos, onedit, onfail }: Props = $props();

  /** A longer list shows only this many, until the person asks for all. */
  const FIRST = 8;

  /** The video with its details open. */
  let opened = $state<string | null>(null);
  let showsAll = $state(false);
  /** The videos without enough tags when the person asked for them. They stay while they get some. */
  let untagged = $state.raw<ReadonlySet<string> | null>(null);

  const known = $derived(new Set(videos.map(({ video }) => video)));
  const missing = $derived(videos.filter((video) => video.needs_tags));
  const wanted = $derived(untagged ? videos.filter(({ video }) => untagged?.has(video)) : videos);
  const shown = $derived(showsAll ? wanted : wanted.slice(0, FIRST));

  async function add(news: readonly NewVideo[]): Promise<boolean> {
    try {
      await backend.addVideos(news);
    } catch (reason) {
      onfail(reason);
      return false;
    }
    untagged = null;
    opened = news[0]?.video ?? null;
    return true;
  }

  function rename(entry: VideoEntry, input: HTMLInputElement): void {
    const title = input.value.trim();
    if (title === "") input.value = entry.title;
    else if (title !== entry.title) backend.renameVideo(entry.video, title).catch(onfail);
  }

  function setTwin(entry: VideoEntry, twin: string | null): void {
    backend.setTwin(entry.video, twin).catch(onfail);
  }

  function nameOf(track: TrackNames): string {
    return [track.title, track.album ?? track.artist].filter((name) => name !== null).join(", ");
  }

  /** What stops a video from playing on its own. */
  function markOf(entry: VideoEntry): string | null {
    if (entry.blocked) return t("tracks.blocked");
    if (entry.needs_tags) return t("videos.untagged");
    if (entry.vocals === "lyrics") return t("tracks.lyrics");
    return entry.vocals === "speech" ? t("tracks.speech") : null;
  }
</script>

<section>
  <h2>{t("videos.title")}</h2>
  <AddVideos {known} onadd={add} />

  {#if untagged || missing.length > 0}
    <label class="filter">
      <input
        type="checkbox"
        checked={untagged !== null}
        onchange={(event) => {
          const isOn = event.currentTarget.checked;
          untagged = isOn ? new Set(missing.map(({ video }) => video)) : null;
        }}
      />
      {t("videos.onlyUntagged", { count: missing.length })}
    </label>
  {/if}

  <ul>
    {#each shown as entry (entry.video)}
      {const isOpen = $derived(opened === entry.video)}
      {const mark = $derived(markOf(entry))}
      <li>
        <button
          type="button"
          class="row"
          aria-expanded={isOpen}
          onclick={() => {
            opened = isOpen ? null : entry.video;
          }}
        >
          <span class={["arrow", { open: isOpen }]}><ChevronRight size={18} /></span>
          <span class={["name", { off: mark !== null }]}>{entry.title}</span>
          {#if mark}<span class="soft">{mark}</span>{/if}
        </button>
        {#if entry.offer}
          {const offer = $derived(entry.offer)}
          <div class="offer">
            <p>{t("videos.same", { name: nameOf(offer) })}</p>
            <Button
              onclick={() => {
                setTwin(entry, offer.id);
              }}
            >
              {t("action.yes")}
            </Button>
            <Button
              onclick={() => {
                setTwin(entry, null);
              }}
            >
              {t("action.no")}
            </Button>
          </div>
        {/if}
        {#if isOpen}
          <div class="details">
            <input
              type="text"
              aria-label={t("videos.name")}
              maxlength="200"
              autocomplete="off"
              value={entry.title}
              onchange={(event) => {
                rename(entry, event.currentTarget);
              }}
            />
            {#if entry.twin}
              <div class="offer">
                <p>{t("videos.twin", { name: nameOf(entry.twin) })}</p>
                <Button
                  onclick={() => {
                    setTwin(entry, null);
                  }}
                >
                  {t("videos.separate")}
                </Button>
              </div>
            {/if}
            {#key entry.track}
              <QuickTags {backend} track={entry.track} {onfail} />
            {/key}
            <div class="actions">
              <Button
                onclick={() => {
                  onedit(entry);
                }}
              >
                {t("videos.allTags")}
              </Button>
              <Button
                kind="danger"
                onclick={() => {
                  backend.removeVideo(entry.video).catch(onfail);
                }}
              >
                {t("action.remove")}
              </Button>
            </div>
          </div>
        {/if}
      </li>
    {/each}
  </ul>
  {#if wanted.length > shown.length}
    <button
      type="button"
      class="link"
      onclick={() => {
        showsAll = true;
      }}
    >
      {t("videos.showAll", { count: wanted.length })}
    </button>
  {/if}
</section>

<style>
  section {
    margin: 16px 0;
    padding: 14px 16px 8px;
    border: 1px solid var(--line);
    border-radius: 12px;
    background: var(--surface-raised);
  }

  h2 {
    margin: 0 0 12px;
    font-size: 16px;
  }

  p {
    flex: 1 1 200px;
    margin: 0;
    font-size: 14px;
    overflow-wrap: anywhere;
  }

  ul {
    margin: 8px 0 0;
    padding: 0;
    list-style: none;
  }

  li + li {
    border-top: 1px solid var(--line);
  }

  .filter {
    display: flex;
    align-items: center;
    gap: 8px;
    width: fit-content;
    min-height: var(--control);
    margin-top: 8px;
    font-size: 14px;
    font-variant-numeric: tabular-nums;
    cursor: pointer;
  }

  .filter input {
    width: 18px;
    height: 18px;
    margin: 0;
    accent-color: var(--accent);
  }

  .row {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    min-height: 44px;
    padding: 6px 4px 6px 0;
    border: 0;
    border-radius: var(--radius);
    background: none;
    text-align: left;
  }

  .row:hover {
    background: var(--surface-sunken);
  }

  .name {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .off,
  .soft,
  .arrow {
    color: var(--text-soft);
  }

  .soft {
    flex: none;
    font-size: 13px;
  }

  .arrow {
    display: grid;
  }

  .arrow.open {
    transform: rotate(90deg);
  }

  .offer,
  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }

  .offer {
    padding: 0 0 12px 26px;
  }

  .details {
    display: grid;
    gap: 16px;
    padding: 4px 0 20px 26px;
  }

  .details .offer {
    padding: 0;
  }

  .details > input {
    width: 100%;
    min-height: var(--control);
    padding: 0 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--surface);
  }

  .actions {
    justify-content: space-between;
  }

  .link {
    padding: 10px 0;
    border: 0;
    background: none;
    color: var(--accent);
    font-size: 14px;
  }
</style>
