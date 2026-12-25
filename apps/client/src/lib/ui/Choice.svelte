<script lang="ts" generics="Value extends string">
  interface Props {
    /** What the choice is about. */
    label: string;
    options: readonly { readonly value: Value; readonly label: string }[];
    value: Value;
    onchange: (value: Value) => void;
  }

  const { label, options, value, onchange }: Props = $props();
  const group = $props.id();
</script>

<fieldset>
  <legend>{label}</legend>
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
</fieldset>

<style>
  fieldset {
    margin: 0;
    padding: 0;
    border: 0;
    min-width: 0;
  }

  legend {
    padding: 0 0 6px;
    color: var(--text-soft);
    font-size: 13px;
  }

  div {
    display: flex;
    padding: 3px;
    border-radius: var(--radius);
    background: var(--surface-sunken);
  }

  label {
    position: relative;
    flex: 1;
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
    padding: 7px 10px;
    border-radius: 6px;
    text-align: center;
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
