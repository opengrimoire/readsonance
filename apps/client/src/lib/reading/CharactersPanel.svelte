<script lang="ts">
  import ChevronDown from "@lucide/svelte/icons/chevron-down";
  import Pause from "@lucide/svelte/icons/pause";
  import Play from "@lucide/svelte/icons/play";
  import { tick } from "svelte";
  import { SvelteMap } from "svelte/reactivity";

  import type { BookCharacter, CharacterTrack } from "../backend/characters.ts";
  import type { BookMusic } from "../backend/player.ts";
  import type { Backend } from "../backend/types.ts";
  import { CharactersView } from "../characters.svelte.ts";
  import { t } from "../i18n/index.svelte.ts";
  import type { PlayerView } from "../player.svelte.ts";
  import type { Locator } from "../reader/locator.ts";
  import { isSamePlace } from "../reader/progress.ts";
  import Button from "../ui/Button.svelte";
  import IconButton from "../ui/IconButton.svelte";
  import TrackSearch from "./TrackSearch.svelte";
  import type { FoundTrack } from "./TrackSearch.svelte";

  interface Props {
    backend: Backend;
    /** The ID of the open book. */
    book: string;
    player: PlayerView;
    /** The music of the open book, or `null` before the player knows the book. */
    music: BookMusic | null;
    /** Where the person reads. */
    place: Locator | null;
    onfail: (reason: unknown) => void;
  }

  const { backend, book, player, music, place, onfail }: Props = $props();

  /** Most people care only for the first ones, and a book can name very many. */
  const FIRST = 8;

  /** What an empty panel says. */
  const SEARCH_TEXTS = {
    running: "characters.searching",
    done: "characters.none",
    failed: "characters.failed",
  } as const;

  // The panel is only for one book.
  // svelte-ignore state_referenced_locally
  const view = new CharactersView(backend, book, onfail);
  $effect(() => () => {
    view.close();
  });

  /** Everything that can change what the panel shows. */
  const version = $derived(
    JSON.stringify([music?.revision, music?.scene?.start, place, player.track?.play]),
  );
  $effect(() => {
    if (version) view.refresh();
  });

  let showsAll = $state(false);
  /** The character with the open details. */
  let open = $state.raw<Locator | null>(null);
  /** The part of the details that is open. */
  let part = $state<"tracks" | "join" | null>(null);
  /** Every track that a search found, with what a theme needs to know about it. */
  const found = new SvelteMap<string, CharacterTrack>();
  let list = $state<HTMLElement | null>(null);

  const characters = $derived(view.list ?? []);
  const shown = $derived(
    showsAll || characters.length <= FIRST + 1 ? characters : characters.slice(0, FIRST),
  );

  function isOpen(character: BookCharacter): boolean {
    return open !== null && isSamePlace(open, character.place);
  }

  function show(character: BookCharacter): void {
    open = isOpen(character) ? null : character.place;
    part = null;
  }

  function choosePart(next: "tracks" | "join"): void {
    part = part === next ? null : next;
  }

  /** What the row of a character says about their theme. */
  function themeOf({ theme, tracks }: BookCharacter): string | null {
    if (theme === "off") return t("characters.off");
    const names = tracks.map((track) => track.names?.album ?? track.names?.title);
    return names.find((name) => name !== undefined) ?? null;
  }

  function titleOf({ names }: CharacterTrack): string {
    return names?.title ?? t("player.keptUnknown");
  }

  function sideOf({ version: side }: CharacterTrack): string | null {
    return side && t(`characters.version.${side}`);
  }

  /** What the picker says about a track. */
  function aboutOf(track: CharacterTrack): readonly (string | null)[] {
    const { artist = null, album = null } = track.names ?? {};
    return [artist, album, sideOf(track), unavailable(track)];
  }

  /** Says when a known track cannot play. An unknown one says it with its title. */
  function unavailable({ names, can_play: canPlay }: CharacterTrack): string | null {
    return names === null || canPlay ? null : t("characters.unavailable");
  }

  async function search(character: Locator, query: string): Promise<readonly FoundTrack[]> {
    const tracks = await backend.characterTracks(book, character, query);
    return tracks.map((track) => {
      found.set(track.id, track);
      return { id: track.id, title: titleOf(track), about: aboutOf(track) };
    });
  }

  function toggle(character: BookCharacter, id: string): void {
    const track = found.get(id);
    if (track) view.toggle(character.place, track);
  }

  /** The pressed button goes away, so the row of its character gets the focus. */
  let awaitsFocus = $state(false);
  $effect(() => {
    // After a join, the row can come only with the next list.
    if (!awaitsFocus || shown.length === 0) return;
    const row = list?.querySelector<HTMLElement>(".row[aria-expanded=true]");
    if (!row) return;
    row.focus();
    awaitsFocus = false;
  });

  async function showAll(): Promise<void> {
    showsAll = true;
    await tick();
    list?.querySelectorAll<HTMLElement>(".row").item(FIRST).focus();
  }

  function join(character: BookCharacter, other: BookCharacter): void {
    open = view.join(character.place, other.place);
    part = null;
    awaitsFocus = true;
  }
</script>

