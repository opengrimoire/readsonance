<script lang="ts">
  import type { Backend, BookEntry } from "../backend/types.ts";
  import { t } from "../i18n/index.svelte.ts";

  const { backend, book }: { backend: Backend; book: BookEntry } = $props();

  let address = $state<string | null>(null);

  $effect(() => {
    if (!book.cover) return;
    let isCurrent = true;
    let created: string | null = null;
    backend
      .cover(book.id)
      .then((image) => {
        if (!image || !isCurrent) return;
        created = URL.createObjectURL(image);
        address = created;
      })
      .catch((reason: unknown) => {
        // The title stays in its place, so the person loses nothing.
        console.error(reason);
      });
    return () => {
      isCurrent = false;
      if (created) URL.revokeObjectURL(created);
    };
  });

  /** A color for the books without a cover, always the same one for a book. */
  const hue = $derived(
    Array.from(book.id).reduce((sum, character) => (sum * 31 + character.charCodeAt(0)) % 360, 0),
  );
</script>

{#if address}
  <img
    src={address}
    alt=""
    onerror={() => {
      address = null;
    }}
  />
{:else}
  <!-- The name of the button already has these texts. -->
  <div style:--hue={hue} aria-hidden="true">
    <strong>{book.title ?? t("library.unknownTitle")}</strong>
    <span>{book.authors.join(", ")}</span>
  </div>
{/if}

<style>
  img,
  div {
    display: block;
    width: 100%;
    height: 100%;
  }

  img {
    object-fit: cover;
  }

  div {
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    gap: 12px;
    padding: 16px 14px 14px 20px;
    border-left: 6px solid hsl(var(--hue) 30% 24%);
    background: hsl(var(--hue) 28% 34%);
    color: hsl(var(--hue) 30% 94%);
    text-align: left;
    overflow: hidden;
  }

  strong {
    display: -webkit-box;
    overflow: hidden;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 6;
    line-clamp: 6;
    font:
      600 17px/1.25 "Iowan Old Style",
      "Palatino Linotype",
      Palatino,
      "Noto Serif",
      Georgia,
      serif;
    overflow-wrap: anywhere;
  }

  span {
    overflow: hidden;
    font-size: 12px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
