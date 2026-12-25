<script lang="ts">
  import { t } from "../i18n/index.svelte.ts";

  interface Props {
    /** Rows of cells, where `true` is dark. */
    cells: readonly (readonly boolean[])[];
  }

  const { cells }: Props = $props();

  /** The empty cells that a camera needs around a code. */
  const MARGIN = 4;

  const side = $derived(cells.length + 2 * MARGIN);
  const path = $derived(
    cells
      .flatMap((row, y) =>
        row.map((isDark, x) =>
          isDark ? `M${String(x + MARGIN)} ${String(y + MARGIN)}h1v1h-1z` : "",
        ),
      )
      .join(""),
  );
</script>

<svg
  viewBox="0 0 {side} {side}"
  role="img"
  aria-label={t("devices.picture")}
  shape-rendering="crispEdges"
>
  <rect width={side} height={side} fill="white" />
  <path d={path} fill="black" />
</svg>

<style>
  /* A camera reads dark cells on a light surface, in every theme. */
  svg {
    display: block;
    width: min(240px, 100%);
    border-radius: var(--radius);
  }
</style>