{#snippet track(one: CharacterTrack)}
  {const isNow = $derived(player.track?.track === one.id)}
  {const sounds = $derived(isNow && player.player.status.state !== "paused")}
  {const title = $derived(titleOf(one))}
  {const about = $derived([sideOf(one), unavailable(one)])}
  <li>
    <span class="names">
      {title}
      <small>{about.filter((text) => text !== null).join(" · ")}</small>
    </span>
    <IconButton
      icon={sounds ? Pause : Play}
      label={sounds
        ? t("player.pause")
        : isNow
          ? t("player.resume")
          : t("characters.listen", { title })}
      disabled={!isNow && !one.can_play}
      onclick={() => {
        if (sounds) player.control({ action: "pause" });
        else if (isNow) player.control({ action: "resume" });
        else player.control({ action: "listen", value: one.id });
      }}
    />
  </li>
{/snippet}

{#snippet details(character: BookCharacter)}
  <div class="details">
    {#if character.more_names.length > 0}
      <p class="soft">{t("characters.also", { names: character.more_names.join(", ") })}</p>
    {/if}
    {#if character.tracks.length > 0}
      <ul>
        {#each character.tracks as one (one.id)}{@render track(one)}{/each}
      </ul>
    {/if}
    <div class="buttons">
      <Button
        expanded={part === "tracks"}
        onclick={() => {
          choosePart("tracks");
        }}
      >
        {t("characters.choose")}
      </Button>
      {#if character.theme !== "automatic"}
        <Button
          onclick={() => {
            view.release(character.place);
            awaitsFocus = true;
          }}
        >
          {t("scenes.automatic")}
        </Button>
      {/if}
      {#if character.theme !== "off"}
        <Button
          onclick={() => {
            view.turnOff(character.place);
            awaitsFocus = true;
          }}
        >
          {t("characters.turnOff")}
        </Button>
      {/if}
      {#if characters.length > 1}
        <Button
          expanded={part === "join"}
          onclick={() => {
            choosePart("join");
          }}
        >
          {t("characters.join")}
        </Button>
      {/if}
      {#if character.is_joined}
        <Button
          onclick={() => {
            view.separate(character.place);
            awaitsFocus = true;
          }}
        >
          {t("characters.separate")}
        </Button>
      {/if}
    </div>
    {#if part === "tracks"}
      <TrackSearch
        search={(query) => search(character.place, query)}
        chosen={character.tracks.map(({ id }) => id)}
        onchoose={(id) => {
          toggle(character, id);
        }}
        {onfail}
      />
    {:else if part === "join"}
      <ul class="others" aria-label={t("characters.join")}>
        {#each characters.filter((other) => other !== character) as other (JSON.stringify(other.place))}
          <li>
            <button
              type="button"
              onclick={() => {
                join(character, other);
              }}
            >
              {other.name}
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  </div>
{/snippet}

<div class="panel" bind:this={list}>
  {#if view.search && (view.search !== "done" || characters.length === 0)}
    <p class="none">{t(SEARCH_TEXTS[view.search])}</p>
  {/if}
  {#each shown as character (JSON.stringify(character.place))}
    {const theme = $derived(themeOf(character))}
    <section aria-label={character.name}>
      <button
        type="button"
        class="row"
        aria-expanded={isOpen(character)}
        onclick={() => {
          show(character);
        }}
      >
        <span class="names">
          <strong>{character.name}</strong>
          {#if theme !== null}<small>{theme}</small>{/if}
        </span>
        <ChevronDown size={18} />
      </button>
      {#if isOpen(character)}{@render details(character)}{/if}
    </section>
  {/each}
  {#if shown.length < characters.length}
    <button
      type="button"
      class="link"
      onclick={() => {
        showAll().catch(onfail);
      }}
    >
      {t("characters.all", { count: characters.length })}
    </button>
  {/if}
</div>

<style>
  .panel {
    display: grid;
    padding: 0 20px 16px;
  }

  section {
    min-width: 0;
    border-bottom: 1px solid var(--line);
  }

  section:last-child {
    border-bottom: 0;
  }

  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    width: 100%;
    min-height: 52px;
    padding: 8px 0;
    border: 0;
    background: none;
    text-align: left;
  }

  .row > :global(svg) {
    flex: none;
    color: var(--text-soft);
  }

  .row[aria-expanded="true"] > :global(svg) {
    transform: rotate(180deg);
  }

  .names {
    min-width: 0;
    overflow-wrap: anywhere;
  }

  strong {
    display: block;
    font-weight: 600;
  }

  small {
    display: block;
    color: var(--text-soft);
    font-size: 13px;
  }

  .details {
    display: grid;
    gap: 12px;
    padding-bottom: 16px;
  }

  p {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .soft {
    color: var(--text-soft);
    font-size: 13px;
  }

  .none {
    padding: 4px 0;
    font-size: 14px;
  }

  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    font-size: 14px;
  }

  .details > ul:not(.others) {
    /* The icons end where the arrow ends. */
    margin-right: -10px;
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .others {
    max-height: 240px;
    padding: 4px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    overflow-y: auto;
  }

  .others button {
    width: 100%;
    padding: 7px 8px;
    border: 0;
    border-radius: 6px;
    background: none;
    font-size: 14px;
    text-align: left;
    overflow-wrap: anywhere;
  }

  .others button:hover {
    background: var(--surface-sunken);
  }

  .link {
    justify-self: start;
    min-height: var(--control);
    padding: 0;
    border: 0;
    background: none;
    color: var(--accent);
    font-size: 14px;
  }
</style>
