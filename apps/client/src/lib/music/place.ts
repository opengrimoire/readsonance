import type { MusicPlace } from "../backend/player.ts";
import { t } from "../i18n/index.svelte.ts";

/**
 * Says what the person must know about where the music plays.
 *
 * @param place - Where the music plays.
 * @param nameOf - Gives the name of a device.
 * @returns A sentence, or `null` when the music plays where the person wants it.
 */
export function explainPlace(place: MusicPlace, nameOf: (device: string) => string): string | null {
  switch (place.state) {
    case "joining":
      return t("playOn.joining", { name: nameOf(place.device) });
    case "there":
      return place.is_connected ? null : t("playOn.broken", { name: nameOf(place.device) });
    case "serving":
      return t("playOn.serving", { name: nameOf(place.device) });
    case "here": {
      if (!place.notice) return null;
      const { device, why } = place.notice;
      const name = nameOf(device);
      return why.kind === "failed"
        ? `${t("playOn.failed", { name })} ${t(`devices.trouble.${why.trouble}`)}`
        : t(`playOn.${why.kind}`, { name });
    }
  }
}
