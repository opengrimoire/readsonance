<script lang="ts">
  import Button from "../ui/Button.svelte";

  interface Props {
    title: string;
    text: string;
    /** The name of the button that changes nothing. */
    no: string;
    yes: string;
    onno: () => void;
    onyes: () => void;
  }

  const { title, text, no, yes, onno, onyes }: Props = $props();
  const id = $props.id();
</script>

<section aria-labelledby="{id}-title">
  <h2 id="{id}-title">{title}</h2>
  <p>{text}</p>
  <div>
    <Button onclick={onno}>{no}</Button>
    <Button kind="main" onclick={onyes}>{yes}</Button>
  </div>
</section>

<style>
  section {
    position: absolute;
    z-index: 2;
    right: 16px;
    bottom: 44px;
    width: min(400px, calc(100% - 32px));
    padding: 20px;
    border: 1px solid var(--line);
    border-radius: 12px;
    background: var(--surface-raised);
    box-shadow: var(--shadow);
  }

  h2 {
    margin: 0 0 6px;
    font-size: 16px;
    overflow-wrap: anywhere;
  }

  p {
    margin: 0 0 16px;
    color: var(--text-soft);
    font-size: 14px;
  }

  div {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
</style>
