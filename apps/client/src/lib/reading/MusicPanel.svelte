<script lang="ts">
  import Pause from "@lucide/svelte/icons/pause";
  import Play from "@lucide/svelte/icons/play";
  import Power from "@lucide/svelte/icons/power";
  import SkipForward from "@lucide/svelte/icons/skip-forward";
  import Volume from "@lucide/svelte/icons/volume-2";

  import type { AnalysisView } from "../analysis.svelte.ts";
  import type { BookChoice, BookMusic, Kept, SourceKind } from "../backend/player.ts";
  import { STYLES } from "../backend/tags.ts";
  import type { Backend } from "../backend/types.ts";
  import type { DevicesView } from "../devices.svelte.ts";
  import { t } from "../i18n/index.svelte.ts";
  import { nameOfKept } from "../music/kept.ts";
  import { explainPlayer, isLocked } from "../music/reasons.ts";
  import YoutubeSetup from "../music/YoutubeSetup.svelte";
  import type { PlayerView } from "../player.svelte.ts";
  import type { Locator } from "../reader/locator.ts";
  import { isBefore } from "../reader/progress.ts";
  import AnalysisState from "../ui/AnalysisState.svelte";
  import Button from "../ui/Button.svelte";
  import Chips from "../ui/Chips.svelte";
  import Choice from "../ui/Choice.svelte";
  import IconButton from "../ui/IconButton.svelte";
  import type { YoutubeView } from "../youtube.svelte.ts";
  import PlayOn from "./PlayOn.svelte";

  interface Props {
    backend: Backend;
    player: PlayerView;
    devices: DevicesView;
    youtube: YoutubeView;
    analysis: AnalysisView;
    /** The music of the open book, or `null` before the player knows the book. */
    music: BookMusic | null;
    /** Where the person reads. */
    place: Locator | null;
    /** Shows the scenes of the book. */
    onscenes: () => void;
    /** Shows the characters of the book. */
    oncharacters: () => void;
    /** Opens the page with the music of the person. */
    onmusic: () => void;
    onfail: (reason: unknown) => void;
  }

  const {
    backend,
    player,
    devices,
    youtube,
    analysis,
    music,
    place,
    onscenes,
    oncharacters,
    onmusic,
    onfail,
  }: Props = $props();

  /** The value of this device in the list of devices. */
  const HERE = "here";
  const SOURCES: readonly SourceKind[] = ["files", "youtube"];

  /** A track that the person never wants to hear again, with the choices that had it. */
  interface Blocked {
    readonly track: string;
    readonly title: string;
    readonly choices: readonly BookChoice[];
  }

  let blocked = $state.raw<Blocked | null>(null);
  /** The volume while the person moves the control. */
  let dragged = $state<number | null>(null);

  const now = $derived(player.player);
  const track = $derived(player.track);
  const isPaused = $derived(now.status.state === "paused");
  const volume = $derived(dragged ?? now.volume);
  const usesYoutube = $derived(now.wanted.includes("youtube"));
  /** The buttons do nothing while the other device does not hear them. */
  const canPress = $derived(player.place.state !== "there" || player.place.is_connected);
  /** The music that stopped has its own buttons. */
  const hasNotice = $derived(player.place.state === "here" && player.place.notice !== null);
  const isServing = $derived(player.place.state === "serving");
  const chosenDevice = $derived(
    player.place.state === "there" || player.place.state === "joining" ? player.place.device : HERE,
  );
  const cannotPlay = $derived(
    now.status.state === "waiting" &&
      (now.status.silence === "no-tracks" || now.status.silence === "no-fit"),
  );

  /** `box` goes back when the choice is not stored. */
  function choose(choice: BookChoice, box?: HTMLInputElement): void {
    if (!music) return;
    backend.chooseForBook(music.id, choice).catch((reason: unknown) => {
      if (box) box.checked = !box.checked;
      onfail(reason);
    });
  }

  /** The choice that keeps a track for the scene, or releases it. */
  function forScene(id: string | null): BookChoice | null {
    const scene = music?.scene;
    if (!scene) return null;
    const { start, end } = scene;
    // The person can look at another page before the player follows.
    const isInside = place !== null && !isBefore(place, start) && isBefore(place, end);
    return {
      field: "scene-lock",
      value: { start, end, place: isInside ? place : start, track: id },
    };
  }

  function keepForScene(id: string | null, box?: HTMLInputElement): void {
    const choice = forScene(id);
    if (choice) choose(choice, box);
  }

  function keepForBook(id: string | null, box?: HTMLInputElement): void {
    choose({ field: "lock", value: id }, box);
  }

  function playOn(device: string): void {
    (device === HERE ? backend.playHere() : backend.playOn(device, false)).catch(onfail);
  }

  async function block(): Promise<void> {
    if (!track || !now.track) return;
    const id = track.track;
    const scene = music?.scene?.lock?.track === id ? forScene(id) : null;
    const choices: BookChoice[] = scene ? [scene] : [];
    if (music?.lock?.track === id) choices.push({ field: "lock", value: id });
    const next = { track: id, title: now.track.title, choices };
    // The scene and the book let the track go only when it is blocked.
    await backend.correctTracks([id], [{ field: "blocked", value: true }]);
    blocked = next;
    if (scene) keepForScene(null);
    if (choices.some(({ field }) => field === "lock")) keepForBook(null);
  }

  async function undo(): Promise<void> {
    if (!blocked) return;
    const { track: id, choices } = blocked;
    await backend.correctTracks([id], [{ field: "blocked", value: false }]);
    blocked = null;
    choices.forEach((choice) => {
      choose(choice);
    });
  }
