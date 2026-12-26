/**
 * A false YouTube. The ID of a video says what the page does with it. It has the few parts of the
 * real page that `src/page.ts` knows, and it makes its own sound.
 */
export const VIDEOS = {
  long: "long-video-",
  other: "other-video",
  /** It ends after a few seconds, and then the page starts another one by itself. */
  short: "short-video",
  /** An ad plays first, in the same element. */
  ad: "ad-at-start",
  /** An ad plays in the middle. */
  middle: "ad-in-middl",
  /** It ends after a few seconds, and an ad plays before the page starts another one. */
  after: "ad-at-end--",
  unavailable: "not-here---",
  broken: "error------",
  /** The page has no player that the extension knows. */
  strange: "new-layout-",
} as const;

function page(videos: typeof VIDEOS): void {
  interface State {
    log: string[];
    show(id: string): void;
  }
  const state = window as unknown as State;
  state.log = [];
  const player = document.querySelector("#movie_player");
  const video = document.querySelector("video");
  const flexy = document.querySelector("ytd-watch-flexy");
  const error = document.querySelector<HTMLElement>(".ytp-error");
  const next = document.querySelector("#next");
  if (!player || !video || !flexy || !error || !next) throw new Error("The page is not whole.");

  /** A quiet tone. */
  const tone = (seconds: number): string => {
    const rate = 8000;
    const size = rate * seconds;
    const bytes = new DataView(new ArrayBuffer(44 + size));
    const text = (at: number, value: string): void => {
      for (let i = 0; i < value.length; i++) bytes.setUint8(at + i, value.charCodeAt(i));
    };
    text(0, "RIFF");
    bytes.setUint32(4, 36 + size, true);
    text(8, "WAVEfmt ");
    bytes.setUint32(16, 16, true);
    bytes.setUint16(20, 1, true);
    bytes.setUint16(22, 1, true);
    bytes.setUint32(24, rate, true);
    bytes.setUint32(28, rate, true);
    bytes.setUint16(32, 1, true);
    bytes.setUint16(34, 8, true);
    text(36, "data");
    bytes.setUint32(40, size, true);
    for (let i = 0; i < size; i++) bytes.setUint8(44 + i, 128 + 20 * Math.sin(i / 5));
    return URL.createObjectURL(new Blob([bytes], { type: "audio/wav" }));
  };
  const load = (seconds: number, from: number): void => {
    video.src = tone(seconds);
    video.currentTime = from;
    void video.play().catch((reason: unknown) => state.log.push(String(reason)));
  };
  const ad = (then: () => void): void => {
    player.classList.add("ad-showing");
    load(3, 0);
    video.addEventListener(
      "ended",
      () => {
        const ended = Number(sessionStorage.getItem("ended ads") ?? "0") + 1;
        sessionStorage.setItem("ended ads", String(ended));
        player.classList.remove("ad-showing");
        then();
      },
      { once: true },
    );
  };
  const start = (): void => {
    const query = new URL(location.href).searchParams;
    const id = query.get("v");
    const from = Number.parseInt(query.get("t") ?? "0", 10);
    if (id === videos.unavailable) {
      flexy.setAttribute("player-unavailable", "");
    } else if (id === videos.broken) {
      error.style.display = "block";
    } else if (id === videos.strange) {
      player.id = "another_player";
    } else if (id === videos.ad) {
      ad(() => {
        load(120, from);
      });
    } else if (id === videos.middle) {
      load(120, from);
      setTimeout(() => {
        const place = video.currentTime;
        ad(() => {
          load(120, place);
        });
      }, 4000);
    } else if (id === videos.short || id === videos.after) {
      const goOn = (): void => {
        state.show(videos.other);
      };
      load(4, 0);
      video.addEventListener(
        "ended",
        () => {
          setTimeout(() => {
            if (id === videos.after) ad(goOn);
            else goOn();
          }, 300);
        },
        { once: true },
      );
    } else if (id) {
      load(120, from);
    }
  };
  state.show = (id): void => {
    history.pushState({}, "", `/watch?v=${id}`);
    start();
  };
  for (const name of ["playing", "pause", "ended", "volumechange"]) {
    video.addEventListener(name, () => {
      const kind = player.classList.contains("ad-showing") ? "ad" : "video";
      state.log.push(`${kind} ${name}`);
    });
  }
  next.addEventListener("click", () => {
    state.show(videos.other);
  });
  start();
}

/** The page as text. */
export const PAGE = `<!doctype html>
<title>(3) The sea - live - YouTube</title>
<ytd-watch-flexy></ytd-watch-flexy>
<div id="movie_player">
  <video controls width="320" height="120"></video>
  <div class="ytp-error" style="display: none">Something went wrong</div>
</div>
<button id="next">Another video</button>
<script>(${page.toString()})(${JSON.stringify(VIDEOS)});</script>`;
