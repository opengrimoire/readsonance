import type { Aspect, Player, Reason } from "../backend/player.ts";
import { current, t } from "../i18n/index.svelte.ts";

/** The most things that a sentence names. */
const MOST_ASPECTS = 4;

function lower(text: string): string {
  return text.toLocaleLowerCase(current.language);
}

/** One word for something that a track shares with a scene, or `null` when it says nothing. */
function wordOf(aspect: Aspect): string | null {
  switch (aspect.kind) {
    case "mood":
    case "energy":
    case "tension":
      // A middle level is true for most scenes.
      return aspect.tag === "middle" ? null : t(`reason.${aspect.kind}.${aspect.tag}`);
    case "function":
      return lower(t(`tags.functions.${aspect.tag}`));
    case "setting":
      return lower(t(`tags.settings.${aspect.tag}`));
    case "color":
      return t(`reason.color.${aspect.tag}`);
  }
}

/**
 * Says in one sentence why a track plays.
 *
 * @param reasons - The reasons, the most important one first.
 * @param theme - The character whose theme the track belongs to, when the person knows them.
 */
export function explainReasons(reasons: readonly Reason[], theme: string | null): string {
  for (const reason of reasons) {
    switch (reason.why) {
      case "theme": {
        const version = t(`characters.version.${reason.what}`);
        return theme === null
          ? t("reason.themeUnnamed", { version })
          : t("reason.theme", { name: theme, version });
      }
      case "listen":
      case "scene-lock":
      case "book-lock":
      case "stand-in":
      case "loop":
      case "to-its-end":
      case "only-this-fits":
        return t(`reason.${reason.why}`);
    }
  }
  const words = reasons.flatMap((reason) =>
    reason.why === "fits" ? (wordOf(reason.what) ?? []) : [],
  );
  const others = reasons.flatMap((reason) =>
    reason.why === "same-soundtrack" || reason.why === "peak-in-time"
      ? t(`reason.${reason.why}`)
      : [],
  );
  const list = [...words.slice(0, MOST_ASPECTS), ...others];
  return list.length > 0 ? t("reason.fits", { list: list.join(", ") }) : t("reason.fitsOnly");
}

/**
 * Says in one sentence what the player does, and why.
 *
 * @param player - What the player says.
 */
export function explainPlayer({ status, book, theme }: Player): string {
  switch (status.state) {
    case "off":
      return "";
    case "waiting":
      return status.silence === "no-tracks" && book?.style
        ? t("player.silence.style")
        : t(`player.silence.${status.silence}`);
    case "unavailable":
      return t(`player.trouble.${status.trouble}`);
    case "paused":
      return explainReasons(status.reasons, theme);
    case "playing":
    case "planned":
      if (status.sound !== "sounding") return t(`player.sound.${status.sound}`);
      return status.state === "planned"
        ? t("player.planned")
        : explainReasons(status.reasons, theme);
  }
}

/**
 * Says whether the person chose the track for this place, so another one cannot follow it.
 *
 * @param reasons - Why the track plays.
 */
export function isLocked(reasons: readonly Reason[]): boolean {
  return reasons.some(({ why }) => why === "scene-lock" || why === "book-lock");
}
