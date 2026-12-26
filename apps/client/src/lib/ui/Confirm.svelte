<script lang="ts">
  import { t } from "../i18n/index.svelte.ts";
  import Button from "./Button.svelte";

  interface Props {
    title: string;
    text: string;
    /** The name of the action that the person confirms. */
    action: string;
    onconfirm: () => void;
    onclose: () => void;
  }

  const { title, text, action, onconfirm, onclose }: Props = $props();
  const id = $props.id();

  function show(dialog: HTMLDialogElement): void {
    dialog.showModal();
  }
</script>

<dialog {@attach show} {onclose} aria-labelledby="{id}-title" aria-describedby="{id}-text">
  <h2 id="{id}-title">{title}</h2>
  <p id="{id}-text">{text}</p>
  <div>
    <Button onclick={onclose}>{t("action.cancel")}</Button>
    <Button kind="danger" onclick={onconfirm}>{action}</Button>
  </div>
</dialog>

<style>
  dialog {
    width: min(420px, calc(100vw - 32px));
    padding: 24px;
    border: 1px solid var(--line);
    border-radius: 12px;
    background: var(--surface-raised);
    color: var(--text);
    box-shadow: var(--shadow);
  }

  dialog::backdrop {
    background: rgb(0 0 0 / 35%);
  }

  h2 {
    margin: 0 0 8px;
    font-size: 18px;
    overflow-wrap: anywhere;
  }

  p {
    margin: 0 0 20px;
    color: var(--text-soft);
  }

  div {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
</style>
