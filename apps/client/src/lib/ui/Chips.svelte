<script lang="ts" generics="Value extends string">
  import Group from "./Group.svelte";

  interface Props {
    /** What the choices are about. */
    label: string;
    options: readonly { readonly value: Value; readonly label: string }[];
    values: readonly Value[];
    onchange: (values: readonly Value[]) => void;
    /** Goes back to the choices of the app. */
    onreset?: (() => void) | undefined;
  }

  const { label, options, values, onchange, onreset }: Props = $props();
</script>

<Group {label} {onreset}>
  <div>
    {#each options as option (option.value)}
      <label>
        <input
          type="checkbox"
          checked={values.includes(option.value)}
          onchange={(event) => {
            const others = values.filter((value) => value !== option.value);
            onchange(event.currentTarget.checked ? [...others, option.value] : others);
          }}
        />
        <span>{option.label}</span>
      </label>
    {/each}
  </div>
</Group>

<style>
  div {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  label {
    position: relative;
  }

  input {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    margin: 0;
    opacity: 0;
    cursor: pointer;
  }

  span {
    display: block;
    padding: 5px 12px;
    border: 1px solid var(--line);
    border-radius: 999px;
    font-size: 14px;
  }

  input:hover + span {
    border-color: var(--text-soft);
  }

  input:checked + span {
    border-color: transparent;
    background: var(--accent);
    color: var(--accent-text);
  }

  input:focus-visible + span {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
</style>
