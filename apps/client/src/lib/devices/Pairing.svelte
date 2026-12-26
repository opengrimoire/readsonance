<script lang="ts">
  import type { DevicesState } from "../backend/devices.ts";
  import type { Backend } from "../backend/types.ts";
  import { current, t } from "../i18n/index.svelte.ts";
  import Button from "../ui/Button.svelte";
  import CopyText from "../ui/CopyText.svelte";
  import CodePicture from "./CodePicture.svelte";

  interface Props {
    backend: Backend;
    view: DevicesState;
    onfail: (reason: unknown) => void;
  }

  const { backend, view, onfail }: Props = $props();

  /** A code has 16 characters. The person can type spaces between them. */
  const LONGEST_CODE = 40;
  /** An address of the local network with its port. */
  const LONGEST_ADDRESS = 21;

  let code = $state("");
  let address = $state("");
  let wasSearching = false;

  const isSearching = $derived(view.pairing.state === "searching");
  /** Some networks keep devices apart, so the address is the way that is left. */
  const isNotFound = $derived(
    view.pairing.state === "failed" &&
      (view.pairing.trouble === "not-found" || view.pairing.trouble === "away"),
  );
  const canPair = $derived(code.trim() !== "" && !isSearching);

  $effect(() => {
    // Nothing is left to type after it worked.
    if (wasSearching && view.pairing.state === "none") {
      code = "";
      address = "";
    }
    wasSearching = isSearching;
  });

  function timeOf(moment: number): string {
    return new Intl.DateTimeFormat(current.language, { timeStyle: "short" }).format(moment);
  }

  function pair(event: SubmitEvent): void {
    event.preventDefault();
    if (canPair) backend.pairDevice(code, address.trim() || null).catch(onfail);
  }
</script>

<section aria-labelledby="pairing">
  <h2 id="pairing">{t("devices.pair")}</h2>

  {#if view.invitation}
    {const invitation = $derived(view.invitation)}
    <div class="invitation">
      <CodePicture cells={invitation.code.picture} />
      <div class="steps">
        <p>{t("devices.enterThere", { time: timeOf(invitation.ends) })}</p>
        <p class="code">{invitation.code.text}</p>
        {#if invitation.firewall}
          <p>{t("devices.firewall")}</p>
          <CopyText text={invitation.firewall} {onfail} />
        {/if}
        {#if invitation.addresses.length > 0}
          <details>
            <summary>{t("devices.notFound")}</summary>
            <p>{t("devices.useAddress")}</p>
            {#each invitation.addresses as own (own)}
              <CopyText text={own} {onfail} />
            {/each}
          </details>
        {/if}
        <Button
          onclick={() => {
            backend.stopInviting().catch(onfail);
          }}
        >
          {t("devices.hideCode")}
        </Button>
      </div>
    </div>
  {:else}
    <Button
      kind={view.devices.length === 0 ? "main" : "normal"}
      onclick={() => {
        backend.inviteDevice().catch(onfail);
      }}
    >
      {t("devices.showCode")}
    </Button>
  {/if}

  <form onsubmit={pair}>
    <label>
      <span>{t("devices.code")}</span>
      <input
        type="text"
        class="typed"
        autocomplete="off"
        autocapitalize="characters"
        spellcheck="false"
        maxlength={LONGEST_CODE}
        bind:value={code}
      />
    </label>
    {#if isNotFound || address !== ""}
      <label>
        <span>{t("devices.address")}</span>
        <input
          type="text"
          autocomplete="off"
          spellcheck="false"
          maxlength={LONGEST_ADDRESS}
          placeholder="192.168.1.20"
          bind:value={address}
        />
      </label>
    {/if}
    <button type="submit" disabled={!canPair}>{t("devices.pairAction")}</button>
    <p role="status">
      {#if view.pairing.state === "failed"}
        {t(`devices.trouble.${view.pairing.trouble}`)}
      {:else if isSearching}
        {t("devices.searching")}
      {/if}
    </p>
  </form>
</section>

<style>
  section {
    margin-top: 32px;
  }

  h2 {
    margin: 0 0 12px;
    font-size: 16px;
  }

  p {
    margin: 0;
    font-size: 14px;
  }

  .invitation {
    display: flex;
    flex-wrap: wrap;
    gap: 20px;
    padding: 16px;
    border: 1px solid var(--line);
    border-radius: 12px;
    background: var(--surface-raised);
  }

  .steps {
    display: grid;
    flex: 1 1 260px;
    align-content: start;
    justify-items: start;
    gap: 10px;
    min-width: 0;
  }

  .steps > :global(div),
  details {
    width: 100%;
  }

  .code {
    font-family: ui-monospace, monospace;
    font-size: 20px;
    font-weight: 600;
    letter-spacing: 0.04em;
    user-select: all;
  }

  summary {
    width: fit-content;
    font-size: 14px;
    cursor: pointer;
  }

  details p {
    margin: 8px 0;
  }

  form {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    gap: 12px;
    margin-top: 20px;
  }

  label {
    display: grid;
    flex: 1 1 200px;
    gap: 6px;
  }

  label span {
    color: var(--text-soft);
    font-size: 13px;
  }

  input {
    width: 100%;
    min-height: var(--control);
    padding: 0 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--surface-raised);
  }

  .typed {
    text-transform: uppercase;
  }

  form button {
    min-height: var(--control);
    padding: 0 16px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--surface-raised);
  }

  form button:disabled {
    opacity: 0.5;
  }

  form p {
    flex-basis: 100%;
    min-height: 20px;
  }
</style>
