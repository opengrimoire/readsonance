<script lang="ts">
  import type { Backend } from "../backend/types.ts";
  import type { DevicesView } from "../devices.svelte.ts";
  import { t } from "../i18n/index.svelte.ts";
  import { explainPlace } from "../music/place.ts";
  import type { PlayerView } from "../player.svelte.ts";
  import Button from "../ui/Button.svelte";

  interface Props {
    backend: Backend;
    player: PlayerView;
    devices: DevicesView;
    onfail: (reason: unknown) => void;
  }

  const { backend, player, devices, onfail }: Props = $props();

  const place = $derived(player.place);
  const problem = $derived(explainPlace(place, (id) => devices.nameOf(id)));
  const notice = $derived(place.state === "here" ? place.notice : null);
  /** Whether somebody else has the other device, so the person takes it from them. */
  const isTaken = $derived(notice?.why.kind === "busy" || notice?.why.kind === "taken");

  function playHere(): void {
    backend.playHere().catch(onfail);
  }
</script>

{#if problem}
  <section>
    <p role="status">{problem}</p>
    <div>
      {#if notice}
        <Button
          onclick={() => {
            backend.playOn(notice.device, isTaken).catch(onfail);
          }}
        >
          {t(isTaken ? "playOn.take" : "playOn.retry")}
        </Button>
      {/if}
      {#if place.state === "serving"}
        <Button onclick={playHere}>{t("playOn.ownBook")}</Button>
      {:else}
        <Button onclick={playHere}>{t("playOn.here")}</Button>
      {/if}
    </div>
  </section>
{/if}

<style>
  section {
    display: grid;
    gap: 12px;
  }

  p {
    margin: 0;
    font-size: 14px;
    overflow-wrap: anywhere;
  }

  div {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
</style>
