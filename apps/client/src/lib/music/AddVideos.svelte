<script lang="ts">
  import X from "@lucide/svelte/icons/x";

  import type { NewVideo } from "../backend/types.ts";
  import { t } from "../i18n/index.svelte.ts";
  import Button from "../ui/Button.svelte";
  import IconButton from "../ui/IconButton.svelte";
  import { videosIn } from "./links.ts";

  interface Props {
    /** The videos that the person has already. */
    known: ReadonlySet<string>;
    /** Stores the videos. Without a "yes", the names stay on the screen. */
    onadd: (videos: readonly NewVideo[]) => Promise<boolean>;
  }

  const { known, onadd }: Props = $props();

  let link = $state("");
  let problem = $state("");
  let isAdding = $state(false);
  let videos = $state<{ readonly video: string; title: string }[]>([]);

  const isReady = $derived(!isAdding && videos.every(({ title }) => title.trim() !== ""));

  /** Asks for a name for each new video. Says whether the text had a video. */
  function read(text: string): boolean {
    const found = videosIn(text);
    const asked = new Set(videos.map(({ video }) => video));
    const news = found.videos.filter((video) => !known.has(video) && !asked.has(video));
    videos.push(...news.map((video) => ({ video, title: "" })));
    if (found.videos.length > 0) {
      problem = news.length > 0 ? "" : t("videos.known");
      link = "";
      return true;
    }
    if (found.hasPlaylist) problem = t("videos.playlist");
    return false;
  }

  async function add(): Promise<void> {
    if (!isReady) return;
    isAdding = true;
    if (await onadd(videos.map(({ video, title }) => ({ video, title: title.trim() })))) {
      videos = [];
    }
    isAdding = false;
  }

  function focusFirst(input: HTMLInputElement): void {
    if (input.value === "" && !input.closest("ul")?.contains(document.activeElement)) input.focus();
  }
</script>

<form
  onsubmit={(event) => {
    event.preventDefault();
    if (link.trim() !== "") {
      if (!read(link) && problem === "") problem = t("videos.notVideo");
    } else if (videos.length > 0) void add();
  }}
>
  <input
    type="text"
    inputmode="url"
    placeholder={t("videos.paste")}
    aria-label={t("videos.paste")}
    autocomplete="off"
    spellcheck="false"
    bind:value={link}
    oninput={() => {
      problem = "";
      read(link);
    }}
    onpaste={(event) => {
      // The field has one line, so it would join the links of several lines.
      const text = event.clipboardData?.getData("text/plain") ?? "";
      problem = "";
      if (read(text)) event.preventDefault();
    }}
  />
  <p role="alert">{problem}</p>
  {#if videos.length > 0}
    <ul>
      {#each videos as row, index (row.video)}
        <li>
          <span>youtu.be/{row.video}</span>
          <input
            type="text"
            placeholder={t("videos.name")}
            aria-label="{t('videos.name')}: {row.video}"
            maxlength="200"
            autocomplete="off"
            bind:value={row.title}
            {@attach focusFirst}
          />
          <IconButton
            icon={X}
            label="{t('action.remove')}: {row.video}"
            onclick={() => {
              videos.splice(index, 1);
            }}
          />
        </li>
      {/each}
    </ul>
    <Button
      kind="main"
      disabled={!isReady}
      onclick={() => {
        void add();
      }}
    >
      {t("videos.add")}
    </Button>
  {/if}
</form>

<style>
  form {
    display: grid;
    justify-items: start;
  }

  input {
    width: 100%;
    min-width: 0;
    min-height: var(--control);
    padding: 0 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--surface);
  }

  p {
    margin: 0;
    color: var(--danger);
    font-size: 13px;
  }

  p:not(:empty) {
    margin-top: 6px;
  }

  ul {
    display: grid;
    gap: 8px;
    width: 100%;
    margin: 12px 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: 2px 4px;
  }

  span {
    grid-column: 1 / -1;
    color: var(--text-soft);
    font-size: 13px;
  }
</style>
