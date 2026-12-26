<script lang="ts">
  import type { Component } from "svelte";

  interface Props {
    /** The icon, from the Lucide set. */
    icon: Component<{ size?: number }>;
    /** What the button does. It is also the tooltip. */
    label: string;
    /** Whether what it opens is open now. */
    pressed?: boolean;
    disabled?: boolean;
    onclick: (event: MouseEvent) => void;
  }

  const { icon: Icon, label, pressed, disabled = false, onclick }: Props = $props();
</script>

<button type="button" aria-label={label} title={label} aria-pressed={pressed} {disabled} {onclick}>
  <Icon size={20} />
</button>

<style>
  button {
    display: grid;
    place-items: center;
    width: var(--control);
    height: var(--control);
    flex: none;
    padding: 0;
    border: 0;
    border-radius: var(--radius);
    background: none;
    color: var(--text-soft);
  }

  button:hover:not(:disabled) {
    background: var(--surface-sunken);
    color: var(--text);
  }

  button[aria-pressed="true"] {
    background: var(--surface-sunken);
    color: var(--accent);
  }

  button:disabled {
    opacity: 0.4;
    cursor: default;
  }
</style>
