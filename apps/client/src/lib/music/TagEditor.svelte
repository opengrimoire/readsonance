<script lang="ts">
  import X from "@lucide/svelte/icons/x";

  import type { Backend, TrackEntry } from "../backend/types.ts";
  import type { Correction, Dimension, LevelName, TagsSummary } from "../backend/tags.ts";
  import {
    COLORS,
    FUNCTIONS,
    levelOf,
    SETTINGS,
    stepOf,
    STEPS,
    STYLES,
    VOCALS,
  } from "../backend/tags.ts";
  import { t } from "../i18n/index.svelte.ts";
  import Chips from "../ui/Chips.svelte";
  import Choice from "../ui/Choice.svelte";
  import IconButton from "../ui/IconButton.svelte";

  interface Props {
    backend: Backend;
    /** The name of the track or the album. */
    name: string;
    /** Every change is about all of them. */
    tracks: readonly TrackEntry[];
    onclose: () => void;
    onfail: (reason: unknown) => void;
  }

  const { backend, name, tracks, onclose, onfail }: Props = $props();
  const id = $props.id();

  const LEVELS: readonly LevelName[] = ["mood", "energy", "tension"];

  const ids = $derived(tracks.map((track) => track.id));
  const artists = $derived([...new Set(tracks.flatMap((track) => track.artist ?? []))]);
  let tags = $state.raw<TagsSummary | null>(null);

  async function refresh(): Promise<void> {
    tags = await backend.trackTags(ids);
  }

  $effect(() => {
    refresh().catch(onfail);
    const changes = backend.onTracksChanged(() => {
      refresh().catch(onfail);
    });
    return () => {
      changes.then((stop) => {
        stop();
      }, onfail);
    };
  });

  /** Shows the change at once. The new tags of the backend come a moment later. */
  function correct(correction: Correction): void {
    if (tags && correction.field === "blocked") {
      tags = { ...tags, blocked: correction.value };
    } else if (tags && correction.value !== null) {
      tags = { ...tags, [correction.field]: { value: correction.value, chosen: true } };
    }
    backend.correctTracks(ids, [correction]).catch((reason: unknown) => {
      onfail(reason);
      refresh().catch(onfail);
    });
  }

  /** What goes back to the choice of the app, only when the person changed it. */
  function resetOf(shown: TagsSummary, field: Dimension): (() => void) | undefined {
    if (!shown[field].chosen) return undefined;
    return () => {
      correct({ field, value: null });
    };
  }

  function show(dialog: HTMLDialogElement): void {
    dialog.showModal();
  }
</script>

<dialog
  {@attach show}
  {onclose}
  onclick={(event) => {
    if (event.target === event.currentTarget) onclose();
  }}
  aria-labelledby="{id}-title"
>
  <header>
    <div>
      <h2 id="{id}-title">{name}</h2>
      <p>{artists.slice(0, 3).join(", ")}</p>
    </div>
    <IconButton icon={X} label={t("action.close")} onclick={onclose} />
  </header>
  {#if tags}
    {const shown = $derived(tags)}
    <div class="tags">
      {#each LEVELS as field (field)}
        <Choice
          label={t(`tags.${field}`)}
          options={STEPS.map((value) => ({ value, label: t(`tags.${field}.${value}`) }))}
          value={stepOf(field, shown[field].value)}
          onchange={(step) => {
            correct({ field, value: levelOf(field, step) });
          }}
          onreset={resetOf(shown, field)}
        />
      {/each}
      <Chips
        label={t("tags.functions")}
        options={FUNCTIONS.map((value) => ({ value, label: t(`tags.functions.${value}`) }))}
        values={shown.functions.value}
        onchange={(value) => {
          correct({ field: "functions", value });
        }}
        onreset={resetOf(shown, "functions")}
      />
      <Chips
        label={t("tags.settings")}
        options={SETTINGS.map((value) => ({ value, label: t(`tags.settings.${value}`) }))}
        values={shown.settings.value}
        onchange={(value) => {
          correct({ field: "settings", value });
        }}
        onreset={resetOf(shown, "settings")}
      />
      <Chips
        label={t("tags.colors")}
        options={COLORS.map((value) => ({ value, label: t(`tags.colors.${value}`) }))}
        values={shown.colors.value}
        onchange={(value) => {
          correct({ field: "colors", value });
        }}
        onreset={resetOf(shown, "colors")}
      />
      <Choice
        label={t("tags.vocals")}
        options={VOCALS.map((value) => ({ value, label: t(`tags.vocals.${value}`) }))}
        value={shown.vocals.value}
        onchange={(value) => {
          correct({ field: "vocals", value });
        }}
        onreset={resetOf(shown, "vocals")}
      />
      <Choice
        label={t("tags.style")}
        options={STYLES.map((value) => ({ value, label: t(`tags.style.${value}`) }))}
        value={shown.style.value}
        onchange={(value) => {
          correct({ field: "style", value });
        }}
        onreset={resetOf(shown, "style")}
      />
      <label>
        <span>{t("tags.blocked")}</span>
        <input
          type="checkbox"
          checked={shown.blocked}
          onchange={(event) => {
            correct({ field: "blocked", value: event.currentTarget.checked });
          }}
        />
      </label>
    </div>
  {/if}
</dialog>

<style>
  dialog {
    width: min(420px, 100vw);
    max-width: none;
    height: 100%;
    max-height: none;
    margin: 0 0 0 auto;
    padding: 0;
    border: 0;
    border-left: 1px solid var(--line);
    background: var(--surface-raised);
    color: var(--text);
    box-shadow: var(--shadow);
  }

  dialog::backdrop {
    background: rgb(0 0 0 / 35%);
  }

  header {
    position: sticky;
    z-index: 1;
    top: 0;
    display: flex;
    justify-content: space-between;
    gap: 8px;
    padding: 16px 8px 12px 20px;
    background: var(--surface-raised);
  }

  header div {
    min-width: 0;
  }

  h2 {
    margin: 0;
    font-size: 18px;
    line-height: 1.3;
    overflow-wrap: anywhere;
  }

  p {
    margin: 2px 0 0;
    color: var(--text-soft);
    font-size: 13px;
    overflow-wrap: anywhere;
  }

  .tags {
    display: grid;
    gap: 20px;
    padding: 4px 20px 24px;
  }

  label {
    display: flex;
    align-items: center;
    justify-content: space-between;
    min-height: var(--control);
    cursor: pointer;
  }

  input {
    width: 18px;
    height: 18px;
    accent-color: var(--accent);
  }
</style>
