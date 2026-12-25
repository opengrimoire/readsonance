<script lang="ts">
  import type { Chapter } from "../backend/types.ts";

  interface Props {
    chapters: readonly Chapter[];
    /** The index of the chapter on the screen, or -1. */
    current: number;
    onopen: (chapter: Chapter) => void;
  }

  const { chapters, current, onopen }: Props = $props();

  function showCurrent(list: HTMLElement): void {
    list.querySelector("[aria-current]")?.scrollIntoView({ block: "center" });
  }
</script>

<ol {@attach showCurrent}>
  {#each chapters as chapter, index (index)}
    <li>
      <button
        type="button"
        style:--depth={chapter.depth}
        aria-current={index === current ? "location" : undefined}
        onclick={() => {
          onopen(chapter);
        }}
      >
        {chapter.title}
      </button>
    </li>
  {/each}
</ol>

<style>
  ol {
    margin: 0;
    padding: 0 8px 16px;
    list-style: none;
  }

  button {
    display: block;
    width: 100%;
    padding: 9px 12px 9px calc(12px + var(--depth) * 16px);
    border: 0;
    border-radius: var(--radius);
    background: none;
    text-align: left;
    overflow-wrap: anywhere;
  }

  button:hover {
    background: var(--surface-sunken);
  }

  button[aria-current] {
    color: var(--accent);
    font-weight: 600;
  }
</style>
