import type { PlaceElsewhere } from "../backend/devices.ts";
import type { Locator } from "../reader/locator.ts";
import { isBefore } from "../reader/progress.ts";

/**
 * Says whether to ask the person if they want to go to their place on another device.
 *
 * @param further - The place on the other device.
 * @param end - The end of what is on the screen.
 * @param declined - The last place that the person did not want.
 */
export function isWorthAsking(
  { place }: PlaceElsewhere,
  end: Locator,
  declined: Locator | null,
): boolean {
  return isBefore(end, place) && (declined === null || isBefore(declined, place));
}
