<script lang="ts">
  import Minus from "@lucide/svelte/icons/minus";
  import Plus from "@lucide/svelte/icons/plus";

  import { t } from "../i18n/index.svelte.ts";
  import type { NumberChoice } from "../reader/style.ts";
  import IconButton from "./IconButton.svelte";

  interface Props {
    label: string;
    limits: NumberChoice;
    value: number;
    /** How to write the value. */
    format: (value: number) => string;
    onchange: (value: number) => void;
  }

  const { label, limits, value, format, onchange }: Props = $props();
</script>

<div role="group" aria-label={label}>
  <span>{label}</span>
  <IconButton
    icon={Minus}
    label={t("action.less")}
    disabled={value <= limits.min}
    onclick={() => {
      onchange(value - limits.step);
    }}
  />
  <output>{format(value)}</output>
  <IconButton
    icon={Plus}
    label={t("action.more")}
    disabled={value >= limits.max}
    onclick={() => {
      onchange(value + limits.step);
    }}
  />
</div>

<style>
  div {
    display: flex;
    align-items: center;
  }

  span {
    flex: 1;
  }

  output {
    min-width: 48px;
    text-align: center;
    font-variant-numeric: tabular-nums;
  }
</style>
