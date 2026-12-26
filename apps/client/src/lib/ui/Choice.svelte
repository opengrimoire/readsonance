<script lang="ts" generics="Value extends string">
  import Group from "./Group.svelte";

  interface Props {
    /** What the choice is about. */
    label: string;
    options: readonly { readonly value: Value; readonly label: string }[];
    /** The choice now, or `null` when there is none. */
    value: Value | null;
    onchange: (value: Value) => void;
    /** Goes back to the choice of the app. */
    onreset?: (() => void) | undefined;
  }

  const { label, options, value, onchange, onreset }: Props = $props();
  const group = $props.id();
</script>

<Group {label} {onreset}>
  <div>
    {#each options as option (option.value)}
      <label>
        <input
          type="radio"
          name={group}
          checked={option.value === value}
          onchange={() => {
            onchange(option.value);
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
    padding: 3px;
    border-radius: var(--radius);
    background: var(--surface-sunken);
  }

  label {
    position: relative;
    flex: 1 1 80px;
    max-width: 100%;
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
    display: grid;
    place-items: center;
    height: 100%;
    padding: 7px 10px;
    border-radius: 6px;
    text-align: center;
    overflow-wrap: break-word;
  }

  input:checked + span {
    background: var(--surface-raised);
    box-shadow: 0 1px 3px rgb(0 0 0 / 16%);
    font-weight: 600;
  }

  input:focus-visible + span {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
</style>
