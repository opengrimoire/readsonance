/**
 * Everything that depends on how YouTube builds its page. When YouTube changes, only this file
 * changes. A page without these parts gives nothing, and the player then ends the session.
 */
import { videoIn } from "./address.ts";

const PLAYER = "#movie_player";
const AD = ["ad-showing", "ad-interrupting"];
const ERROR = ".ytp-error";
const UNAVAILABLE = "ytd-watch-flexy[player-unavailable]";

/** The video element of the player. Small previews in lists are not part of it. */
export function findVideo(): HTMLVideoElement | null {
  return document.querySelector<HTMLVideoElement>(`${PLAYER} video`);
}

/** Whether an ad shows. An ad can use the same element as the video. */
export function isAdShowing(): boolean {
  const player = document.querySelector(PLAYER);
  return player !== null && AD.some((name) => player.classList.contains(name));
}

/** What the page says is wrong with the video. */
export function findProblem(): "unavailable" | "failed" | undefined {
  if (navigator.onLine && document.querySelector(UNAVAILABLE)) return "unavailable";
  return document.querySelector(`${PLAYER} ${ERROR}`)?.checkVisibility() ? "failed" : undefined;
}

/** The video that the page is about. */
export function currentVideo(): string | undefined {
  return videoIn(location.href);
}

/** The title of the video, without the count of notifications and the name of the site. */
export function currentTitle(): string {
  return document.title
    .replace(/^\(\d+\+?\) /, "")
    .replace(/ - YouTube$/, "")
    .trim();
}

/** The page inside YouTube, without the parts of the address that say nothing about it. */
export function currentPlace(): string {
  return `${location.pathname} ${currentVideo() ?? ""}`;
}

/** Calls back when an ad can start or end. */
export function watchAds(changed: () => void): () => void {
  const player = document.querySelector(PLAYER);
  if (!player) return () => undefined;
  const observer = new MutationObserver(changed);
  observer.observe(player, { attributeFilter: ["class"] });
  return () => {
    observer.disconnect();
  };
}
