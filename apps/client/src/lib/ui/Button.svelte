<script lang="ts">
  import type { Snippet } from "svelte";

  interface Props {
    /** `main` is the action that the screen is for, and `danger` deletes something. */
    kind?: "normal" | "main" | "danger";
    disabled?: boolean;
    /** Whether the part that the button opens is open, for a button that opens one. */
    expanded?: boolean;
    onclick: () => void;
    children: Snippet;
  }

  const { kind = "normal", disabled = false, expanded, onclick, children }: Props = $props();
</script>

<button type="button" class={kind} {disabled} aria-expanded={expanded} {onclick}>
  {@render children()}
</button>

<style>
  button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    min-height: var(--control);
    padding: 0 16px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--surface-raised);
    white-space: nowrap;
  }

  button:hover:not(:disabled) {
    border-color: var(--text-soft);
  }

  button:disabled {
    opacity: 0.5;
    cursor: default;
  }

  .main {
    border-color: transparent;
    background: var(--accent);
    color: var(--accent-text);
    font-weight: 600;
  }

  .main:hover:not(:disabled) {
    border-color: transparent;
    background: color-mix(in srgb, var(--accent) 88%, var(--text));
  }

  .danger {
    color: var(--danger);
  }
</style>
