<script lang="ts">
  import ArrowLeft from "@lucide/svelte/icons/arrow-left";
  import CaseSensitive from "@lucide/svelte/icons/a-large-small";
  import FileText from "@lucide/svelte/icons/file-text";
  import List from "@lucide/svelte/icons/table-of-contents";
  import MusicIcon from "@lucide/svelte/icons/music";
  import SearchIcon from "@lucide/svelte/icons/search";
  import Undo from "@lucide/svelte/icons/undo-2";
  import X from "@lucide/svelte/icons/x";
  import { untrack } from "svelte";

  import { AnalysisView } from "../analysis.svelte.ts";
  import type { PlaceElsewhere } from "../backend/devices.ts";
  import type { Backend, BookEntry, Found, OpenedBook } from "../backend/types.ts";
  import type { DevicesView } from "../devices.svelte.ts";
  import { formatSize, t } from "../i18n/index.svelte.ts";
  import { Latest } from "../latest.ts";
  import { explainPlace } from "../music/place.ts";
  import type { Notices } from "../notices.svelte.ts";
  import { PlayerView } from "../player.svelte.ts";
  import type { Preferences } from "../preferences.svelte.ts";
  import { pageColors } from "../preferences.svelte.ts";
  import type { Locator } from "../reader/locator.ts";
  import { chapterAt, progressAt } from "../reader/progress.ts";
  import { newSession } from "../reader/session.ts";
  import type { ReadingStyle } from "../reader/style.ts";
  import { limitNumber, NUMBERS } from "../reader/style.ts";
  import type { Place } from "../reader/view.ts";
  import { BookView } from "../reader/view.ts";
  import IconButton from "../ui/IconButton.svelte";
  import { YoutubeView } from "../youtube.svelte.ts";
  import Appearance from "./Appearance.svelte";
  import CharactersPanel from "./CharactersPanel.svelte";
  import Contents from "./Contents.svelte";
  import { isWorthAsking } from "./further.ts";
  import MusicLine from "./MusicLine.svelte";
  import MusicPanel from "./MusicPanel.svelte";
  import OriginalPage from "./OriginalPage.svelte";
  import Question from "./Question.svelte";
  import ScenesPanel from "./ScenesPanel.svelte";
  import Search from "./Search.svelte";

  interface Props {
    backend: Backend;
    preferences: Preferences;
    devices: DevicesView;
    notices: Notices;
    book: BookEntry;
    onclose: () => void;
    /** Opens the page with the music of the person. */
    onmusic: () => void;
  }

  const { backend, preferences, devices, notices, book, onclose, onmusic }: Props = $props();

  type Panel = keyof typeof PANELS;

  const PANELS = {
    contents: "reader.contents",
    search: "reader.search",
    music: "music.title",
    scenes: "scenes.title",
    characters: "characters.title",
    original: "reader.original",
    appearance: "reader.appearance",
  } as const;

  /** How many places the person can go back to. */
  const HISTORY_LIMIT = 50;

  let opened = $state.raw<OpenedBook | null>(null);
  let view = $state.raw<BookView | null>(null);
  let place = $state.raw<Place | null>(null);
  let history = $state.raw<readonly Locator[]>([]);
  let panel = $state<Panel | null>(null);
  let controls = $state(true);
  /** Where the person read last on another device. */
  let further = $state.raw<PlaceElsewhere | null>(null);

  const chapter = $derived(opened && place ? chapterAt(opened.chapters, place.start) : -1);
  const percent = $derived(
    opened && place
      ? Math.floor(progressAt(opened.sections, place.start.section, place.end) * 100)
      : null,
  );

  /** The end of what is on the screen. */
  const end = $derived(
    place ? { section: place.start.section, offset: place.end, context: 0 } : null,
  );
  const declined = $derived(devices.declined.get(book.id) ?? null);
  const asked = $derived(further && end && isWorthAsking(further, end, declined) ? further : null);

  function explain(reason: unknown): void {
    notices.explain(reason, book.title ?? "");
  }

  // The backend is the same one while the app runs.
  // svelte-ignore state_referenced_locally
  const analysis = new AnalysisView(backend, "book", explain);
  $effect(() => analysis.follow());

  // svelte-ignore state_referenced_locally
  const player = new PlayerView(backend, explain);
  $effect(() => player.follow());

  // svelte-ignore state_referenced_locally
  const youtube = new YoutubeView(backend, explain);
  $effect(() => youtube.follow());

  /** The player can still have the book from before for a moment. */
  const music = $derived(player.player.book?.id === book.id ? player.player.book : null);

  const problem = $derived(explainPlace(player.place, (id) => devices.nameOf(id)));
  /** The music that stops somewhere else says so, although the bars are hidden. */
  const showsMusic = $derived(
    controls || (player.place.state === "here" && player.place.notice !== null),
  );

  const places = new Latest<Place>(
    ({ start, end }) => backend.savePlace(book.id, start, end),
    explain,
  );

  /** One notice is enough for all the damaged parts of a book. */
  function damaged(reason: unknown): void {
    console.warn(reason);
    notices.add(t("reader.damaged", { name: book.title ?? t("library.unknownTitle") }));
  }

  function moved(next: Place): void {
    const before = place;
    place = next;
    if (next.jump && before) history = [...history, before.start].slice(-HISTORY_LIMIT);
    if (!next.jump && panel === null) controls = false;
    places.set(next);
  }

  /** Shows the pages while the element is on the screen. */
  function showPages(container: HTMLElement): () => void {
    const session = newSession();
    let isClosed = false;
    const isCurrent = (): boolean => !isClosed;
    let shown: BookView | null = null;
    const closePages = (): void => {
      shown?.close();
      shown = null;
    };
    const start = async (): Promise<void> => {
      const answer = await backend.openBook(book.id, session);
      if (!isCurrent()) return;
      opened = answer;
      further = answer.elsewhere;
      shown = await BookView.open(container, {
        backend,
        id: book.id,
        opened: answer,
        style: preferences.style,
        colors: pageColors(),
        events: { moved, tapped, pressed, damaged, failed: explain },
      });
      if (isCurrent()) view = shown;
      else closePages();
    };
    untrack(() => {
      start().catch((reason: unknown) => {
        if (!isCurrent()) {
          console.warn("The book closed before it was open.", reason);
          return;
        }
        explain(reason);
        onclose();
      });
    });
    return () => {
      isClosed = true;
      closePages();
      backend.closeBook(session).catch(explain);
    };
  }

  /** Another device can say where the person read, while the book is open here. */
  async function lookFurther(): Promise<void> {
    if (end) further = await backend.placeElsewhere(book.id, end);
  }

  $effect(() => {
    const changes = backend.onBooksChanged((books) => {
      if (books.includes(book.id)) lookFurther().catch(explain);
    });
    return () => {
      changes.then((stop) => {
        stop();
      }, explain);
    };
  });

  /** Says which part of the book a place is in. */
  function describe({ section, offset, context }: Locator): string {
    if (!opened) return "";
    const percent = Math.floor(progressAt(opened.sections, section, offset) * 100);
    const title = opened.chapters[chapterAt(opened.chapters, { section, offset, context })]?.title;
    return title
      ? t("continue.text", { chapter: title, percent })
      : t("reader.percent", { percent });
  }

  function tapped(): void {
    if (panel) show(null);
    else controls = !controls;
  }

  /**
   * Goes one step back inside of the reader.
   *
   * @returns Whether there was a panel to leave.
   */
  export function goBackInside(): boolean {
    if (!panel) return false;
    show(isInsideMusic(panel) ? "music" : null);
    return true;
  }

  /** Whether the panel opens from the one of the music. */
  function isInsideMusic(panel: Panel): boolean {
    return panel === "scenes" || panel === "characters";
  }

  function show(next: Panel | null): void {
    controls = true;
    panel = next;
    if (panel !== "search") view?.clearMark();
  }

  async function goBack(): Promise<void> {
    const last = history.at(-1);
    if (!last || !view) return;
    const rest = history.slice(0, -1);
    await view.goTo(last);
    history = rest;
  }

  async function openFound(found: Found): Promise<void> {
    await view?.goToMark(found.start, found.length);
  }

  function changeStyle(change: Partial<ReadingStyle>): void {
    preferences.change(change).catch(explain);
    view?.setStyle(preferences.style, pageColors());
  }

  function pressed(event: KeyboardEvent): void {
    // A control of a panel already used the key.
    if (event.defaultPrevented) return;
    const isTyping = event.target instanceof HTMLInputElement;
    const isCommand = event.ctrlKey || event.metaKey;
    if (event.key === "Escape") {
      if (panel) show(null);
      else controls = !controls;
    } else if (isCommand && event.key.toLowerCase() === "f") {
      show("search");
    } else if (isCommand && ["+", "=", "-"].includes(event.key)) {
      const step = event.key === "-" ? -NUMBERS.size.step : NUMBERS.size.step;
      changeStyle({ size: limitNumber("size", preferences.style.size + step) });
    } else if (event.altKey && event.key === "ArrowLeft") {
      goBack().catch(explain);
    } else if (!isCommand && !event.altKey && !isTyping && turnWith(event)) {
      // The page has turned.
    } else {
      return;
    }
    event.preventDefault();
  }

  /** Turns the page when the key is for that. */
  function turnWith(event: KeyboardEvent): boolean {
    if (!view) return false;
    const isButton = event.target instanceof HTMLButtonElement;
    switch (event.key) {
      case "ArrowLeft":
        view.turn("left");
        return true;
      case "ArrowRight":
        view.turn("right");
        return true;
      case "ArrowUp":
      case "ArrowDown":
        return view.scrollLines(event.key === "ArrowUp" ? -1 : 1);
      case "PageUp":
        view.previous().catch(explain);
        return true;
      case "PageDown":
        view.next().catch(explain);
        return true;
      case " ":
        if (isButton) return false;
        (event.shiftKey ? view.previous() : view.next()).catch(explain);
        return true;
      default:
        return false;
    }
  }
