import { isVideo } from "./messages.ts";

const SITE = "https://www.youtube.com";

/** The address of a video at a time. */
export function addressOf(video: string, from: number): string {
  return `${SITE}/watch?v=${video}&t=${Math.floor(from)}s`;
}

/** The video in an address of YouTube. */
export function videoIn(address: string | undefined): string | undefined {
  if (address === undefined || !URL.canParse(address)) return undefined;
  const url = new URL(address);
  const video = url.searchParams.get("v");
  const isWatch = url.origin === SITE && url.pathname === "/watch";
  return isWatch && isVideo(video) ? video : undefined;
}
