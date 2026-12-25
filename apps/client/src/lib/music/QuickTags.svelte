<script lang="ts">
  import { FUNCTIONS, VOCALS } from "../backend/tags.ts";
  import type { Backend } from "../backend/types.ts";
  import { t } from "../i18n/index.svelte.ts";
  import Chips from "../ui/Chips.svelte";
  import Choice from "../ui/Choice.svelte";
  import { TagsView } from "./tags.svelte.ts";

  interface Props {
    backend: Backend;
    /** The ID of the track. */
    track: string;
    onfail: (reason: unknown) => void;
  }

  const { backend, track, onfail }: Props = $props();

  // The backend is the same one while the app runs.
  // svelte-ignore state_referenced_locally
  const tags = new TagsView(backend, () => [track], onfail);
  $effect(() => tags.follow());
</script>

{#if tags.shown}
  <Chips
    label={t("tags.functions")}
    options={FUNCTIONS.map((value) => ({ value, label: t(`tags.functions.${value}`) }))}
    values={tags.shown.functions.value}
    onchange={(value) => {
      tags.correct({ field: "functions", value });
    }}
  />
  <Choice
    label={t("tags.vocals")}
    options={VOCALS.map((value) => ({ value, label: t(`tags.vocals.${value}`) }))}
    value={tags.shown.vocals.value}
    onchange={(value) => {
      tags.correct({ field: "vocals", value });
    }}
  />
{/if}