</script>

{#snippet keep(
  kept: Kept | null,
  label: string,
  other: "player.keptScene" | "player.keptBook",
  set: (id: string | null, box?: HTMLInputElement) => void,
)}
  {#if kept && kept.track !== track?.track}
    <div class="row">
      <span>{t(other, { title: nameOfKept(kept) })}</span>
      <button
        type="button"
        class="link"
        onclick={() => {
          set(null);
        }}
      >
        {t("player.release")}
      </button>
    </div>
  {:else if track}
    <label class="row">
      <span>{label}</span>
      <input
        type="checkbox"
        checked={kept !== null}
        onchange={(event) => {
          set(event.currentTarget.checked ? track.track : null, event.currentTarget);
        }}
      />
    </label>
  {/if}
{/snippet}

<div class="panel">
  <PlayOn {backend} {player} {devices} {onfail} />

  <section class="now">
    {#if now.status.state === "off"}
      {#if !hasNotice && !isServing}
        <Button
          kind="main"
          disabled={!canPress}
          onclick={() => {
            player.control({ action: "music", value: true });
          }}
        >
          <Play size={18} />{t("player.play")}
        </Button>
      {/if}
    {:else}
      {#if track && now.track}
        <div>
          <p class="title">{now.track.title}</p>
          {#if now.track.artist ?? now.track.album}
            <p class="soft">
              {[now.track.artist, now.track.album].filter((name) => name !== null).join(" · ")}
            </p>
          {/if}
          <p class="soft">
            {t("youtube" in track.source ? "player.fromYoutube" : "player.fromFile")}
          </p>
        </div>
      {/if}
      <p class="why" role="status">{explainPlayer(now)}</p>
      <div class="buttons">
        {#if track}
          <IconButton
            icon={isPaused ? Play : Pause}
            label={t(isPaused ? "player.resume" : "player.pause")}
            disabled={!canPress}
            onclick={() => {
              player.control({ action: isPaused ? "resume" : "pause" });
            }}
          />
          <IconButton
            icon={SkipForward}
            label={t("player.skip")}
            disabled={!canPress || isLocked(track.reasons)}
            onclick={() => {
              player.control({ action: "skip" });
            }}
          />
        {:else if now.status.state === "unavailable"}
          <Button
            kind="main"
            onclick={() => {
              player.control({ action: "music", value: true });
            }}
          >
            {t("player.continue")}
          </Button>
        {:else if cannotPlay && music?.style}
          <Button
            kind="main"
            onclick={() => {
              choose({ field: "style", value: null });
            }}
          >
            {t("player.anyStyle")}
          </Button>
        {:else if cannotPlay && !player.isElsewhere}
          <Button onclick={onmusic}>{t("player.addMusic")}</Button>
        {/if}
        <span class="end">
          <IconButton
            icon={Power}
            label={t("player.off")}
            disabled={!canPress}
            onclick={() => {
              player.control({ action: "music", value: false });
            }}
          />
        </span>
      </div>
      {#if track}
        <div class="volume">
          <Volume size={18} />
          <input
            type="range"
            min="0"
            max="100"
            disabled={!canPress}
            aria-label={t("player.volume")}
            value={Math.round(volume * 100)}
            oninput={(event) => {
              dragged = event.currentTarget.valueAsNumber / 100;
              player.control({ action: "volume", value: dragged });
            }}
            onchange={() => {
              dragged = null;
            }}
          />
        </div>
      {/if}
    {/if}
  </section>

  {#if devices.state && devices.hasOthers && !isServing}
    <Choice
      label={t("playOn.title")}
      options={[
        { value: HERE, label: t("playOn.thisDevice") },
        ...devices.state.devices.map(({ id, name }) => ({ value: id, label: name })),
      ]}
      value={chosenDevice}
      onchange={playOn}
    />
  {/if}

  {#if music && (track || music.lock || music.scene?.lock || blocked)}
    <section class="choices">
      {#if music.scene}
        {@render keep(music.scene.lock, t("player.keepScene"), "player.keptScene", keepForScene)}
      {/if}
      {@render keep(music.lock, t("player.keepBook"), "player.keptBook", keepForBook)}
      {#if blocked}
        <div class="row">
          <span>{t("player.blocked", { title: blocked.title })}</span>
          <button
            type="button"
            class="link"
            onclick={() => {
              undo().catch(onfail);
            }}
          >
            {t("player.undo")}
          </button>
        </div>
      {/if}
      {#if track}
        <button
          type="button"
          class="link danger"
          onclick={() => {
            block().catch(onfail);
          }}
        >
          {t("player.block")}
        </button>
      {/if}
    </section>
  {/if}

  {#if !["idle", "complete"].includes(analysis.status.state)}
    <AnalysisState subject="book" {analysis} />
  {/if}

  {#if music}
    <Choice
      label={t("player.style")}
      options={STYLES.map((value) => ({ value, label: t(`tags.style.${value}`) }))}
      value={music.style}
      onchange={(value) => {
        choose({ field: "style", value });
      }}
      onreset={music.style === null
        ? undefined
        : () => {
            choose({ field: "style", value: null });
          }}
    />
    <label class="row">
      <span>{t("player.lyrics")}</span>
      <input
        type="checkbox"
        checked={music.lyrics}
        onchange={(event) => {
          choose({ field: "lyrics", value: event.currentTarget.checked }, event.currentTarget);
        }}
      />
    </label>
  {/if}

  {#if youtube.overview || player.isElsewhere}
    <Chips
      label={t("player.sources")}
      options={SOURCES.map((value) => ({ value, label: t(`player.sources.${value}`) }))}
      values={now.wanted}
      onchange={(value) => {
        player.control({ action: "sources", value });
      }}
    />
    {#if usesYoutube && player.isElsewhere}
      {#if !now.available.includes("youtube")}
        <Button disabled={!canPress} onclick={youtube.start}>
          {t("playOn.youtube", { name: devices.nameOf(chosenDevice) })}
        </Button>
      {/if}
    {:else if usesYoutube && youtube.status !== "connected"}
      <div class="setup"><YoutubeSetup {youtube} {onfail} /></div>
    {/if}
  {/if}

  <div class="more">
    {#if !isServing}
      <Button onclick={onscenes}>{t("scenes.title")}</Button>
      <Button onclick={oncharacters}>{t("characters.title")}</Button>
    {/if}
    <Button onclick={onmusic}>{t("player.yourMusic")}</Button>
  </div>
</div>

<style>
  .panel {
    display: grid;
    gap: 18px;
    padding: 4px 20px 20px;
  }

  section {
    display: grid;
    gap: 12px;
  }

  .choices {
    gap: 0;
  }

  p {
    margin: 0;
    overflow-wrap: anywhere;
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
    align-items: center;
    gap: 4px;
    /* The icons start where the text starts. */
    margin-left: -10px;
  }

  .buttons > :global(button:not([aria-label])) {
    margin-left: 10px;
  }

  .end {
    margin: 0 -10px 0 auto;
  }

  .volume {
    display: flex;
    align-items: center;
    gap: 12px;
    color: var(--text-soft);
  }

  input[type="range"] {
    flex: 1;
    min-width: 0;
    accent-color: var(--accent);
  }

  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    min-height: var(--control);
    font-size: 14px;
  }

  .row span {
    min-width: 0;
    overflow-wrap: anywhere;
  }

  label.row {
    cursor: pointer;
  }

  input[type="checkbox"] {
    flex: none;
    width: 18px;
    height: 18px;
    margin: 0;
    accent-color: var(--accent);
  }

  .link {
    flex: none;
    justify-self: start;
    min-height: var(--control);
    padding: 0;
    border: 0;
    background: none;
    color: var(--accent);
    font-size: 14px;
  }

  .danger {
    color: var(--danger);
  }

  .more {
    display: grid;
    gap: 8px;
  }

  .setup > :global(section) {
    margin: 0;
  }
</style>
