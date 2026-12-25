<script lang="ts">
  import type { LevelName, SceneCorrection, SharedDimension } from "../backend/tags.ts";
  import { COLORS, FUNCTIONS, levelOf, SETTINGS, stepOf, STEPS } from "../backend/tags.ts";
  import type { SceneTags } from "../backend/scenes.ts";
  import { t } from "../i18n/index.svelte.ts";
  import Chips from "../ui/Chips.svelte";
  import Choice from "../ui/Choice.svelte";

  interface Props {
    /** The tags of a scene, or the same ones of a track. */
    tags: SceneTags;
    /** The name of the list of functions. */
    functions: string;
    oncorrect: (correction: SceneCorrection) => void;
  }

  const { tags, functions, oncorrect }: Props = $props();

  const LEVELS: readonly LevelName[] = ["mood", "energy", "tension"];

  /** What goes back to the choice of the app, only when the person changed it. */
  function resetOf(field: SharedDimension): (() => void) | undefined {
    if (!tags[field].chosen) return undefined;
    return () => {
      oncorrect({ field, value: null });
    };
  }
</script>

{#each LEVELS as field (field)}
  <Choice
    label={t(`tags.${field}`)}
    options={STEPS.map((value) => ({ value, label: t(`tags.${field}.${value}`) }))}
    value={stepOf(field, tags[field].value)}
    onchange={(step) => {
      oncorrect({ field, value: levelOf(field, step) });
    }}
    onreset={resetOf(field)}
  />
{/each}
<Chips
  label={functions}
  options={FUNCTIONS.map((value) => ({ value, label: t(`tags.functions.${value}`) }))}
  values={tags.functions.value}
  onchange={(value) => {
    oncorrect({ field: "functions", value });
  }}
  onreset={resetOf("functions")}
/>
<Chips
  label={t("tags.settings")}
  options={SETTINGS.map((value) => ({ value, label: t(`tags.settings.${value}`) }))}
  values={tags.settings.value}
  onchange={(value) => {
    oncorrect({ field: "settings", value });
  }}
  onreset={resetOf("settings")}
/>
<Chips
  label={t("tags.colors")}
  options={COLORS.map((value) => ({ value, label: t(`tags.colors.${value}`) }))}
  values={tags.colors.value}
  onchange={(value) => {
    oncorrect({ field: "colors", value });
  }}
  onreset={resetOf("colors")}
/>
