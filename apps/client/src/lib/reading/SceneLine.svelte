<script lang="ts">
  import type { PlannedScene } from "../backend/scenes.ts";
  import { stepOf } from "../backend/tags.ts";
  import { t } from "../i18n/index.svelte.ts";

  interface Props {
    scenes: readonly PlannedScene[];
    /** The number of the scene that the person reads. */
    here: number | null;
    /** Whether this device knows which scenes have music. */
    knowsMusic: boolean;
    /** The number of the scene that the panel shows. */
    chosen: number | null;
    onchoose: (index: number) => void;
  }

  const { scenes, here, chosen, knowsMusic, onchoose }: Props = $props();

  /** The width of a bar for each word, in pixels. */
  const WIDTH_PER_WORD = 0.03;
  /** The lowest bar, as a part of the height. */
  const LOWEST = 0.15;

  function heightOf({ energy }: PlannedScene): number {
    return LOWEST + (1 - LOWEST) * (energy ?? 0);
  }

  /** How bright the mood is, from 0 to 1. */
  function brightnessOf({ mood }: PlannedScene): number {
    return ((mood ?? 0) + 1) / 2;
  }

  function nameOf(scene: PlannedScene, index: number): string {
    const mood = stepOf("mood", scene.mood);
    const energy = stepOf("energy", scene.energy);
    const parts = [
      t("scenes.number", { number: index + 1 }),
      mood && t(`tags.mood.${mood}`),
      energy && t(`tags.energy.${energy}`),
      knowsMusic && !scene.has_music ? t("scenes.noMusic") : null,
      scene.is_kept ? t("scenes.kept") : null,
      index === here ? t("scenes.here") : null,
      scene.start ? null : t("scenes.ahead"),
    ];
    return parts.filter((part) => part !== null).join(", ");
  }

  /** The scene that a key goes to, or `null` when the key is for something else. */
  function targetOf(key: string): number | null {
    const last = scenes.findLastIndex(({ start }) => start !== null);
    const now = chosen ?? last;
    switch (key) {
      case "ArrowLeft":
        return Math.max(now - 1, 0);
      case "ArrowRight":
        return Math.min(now + 1, last);
      case "Home":
        return 0;
      case "End":
        return last;
      default:
        return null;
    }
  }

  function pressed(event: KeyboardEvent & { currentTarget: HTMLElement }): void {
    if (event.altKey || event.ctrlKey || event.metaKey) return;
    const target = targetOf(event.key);
    if (target === null) return;
    // The same keys turn the page.
    event.preventDefault();
    const bar = event.currentTarget.children[target];
    if (bar instanceof HTMLElement) bar.focus({ preventScroll: true });
    if (target !== chosen) onchoose(target);
  }

  /** Keeps the chosen scene in the middle of the line. */
  function center(line: HTMLElement): void {
    const bar = chosen === null ? null : line.children[chosen];
    if (!(bar instanceof HTMLElement)) return;
    line.scrollLeft = bar.offsetLeft - (line.clientWidth - bar.offsetWidth) / 2;
  }
</script>

<div
  class="line"
  role="listbox"
  aria-label={t("scenes.title")}
  aria-orientation="horizontal"
  tabindex="-1"
  onkeydown={pressed}
  {@attach center}
>
  {#each scenes as scene, index (index)}
    <button
      type="button"
      role="option"
      class={{ ahead: !scene.start, here: index === here }}
      style:width="{scene.words * WIDTH_PER_WORD}px"
      aria-label={nameOf(scene, index)}
      aria-selected={index === chosen}
      aria-disabled={!scene.start}
      tabindex={index === chosen ? 0 : -1}
      onclick={() => {
        if (scene.start) onchoose(index);
      }}
    >
      {#if scene.is_kept}<i></i>{/if}
      <span
        class={{ silent: knowsMusic && !scene.has_music }}
        style:height="{heightOf(scene) * 100}%"
        style:--brightness="{brightnessOf(scene) * 100}%"
      ></span>
    </button>
  {/each}
</div>

<div class="key" aria-hidden="true">
  <span>{t("tags.mood.low")}<b class="mood"></b>{t("tags.mood.high")}</span>
  <span>
    {t("tags.energy.low")}<b class="energy"><i></i><i></i><i></i></b>{t("tags.energy.high")}
  </span>
  <span><b class="silent"></b>{t("scenes.noMusic")}</span>
</div>

<style>
  .line {
    position: relative;
    display: flex;
    height: 96px;
    padding: 4px;
    border-radius: var(--radius);
    background: var(--surface-sunken);
    overflow-x: auto;
    scrollbar-width: thin;
  }

  button {
    display: flex;
    flex: none;
    flex-direction: column;
    justify-content: flex-end;
    min-width: 16px;
    padding: 4px 1px;
    border: 0;
    border-bottom: 3px solid transparent;
    border-radius: 4px;
    background: none;
  }

  button:hover:not(.ahead) {
    background: var(--line);
  }

  .here {
    border-bottom-color: var(--text-soft);
  }

  button[aria-selected="true"] {
    border-bottom-color: var(--accent);
    background: var(--surface-raised);
  }

  button:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }

  .ahead {
    cursor: default;
    opacity: 0.45;
  }

  button span {
    border-radius: 3px;
    background: color-mix(in oklab, var(--mood-bright) var(--brightness), var(--mood-dark));
  }

  button .silent,
  .key .silent {
    border: 1px solid var(--text-soft);
    background: none;
  }

  button i {
    align-self: center;
    flex: none;
    width: 6px;
    height: 6px;
    margin-bottom: 3px;
    border-radius: 50%;
    background: var(--accent);
  }

  .key {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 14px;
    margin-top: 8px;
    color: var(--text-soft);
    font-size: 12px;
  }

  .key span {
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }

  .mood {
    width: 32px;
    height: 8px;
    border-radius: 3px;
    background: linear-gradient(to right in oklab, var(--mood-dark), var(--mood-bright));
  }

  .energy {
    display: inline-flex;
    align-items: flex-end;
    gap: 2px;
    height: 12px;
  }

  .energy i {
    width: 4px;
    height: 30%;
    border-radius: 1px;
    background: var(--text-soft);
  }

  .energy i:nth-child(2) {
    height: 65%;
  }

  .energy i:nth-child(3) {
    height: 100%;
  }

  .key .silent {
    width: 8px;
    height: 12px;
    border-radius: 3px;
  }
</style>
