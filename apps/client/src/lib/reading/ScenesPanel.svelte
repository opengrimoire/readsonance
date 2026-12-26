<script lang="ts">
  import ChevronLeft from "@lucide/svelte/icons/chevron-left";
  import ChevronRight from "@lucide/svelte/icons/chevron-right";

  import type { AnalysisView } from "../analysis.svelte.ts";
  import type { BookMusic } from "../backend/player.ts";
  import type { Backend } from "../backend/types.ts";
  import { t } from "../i18n/index.svelte.ts";
  import { nameOfKept } from "../music/kept.ts";
  import { explainReasons } from "../music/reasons.ts";
  import SharedTags from "../music/SharedTags.svelte";
  import type { PlayerView } from "../player.svelte.ts";
  import type { Locator } from "../reader/locator.ts";
  import { ScenesView } from "../scenes.svelte.ts";
  import AnalysisState from "../ui/AnalysisState.svelte";
  import Button from "../ui/Button.svelte";
  import IconButton from "../ui/IconButton.svelte";
  import SceneLine from "./SceneLine.svelte";
  import TrackSearch from "./TrackSearch.svelte";
  import type { FoundTrack } from "./TrackSearch.svelte";

  interface Props {
    backend: Backend;
    /** The ID of the open book. */
    book: string;
    player: PlayerView;
    analysis: AnalysisView;
    /** The music of the open book, or `null` before the player knows the book. */
    music: BookMusic | null;
    /** Shows a place of the book. */
    onopen: (place: Locator) => void;
    onfail: (reason: unknown) => void;
  }

  const { backend, book, player, analysis, music, onopen, onfail }: Props = $props();

  // The panel is only for one book.
  // svelte-ignore state_referenced_locally
  const view = new ScenesView(backend, book, onfail);
  $effect(() => () => {
    view.close();
  });

  /** Everything that can change what the panel shows. */
  const version = $derived(
    JSON.stringify([
      music?.revision,
      music?.scene?.start,
      player.player.status.state,
      player.track?.play,
      player.isElsewhere,
    ]),
  );
  $effect(() => {
    if (version) view.refresh();
  });

  const plan = $derived(view.plan);
  const scene = $derived(view.shown);
  const index = $derived(view.index);
  const names = $derived(
    [scene?.track?.artist, scene?.track?.album].filter((name) => typeof name === "string"),
  );
  /** Whether the track that the person keeps is the one that plays. */
  const isLockUsed = $derived(scene?.reasons.some(({ why }) => why === "scene-lock") ?? false);

  /** The scene that gets another track, while the list of tracks is open. */
  let changing = $state.raw<string | null>(null);
  const key = $derived(JSON.stringify(scene?.start));
  let change = $state<HTMLElement | null>(null);

  function isReached(number: number): boolean {
    return (plan?.scenes[number]?.start ?? null) !== null;
  }

  async function search(start: Locator, query: string): Promise<readonly FoundTrack[]> {
    const tracks = await backend.sceneTracks(book, start, query);
    return tracks.map(({ id, title, artist, album, fits }) => ({
      id,
      title,
      about: [artist, album, fits ? null : t("scenes.unfit")],
    }));
  }

  /** Keeps a track, or lets the app choose. The pressed button goes away, so the focus moves. */
  function keep(track: string | null): void {
    changing = null;
    view.keep(track);
    change?.querySelector("button")?.focus();
  }
</script>

<div class="panel">
  {#if plan && plan.scenes.length > 0}
    <div>
      <SceneLine
        scenes={plan.scenes}
        here={plan.here}
        chosen={index}
        knowsMusic={!player.isElsewhere}
        onchoose={view.choose}
      />
    </div>
  {/if}

  {#if scene && index !== null}
    <section aria-label={t("scenes.number", { number: index + 1 })}>
      <div class="head">
        <h3>{t("scenes.number", { number: index + 1 })}</h3>
        {#if scene.is_here}
          <span class="soft">{t("scenes.here")}</span>
        {:else}
          <button
            type="button"
            class="link"
            onclick={() => {
              onopen(scene.start);
            }}
          >
            {t("scenes.go")}
          </button>
        {/if}
        <span class="end">
          <IconButton
            icon={ChevronLeft}
            label={t("scenes.previous")}
            disabled={index === 0}
            onclick={() => {
              view.choose(index - 1);
            }}
          />
          <IconButton
            icon={ChevronRight}
            label={t("scenes.next")}
            disabled={!isReached(index + 1)}
            onclick={() => {
              view.choose(index + 1);
            }}
          />
        </span>
      </div>
      <p class="words">{scene.words}…</p>
    </section>

    <section aria-label={t("music.title")}>
      {#if scene.track && !player.isElsewhere}
        <div>
          <p class="title">{scene.track.title}</p>
          {#if names.length > 0}<p class="soft">{names.join(" · ")}</p>{/if}
        </div>
        <p class="why">{explainReasons(scene.reasons, scene.theme)}</p>
      {:else if !player.isElsewhere}
        <p class="why">{t("scenes.noMusic")}</p>
      {/if}
      {#if scene.lock && !isLockUsed}
        <p class="why">
          {t("player.keptScene", { title: nameOfKept(scene.lock) })}
        </p>
      {/if}
      <div class="buttons">
        <span bind:this={change}>
          <Button
            expanded={changing === key}
            onclick={() => {
              changing = changing === key ? null : key;
            }}
          >
            {t("scenes.change")}
          </Button>
        </span>
        {#if scene.lock}
          <Button
            onclick={() => {
              keep(null);
            }}
          >
            {t("scenes.automatic")}
          </Button>
        {/if}
      </div>
      {#if changing === key}
        <TrackSearch search={(query) => search(scene.start, query)} onchoose={keep} {onfail} />
      {/if}
    </section>

    <SharedTags tags={scene.tags} functions={t("scenes.functions")} oncorrect={view.correct} />
  {:else if plan}
    <p class="why">{t("player.silence.analysis")}</p>
  {/if}

  {#if !["idle", "complete"].includes(analysis.status.state)}
    <AnalysisState subject="book" {analysis} />
  {/if}
</div>

<style>
  .panel {
    display: grid;
    gap: 18px;
    padding: 4px 20px 20px;
  }

  .panel > div {
    min-width: 0;
  }

  section {
    display: grid;
    gap: 10px;
    min-width: 0;
  }

  .head {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  h3 {
    margin: 0;
    font-size: 15px;
  }

  .end {
    display: flex;
    margin: 0 -10px 0 auto;
  }

  p {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .words {
    font-size: 15px;
  }

  .title {
    font-weight: 600;
  }

  .soft {
    color: var(--text-soft);
    font-size: 13px;
  }

  .why {
    font-size: 14px;
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .link {
    min-height: var(--control);
    padding: 0;
    border: 0;
    background: none;
    color: var(--accent);
    font-size: 14px;
  }
</style>
