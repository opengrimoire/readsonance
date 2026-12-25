<script lang="ts">
  import { t } from "../i18n/index.svelte.ts";
  import type { NumberName, ReadingStyle } from "../reader/style.ts";
  import { FLOWS, FONTS, limitNumber, NUMBERS, THEMES } from "../reader/style.ts";
  import Choice from "../ui/Choice.svelte";
  import Stepper from "../ui/Stepper.svelte";

  interface Props {
    style: ReadingStyle;
    onchange: (change: Partial<ReadingStyle>) => void;
  }

  const { style, onchange }: Props = $props();

  function percent(value: number): string {
    return t("reader.percent", { percent: value });
  }

  function change(name: NumberName, value: number): void {
    onchange({ [name]: limitNumber(name, value) });
  }
</script>

<div>
  <Choice
    label={t("style.theme")}
    options={THEMES.map((value) => ({ value, label: t(`style.theme.${value}`) }))}
    value={style.theme}
    onchange={(theme) => {
      onchange({ theme });
    }}
  />
  <Choice
    label={t("style.font")}
    options={FONTS.map((value) => ({ value, label: t(`style.font.${value}`) }))}
    value={style.font}
    onchange={(font) => {
      onchange({ font });
    }}
  />
  <Choice
    label={t("style.flow")}
    options={FLOWS.map((value) => ({ value, label: t(`style.flow.${value}`) }))}
    value={style.flow}
    onchange={(flow) => {
      onchange({ flow });
    }}
  />
  <section>
    <Stepper
      label={t("style.size")}
      limits={NUMBERS.size}
      value={style.size}
      format={percent}
      onchange={(value) => {
        change("size", value);
      }}
    />
    <Stepper
      label={t("style.lineHeight")}
      limits={NUMBERS.lineHeight}
      value={style.lineHeight}
      format={percent}
      onchange={(value) => {
        change("lineHeight", value);
      }}
    />
    <Stepper
      label={t("style.lineLength")}
      limits={NUMBERS.lineLength}
      value={style.lineLength}
      format={String}
      onchange={(value) => {
        change("lineLength", value);
      }}
    />
    <label>
      <span>{t("style.justify")}</span>
      <input
        type="checkbox"
        checked={style.justify}
        onchange={(event) => {
          onchange({ justify: event.currentTarget.checked });
        }}
      />
    </label>
  </section>
</div>

<style>
  div {
    display: grid;
    gap: 18px;
    padding: 0 16px 16px;
  }

  section {
    display: grid;
    gap: 2px;
  }

  label {
    display: flex;
    align-items: center;
    justify-content: space-between;
    min-height: var(--control);
    cursor: pointer;
  }

  input {
    width: 18px;
    height: 18px;
    margin: 0 11px;
    accent-color: var(--accent);
  }
</style>
