<script lang="ts">
  import Settings from "@lucide/svelte/icons/settings-2";

  import type { Backend, BrowserKind } from "../backend/types.ts";
  import { t } from "../i18n/index.svelte.ts";
  import Button from "../ui/Button.svelte";
  import Choice from "../ui/Choice.svelte";
  import CopyText from "../ui/CopyText.svelte";
  import IconButton from "../ui/IconButton.svelte";
  import { YoutubeView } from "../youtube.svelte.ts";

  interface Props {
    backend: Backend;
    onfail: (reason: unknown) => void;
  }

  const { backend, onfail }: Props = $props();

  /** The page with the extensions of each browser. Another program cannot open it. */
  const PAGES: Readonly<Record<BrowserKind, string>> = {
    brave: "brave://extensions",
    chrome: "chrome://extensions",
    chromium: "chrome://extensions",
    edge: "edge://extensions",
  };

  // The backend is the same one while the app runs.
  // svelte-ignore state_referenced_locally
  const youtube = new YoutubeView(backend, onfail);
  $effect(() => youtube.follow());

  let isOpen = $state(false);

  const overview = $derived(youtube.overview);
  const usable = $derived(overview?.browsers.filter(({ access }) => access !== "closed") ?? []);
  const closed = $derived(overview?.browsers.filter(({ access }) => access === "closed") ?? []);
  const chosen = $derived(usable.find(({ kind }) => kind === overview?.chosen));
  /** The steps show the button, so the answer goes next to it. */
  const isStepping = $derived(isOpen && chosen !== undefined && !youtube.isSetUp);
  const page = $derived(chosen ? PAGES[chosen.kind] : "");
  const stateText = $derived.by(() => {
    if (youtube.status === "idle") return chosen && youtube.isSetUp ? chosen.name : "";
    return t(`youtube.${youtube.status}`, { page });
  });
</script>

{#snippet start(kind: "normal" | "main")}
  <Button {kind} disabled={youtube.status === "waiting"} onclick={youtube.start}>
    {t("youtube.start")}
  </Button>
{/snippet}

{#snippet answer()}
  <p class="state" role="status">{stateText}</p>
{/snippet}

{#if overview}
  <section>
    <div class="head">
      <h2>YouTube</h2>
      {#if !isStepping}{@render answer()}{/if}
      {#if chosen && youtube.isSetUp}
        {#if youtube.status !== "connected"}{@render start("normal")}{/if}
        <IconButton
          icon={Settings}
          label={t("youtube.setup")}
          pressed={isOpen}
          onclick={() => {
            isOpen = !isOpen;
          }}
        />
      {:else if !isOpen}
        <Button
          onclick={() => {
            isOpen = true;
          }}
        >
          {t("youtube.setup")}
        </Button>
      {/if}
    </div>

    {#if isOpen}
      <ol>
        <li>
          {#if usable.length > 0}
            <Choice
              label={t("youtube.browser")}
              options={usable.map(({ kind, name }) => ({ value: kind, label: name }))}
              value={chosen?.kind ?? null}
              onchange={youtube.choose}
            />
          {:else}
            <p>{t("youtube.noBrowser")}</p>
          {/if}
          {#each closed as browser (browser.kind)}
            <p class="soft">{t("youtube.closed", { name: browser.name })}</p>
          {/each}
        </li>
        {#if chosen}
          <li>
            <p>{t("youtube.page", { name: chosen.name })}</p>
            <CopyText text={page} {onfail} />
          </li>
          <li>
            <p>{t("youtube.load")}</p>
            <CopyText text={overview.folder} {onfail} />
            <button type="button" class="link" onclick={youtube.showFolder}>
              {t("youtube.folder")}
            </button>
          </li>
          {#if !youtube.isSetUp}
            <li>
              {@render start("main")}
              {@render answer()}
            </li>
          {/if}
        {/if}
      </ol>
    {/if}
  </section>
{/if}

<style>
  section {
    margin: 16px 0;
    padding: 8px 8px 8px 16px;
    border: 1px solid var(--line);
    border-radius: 12px;
    background: var(--surface-raised);
  }

  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 12px;
  }

  h2 {
    margin: 0;
    font-size: 16px;
  }

  p {
    margin: 0;
    font-size: 14px;
  }

  .state {
    flex: 1 1 200px;
    color: var(--text-soft);
    font-size: 13px;
  }

  .soft {
    color: var(--text-soft);
    font-size: 13px;
  }

  ol {
    display: grid;
    gap: 20px;
    margin: 12px 0 8px;
    padding: 0 8px 0 0;
    counter-reset: step;
    list-style: none;
  }

  li {
    position: relative;
    padding-left: 24px;
    counter-increment: step;
  }

  li > :global(:not(:first-child)) {
    margin-top: 8px;
  }

  li::before {
    position: absolute;
    left: 0;
    content: counter(step) ".";
    font-size: 14px;
    color: var(--text-soft);
    font-variant-numeric: tabular-nums;
  }

  .link {
    padding: 4px 0;
    border: 0;
    background: none;
    color: var(--accent);
    font-size: 13px;
  }
</style>