</script>

<svelte:window onkeydown={pressed} />

<div class={["reader", { controls, comparing: panel === "original" }]}>
  <header inert={!controls}>
    <IconButton icon={ArrowLeft} label={t("library.title")} onclick={onclose} />
    <h1>{book.title ?? t("library.unknownTitle")}</h1>
    <IconButton
      icon={List}
      label={t("reader.contents")}
      pressed={panel === "contents"}
      disabled={!opened || opened.chapters.length === 0}
      onclick={() => {
        show(panel === "contents" ? null : "contents");
      }}
    />
    <IconButton
      icon={SearchIcon}
      label={t("reader.search")}
      pressed={panel === "search"}
      onclick={() => {
        show(panel === "search" ? null : "search");
      }}
    />
    <IconButton
      icon={MusicIcon}
      label={t("music.title")}
      pressed={panel === "music"}
      onclick={() => {
        show(panel === "music" ? null : "music");
      }}
    />
    {#if opened?.format === "pdf"}
      <IconButton
        icon={FileText}
        label={t("reader.original")}
        pressed={panel === "original"}
        onclick={() => {
          show(panel === "original" ? null : "original");
        }}
      />
    {/if}
    <IconButton
      icon={CaseSensitive}
      label={t("reader.appearance")}
      pressed={panel === "appearance"}
      onclick={() => {
        show(panel === "appearance" ? null : "appearance");
      }}
    />
  </header>

  <main class={["pages", preferences.style.flow]} {@attach showPages}></main>

  <footer class={{ sounding: player.player.status.state !== "off" || problem !== null }}>
    {#if !showsMusic || (player.player.status.state === "off" && !problem)}
      <span class="chapter">{opened?.chapters[chapter]?.title ?? ""}</span>
    {/if}
    {#if showsMusic}
      <MusicLine
        {player}
        {problem}
        onopen={() => {
          show("music");
        }}
      />
    {/if}
    {#if history.length > 0 && controls}
      <button
        type="button"
        aria-label={t("reader.return")}
        onclick={() => {
          goBack().catch(explain);
        }}
      >
        <Undo size={16} /><span>{t("reader.return")}</span>
      </button>
    {/if}
    <span class="percent">{percent === null ? "" : t("reader.percent", { percent })}</span>
  </footer>

  {#if panel}
    <aside aria-label={t(PANELS[panel])}>
      <header>
        {#if isInsideMusic(panel)}
          <IconButton
            icon={ArrowLeft}
            label={t("action.back")}
            onclick={() => {
              show("music");
            }}
          />
        {/if}
        <h2>{t(PANELS[panel])}</h2>
        <IconButton
          icon={X}
          label={t("action.close")}
          onclick={() => {
            show(null);
          }}
        />
      </header>
      <div>
        {#if panel === "contents" && opened}
          <Contents
            chapters={opened.chapters}
            current={chapter}
            onopen={(target) => {
              view?.goTo(target.start).catch(explain);
            }}
          />
        {:else if panel === "search"}
          <Search
            search={(query) => backend.search(book.id, query)}
            onopen={(found) => {
              openFound(found).catch(explain);
            }}
            onfail={explain}
          />
        {:else if panel === "music"}
          <MusicPanel
            {backend}
            {devices}
            {player}
            {youtube}
            {analysis}
            {music}
            place={place?.start ?? null}
            onscenes={() => {
              show("scenes");
            }}
            oncharacters={() => {
              show("characters");
            }}
            {onmusic}
            onfail={explain}
          />
        {:else if panel === "scenes"}
          <ScenesPanel
            {backend}
            book={book.id}
            {player}
            {analysis}
            {music}
            onopen={(target) => {
              view?.goTo(target).catch(explain);
            }}
            onfail={explain}
          />
        {:else if panel === "characters"}
          <CharactersPanel
            {backend}
            book={book.id}
            {player}
            {music}
            place={place?.start ?? null}
            onfail={explain}
          />
        {:else if panel === "original"}
          <OriginalPage
            {backend}
            book={book.id}
            {place}
            find={() => view?.originalPage() ?? Promise.resolve(null)}
            onfail={explain}
          />
        {:else}
          <Appearance style={preferences.style} onchange={changeStyle} />
        {/if}
      </div>
    </aside>
  {:else if controls && asked}
    <Question
      title={t("continue.title", { name: asked.device ?? t("devices.unknown") })}
      text={describe(asked.place)}
      no={t("continue.no")}
      yes={t("continue.yes")}
      onno={() => {
        devices.declined.set(book.id, asked.place);
      }}
      onyes={() => {
        view?.goTo(asked.place).catch(explain);
      }}
    />
  {:else if controls && analysis.status.state === "needs-model" && !analysis.status.declined}
    <Question
      title={t("analysis.ask")}
      text={t("analysis.book.ask", { size: formatSize(analysis.status.bytes) })}
      no={t("analysis.notNow")}
      yes={t("analysis.download")}
      onno={analysis.stop}
      onyes={analysis.resume}
    />
  {/if}
</div>

<style>
  .reader {
    --bar: 56px;
    position: relative;
    height: 100%;
    overflow: hidden;
  }

  .reader > header {
    position: absolute;
    z-index: 2;
    inset: 0 0 auto;
    display: flex;
    align-items: center;
    gap: 4px;
    height: var(--bar);
    padding: 0 8px;
    border-bottom: 1px solid var(--line);
    background: var(--surface);
    visibility: hidden;
  }

  .controls > header {
    visibility: visible;
  }

  h1 {
    flex: 1;
    min-width: 0;
    margin: 0 8px;
    overflow: hidden;
    font-size: 15px;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  /* In pages, the layout leaves a margin for the bars. In a scroll, the text goes to the edge. */
  .pages {
    position: absolute;
    inset: 16px 0 4px;
  }

  .pages.scroll {
    inset: var(--bar) 0 36px;
  }

  footer {
    position: absolute;
    inset: auto 0 0;
    display: flex;
    align-items: center;
    gap: 16px;
    height: 36px;
    padding: 0 20px;
    color: var(--text-soft);
    font-size: 12px;
  }

  .chapter {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .percent {
    font-variant-numeric: tabular-nums;
  }

  footer button {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 4px 10px;
    border: 1px solid var(--line);
    border-radius: 999px;
    background: var(--surface-raised);
    color: var(--text);
  }

  aside {
    position: absolute;
    z-index: 3;
    top: calc(var(--bar) + 8px);
    right: 8px;
    bottom: 8px;
    display: flex;
    flex-direction: column;
    width: min(360px, calc(100% - 16px));
    height: fit-content;
    max-height: calc(100% - var(--bar) - 16px);
    border: 1px solid var(--line);
    border-radius: 12px;
    background: var(--surface-raised);
    box-shadow: var(--shadow);
  }

  /* The original stands next to the text when there is space for both. */
  .comparing aside {
    width: calc(100% - 16px);
    height: auto;
  }

  .comparing aside > div {
    display: flex;
    flex: 1;
    flex-direction: column;
    overflow: hidden;
  }

  @media (min-width: 800px) {
    .comparing .pages {
      right: 50%;
    }

    .comparing aside {
      width: calc(50% - 8px);
    }
  }

  aside header:has(> :global(button:first-child)) {
    padding-left: 8px;
  }

  aside header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 8px 8px 8px 20px;
  }

  h2 {
    margin: 0 auto 0 0;
    font-size: 16px;
  }

  aside > div {
    min-height: 0;
    overflow-y: auto;
  }

  @media (max-width: 560px) {
    /* The music needs the space of the words. */
    .sounding button span {
      display: none;
    }

    aside {
      top: auto;
      bottom: 0;
      right: 0;
      width: 100%;
      max-height: 65%;
      border-width: 1px 0 0;
      border-radius: 16px 16px 0 0;
    }

    .comparing aside {
      top: var(--bar);
      width: 100%;
      max-height: none;
      border-radius: 0;
    }
  }
</style>
