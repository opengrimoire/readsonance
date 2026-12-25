<script lang="ts">
  import ArrowLeft from "@lucide/svelte/icons/arrow-left";
  import Refresh from "@lucide/svelte/icons/refresh-cw";
  import X from "@lucide/svelte/icons/x";

  import type { Device } from "../backend/devices.ts";
  import type { Backend } from "../backend/types.ts";
  import type { DevicesView } from "../devices.svelte.ts";
  import { current, t } from "../i18n/index.svelte.ts";
  import type { Notices } from "../notices.svelte.ts";
  import Confirm from "../ui/Confirm.svelte";
  import IconButton from "../ui/IconButton.svelte";
  import { ago } from "./ago.ts";
  import Pairing from "./Pairing.svelte";

  interface Props {
    backend: Backend;
    devices: DevicesView;
    notices: Notices;
    onclose: () => void;
  }

  const { backend, devices, notices, onclose }: Props = $props();

  /** How often the page writes the times again, while it is open. */
  const CLOCK_MS = 30_000;
  /** The longest name that the app stores. */
  const LONGEST_NAME = 60;

  let toRemove = $state.raw<Device | null>(null);
  let now = $state(Date.now());

  const view = $derived(devices.state);

  function explain(reason: unknown): void {
    notices.explain(reason);
  }

  $effect(() => {
    const clock = setInterval(() => {
      now = Date.now();
    }, CLOCK_MS);
    return () => {
      clearInterval(clock);
    };
  });

  /** What the last exchange with a device was. */
  function stateOf({ is_working: isWorking, synced }: Device): string {
    if (isWorking) return t("devices.working");
    if (synced === null) return t("devices.never");
    const when = ago(synced, now, current.language);
    return when === null ? t("devices.justNow") : t("devices.synced", { when });
  }

  function rename(input: HTMLInputElement): void {
    const name = input.value.trim();
    if (name === "") input.value = view?.name ?? "";
    else backend.renameDevice(name).catch(explain);
  }

  function remove(): void {
    if (toRemove) backend.removeDevice(toRemove.id).catch(explain);
    toRemove = null;
  }
</script>

<main>
  <header>
    <IconButton icon={ArrowLeft} label={t("action.back")} onclick={onclose} />
    <h1>{t("devices.title")}</h1>
  </header>

  {#if view}
    <div role="status">
      {#if view.is_off}<p class="notice">{t("devices.off")}</p>{/if}
      {#if view.is_deaf}<p class="notice">{t("devices.deaf")}</p>{/if}
      {#if view.trouble}<p class="notice">{t(`devices.trouble.${view.trouble}`)}</p>{/if}
    </div>

    {#if view.devices.length > 0}
      <ul>
        {#each view.devices as device (device.id)}
          <li>
            <div>
              <p class="name">{device.name}</p>
              <p class="soft">{stateOf(device)}</p>
              {#if device.trouble}
                <p class="trouble">{t(`devices.trouble.${device.trouble}`)}</p>
              {/if}
            </div>
            <IconButton
              icon={X}
              label={`${t("action.remove")}: ${device.name}`}
              onclick={() => {
                toRemove = device;
              }}
            />
          </li>
        {/each}
      </ul>
      <button
        type="button"
        class="link"
        onclick={() => {
          backend.lookForDevices().catch(explain);
        }}
      >
        <Refresh size={14} />{t("devices.look")}
      </button>
    {/if}

    {#if !view.is_off}
      <Pairing {backend} {view} onfail={explain} />

      <label class="own">
        <span>{t("devices.name")}</span>
        <input
          type="text"
          maxlength={LONGEST_NAME}
          value={view.name}
          onchange={(event) => {
            rename(event.currentTarget);
          }}
        />
      </label>
    {/if}
  {/if}
</main>

{#if toRemove}
  <Confirm
    title={t("devices.removeTitle", { name: toRemove.name })}
    text={t("devices.removeText")}
    action={t("action.remove")}
    onclose={() => {
      toRemove = null;
    }}
    onconfirm={remove}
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

  p {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .notice {
    margin-bottom: 16px;
    padding: 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--surface-raised);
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
    gap: 8px;
    padding: 10px 4px 10px 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--surface-raised);
  }

  li + li {
    margin-top: 8px;
  }

  li > div {
    display: grid;
    gap: 2px;
    min-width: 0;
  }

  .name {
    font-weight: 600;
  }

  .soft {
    color: var(--text-soft);
    font-size: 13px;
    font-variant-numeric: tabular-nums;
  }

  .trouble {
    font-size: 14px;
  }

  .link {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: var(--control);
    padding: 0;
    border: 0;
    background: none;
    color: var(--accent);
    font-size: 13px;
  }

  .own {
    display: grid;
    gap: 6px;
    max-width: 360px;
    margin-top: 32px;
  }

  .own span {
    color: var(--text-soft);
    font-size: 13px;
  }

  input {
    min-height: var(--control);
    padding: 0 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--surface-raised);
  }
</style>
