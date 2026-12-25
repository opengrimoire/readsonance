<script lang="ts">
  import Pause from "@lucide/svelte/icons/pause";
  import Play from "@lucide/svelte/icons/play";

  import { t } from "../i18n/index.svelte.ts";
  import { explainPlayer } from "../music/reasons.ts";
  import type { PlayerView } from "../player.svelte.ts";

  interface Props {
    player: PlayerView;
    /** Opens the panel with the rest. */
    onopen: () => void;
  }

  const { player, onopen }: Props = $props();

  const now = $derived(player.player);
  const isPaused = $derived(now.status.state === "paused");
</script>

<div class={{ whole: now.status.state !== "off" }}>
  {#if now.status.state === "off"}
    <button
      type="button"
      class="start"
      onclick={() => {
        player.control({ action: "music", value: true });
      }}
    >
      <Play size={14} />{t("player.play")}
    </button>
  {:else}
    {#if player.track}
      <button
        type="button"
        class="icon"
        aria-label={t(isPaused ? "player.resume" : "player.pause")}
        title={t(isPaused ? "player.resume" : "player.pause")}
        onclick={() => {
          player.control({ action: isPaused ? "resume" : "pause" });
        }}
      >
        {#if isPaused}<Play size={16} />{:else}<Pause size={16} />{/if}
      </button>
    {/if}
    <button type="button" class="line" onclick={onopen}>
      {#if now.track}<strong>{now.track.title}</strong>{/if}
      {explainPlayer(now)}
    </button>
  {/if}
</div>

<style>
  div {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
  }

  .whole {
    flex: 1;
  }

  button {
    height: 32px;
    padding: 0 8px;
    border: 0;
    border-radius: var(--radius);
    background: none;
    color: var(--text-soft);
    font-size: 12px;
  }

  button:hover {
    background: var(--surface-sunken);
    color: var(--text);
  }

  .start {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    margin-left: -8px;
    color: var(--text);
  }

  .icon {
    display: grid;
    flex: none;
    place-items: center;
    width: 32px;
    margin-left: -8px;
    padding: 0;
    color: var(--text);
  }

  .line {
    min-width: 0;
    overflow: hidden;
    text-align: left;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  strong {
    margin-right: 6px;
    color: var(--text);
    font-weight: 600;
  }
</style>
