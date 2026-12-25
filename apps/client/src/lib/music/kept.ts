import type { Kept } from "../backend/player.ts";
import { t } from "../i18n/index.svelte.ts";

/**
 * Names a track that the person keeps, and says when this device does not have it.
 *
 * @param kept - The track.
 */
export function nameOfKept({ title, is_here: isHere }: Kept): string {
  if (title === null) return t("player.keptUnknown");
  return isHere ? title : t("player.keptAway", { title });
}
