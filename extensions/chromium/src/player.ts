import type { FromPage, Signal, ToPage, Wanted } from "./messages.ts";
import {
  currentPlace,
  currentVideo,
  findProblem,
  findVideo,
  isAdShowing,
  watchAds,
} from "./page.ts";

/** Times in milliseconds. */
const LOOK_EVERY = 250;
/** A video that sounds for this long is not a short piece of something else. */
const STEADY = 1_000;
/** A page can start its video by itself in this time. */
const START_ALONE = 3_000;
const LAYOUT_LIMIT = 10_000;
const START_LIMIT = 30_000;
/** A page pauses its video for a moment before an ad, and before the end. */
const PAUSE_DOUBT = 300;
const WAIT_DOUBT = 1_000;
const FADE = 1_200;
const FADE_STEP = 40;

/** YouTube is as loud as music alone. This makes it 9 dB quieter, to read with it. */
const READING_VOLUME = 0.35;
/** Two volumes that nobody can tell apart. */
const SAME_VOLUME = 0.005;
/** A page that changes the volume more often than this does it by itself. */
const MOST_CHANGES = 10;
const CHANGES_TIME = 5_000;

/** Times in seconds. */
const NEAR = 3;
const SAME_LENGTH = 2;

type Asked = Pick<Wanted, "play" | "video" | "from">;

/** What the player does. Only `#enter` changes it. */
type Stage =
  /** The app asked for nothing. YouTube can start a video by itself this many times. */
  | { is: "quiet"; alone: number }
  /** The video must sound soon. */
  | { is: "starting"; asked: Asked; start: Start }
  | { is: "playing"; asked: Asked; length: number }
  /** `isNew` when the page did not start the video yet. */
  | { is: "paused"; asked: Asked; isNew: boolean }
  /** The volume goes down before the next video, or before silence. */
  | { is: "fading"; then: () => void }
  /** The person uses the tab, or the page is not known. */
  | { is: "over" };

/** What the player knows about a video that did not sound yet. */
interface Start {
  readonly since: number;
  /** Since when the video moves without an ad, and where it was then. */
  steady: { at: number; time: number } | undefined;
  /** Whether the music was heard before, so that a pause is a choice of the person. */
  wasHeard: boolean;
  didTry: boolean;
  problemSince: number | undefined;
  /** Whether the place in the video is right. */
  isPlaced: boolean;
  /** The time of the last ad, or of the click that the page needed. */
  waitedAt: number;
}

/** Controls the video of one page, and says what happens to it. */
export class Player {
  readonly #send: (message: FromPage) => void;
  readonly #listeners = new AbortController();
  #stage: Stage = { is: "quiet", alone: 0 };
  #timers = new Set<ReturnType<typeof setTimeout>>();
  #stopAds: () => void = () => undefined;
  #last: Signal | undefined;
  #place = "";

  /** The part of the volume that the app wants. */
  #volume = 1;
  /** The element, the volume that the page gave it, and the volume that this player gave it. */
  #sound: { element: HTMLVideoElement; page: number; own: number | undefined } | undefined;
  #changes: number[] = [];

  constructor(send: (message: FromPage) => void) {
    this.#send = send;
  }

  /** Does what the worker says. */
  receive(message: ToPage): void {
    switch (message.type) {
      case "attach":
        this.#attach(message.volume, message.wanted);
        break;
      case "leave":
        this.#fade(() => {
          this.#enter({ is: "quiet", alone: 1 });
          this.#send({ type: "left" });
        });
        break;
      case "volume":
        this.#volume = message.volume;
        if (this.#isSounding()) this.#applyVolume();
        break;
      default:
        if (this.#asked()?.play === message.play) this.#obey(message.type);
    }
  }

  /** The app is gone. The tab stays quiet until the person uses it. */
  detach(): void {
    if (this.#stage.is === "over") return;
    if (this.#stage.is !== "quiet") {
      findVideo()?.pause();
      this.#giveVolumeBack();
      this.#enter({ is: "quiet", alone: 1 });
    }
  }

  #attach(volume: number, wanted: Wanted | undefined): void {
    this.#volume = volume;
    this.#place = currentPlace();
    this.#listen();
    if (!wanted) return;
    const asked = { play: wanted.play, video: wanted.video, from: wanted.from };
    if (wanted.state === "playing") this.#start(asked, false);
    else if (wanted.state === "paused") this.#enter({ is: "paused", asked, isNew: true });
    else this.#enter({ is: "quiet", alone: 1 });
    // The page can be faster than the worker.
    const video = findVideo();
    if (video && !video.paused) this.#started();
  }

  #listen(): void {
    const { signal } = this.#listeners;
    const on = (name: string, react: (video: HTMLVideoElement) => void): void => {
      const listener = (event: Event): void => {
        const video = findVideo();
        if (video && event.target === video) react(video);
      };
      // These events do not rise to the document, but it can see them on their way down.
      document.addEventListener(name, listener, { capture: true, signal });
    };
    on("playing", () => {
      this.#started();
    });
    on("pause", (video) => {
      this.#pausedInPage(video);
    });
    on("ended", (video) => {
      this.#ended(video);
    });
    on("waiting", () => {
      this.#after(WAIT_DOUBT, () => {
        this.#settle();
      });
    });
    on("volumechange", (video) => {
      this.#volumeChanged(video);
    });
    const moved = (): void => {
      this.#moved();
    };
    navigation.addEventListener("currententrychange", moved, { signal });
  }

  #obey(order: "pause" | "resume" | "stop"): void {
    const asked = this.#asked();
    const video = findVideo();
    if (!asked) return;
    if (order === "stop") {
      const isNew = this.#stage.is === "starting" || this.#isNew();
      this.#fade(() => {
        this.#enter({ is: "quiet", alone: isNew ? 1 : 0 });
      });
    } else if (order === "pause") {
      if (this.#stage.is === "paused") return;
      const isNew = video === null || video.paused;
      this.#enter({ is: "paused", asked, isNew });
      video?.pause();
    } else if (this.#stage.is === "paused") {
      const { isNew } = this.#stage;
      this.#start(asked, !isNew);
      if (!isNew) this.#play();
    }
  }

  /** The video started, after a wait, by itself or by the person. */
  #started(): void {
    const stage = this.#stage;
    const isPerson = navigator.userActivation.isActive;
    if (stage.is === "quiet") {
      if (isPerson || stage.alone === 0) {
        this.#taken();
      } else {
        this.#enter({ is: "quiet", alone: stage.alone - 1 });
        findVideo()?.pause();
      }
    } else if (stage.is === "paused") {
      if (stage.isNew && !isPerson) {
        this.#enter({ ...stage, isNew: false });
        findVideo()?.pause();
      } else {
        this.#start(stage.asked, !stage.isNew);
        this.#signal(stage.asked, "resumed");
      }
    } else {
      this.#settle();
    }
  }

  /** Compares the page with the stage, after something changed. */
  #settle(): void {
    const stage = this.#stage;
    if (stage.is === "fading") {
      if (isAdShowing()) this.#finishFade(stage.then);
      return;
    }
    if (stage.is !== "playing") {
      if (stage.is === "starting" && this.#isSounding()) this.#applyVolume();
      return;
    }
    const video = findVideo();
    if (!video || video.paused) return;
    if (this.#isSounding() && video.readyState >= HTMLMediaElement.HAVE_FUTURE_DATA) {
      this.#applyVolume();
      this.#signal(stage.asked, video.muted ? "blocked" : "sounding");
    } else {
      this.#signal(stage.asked, "holding");
    }
  }

  #start(asked: Asked, isPlaced: boolean): void {
    const now = performance.now();
    this.#last = undefined;
    const start: Start = {
      since: now,
      steady: undefined,
      wasHeard: false,
      didTry: false,
      problemSince: undefined,
      isPlaced,
      waitedAt: now,
    };
    this.#enter({ is: "starting", asked, start });
    this.#look();
  }

  /** Follows a video until it sounds, because no event says that. */
  #look(): void {
    const stage = this.#stage;
    if (stage.is !== "starting") return;
    this.#check(stage.asked, stage.start);
    if (this.#stage === stage) {
      this.#after(LOOK_EVERY, () => {
        this.#look();
      });
    }
  }

  #check(asked: Asked, start: Start): void {
    const now = performance.now();
    const video = findVideo();
    const problem = findProblem();
    if (problem) {
      start.problemSince ??= now;
      if (now - start.problemSince >= STEADY) this.#fail(asked, problem);
      return;
    }
    start.problemSince = undefined;
    if (!video) {
      if (document.readyState === "complete" && now - start.since > LAYOUT_LIMIT) this.#strange();
      return;
    }
    if (isAdShowing()) {
      start.steady = undefined;
      start.waitedAt = now;
      this.#signal(asked, "holding");
      return;
    }
    if (video.paused || video.ended) {
      start.steady = undefined;
      this.#checkSilence(asked, start, video);
      return;
    }
    if (video.muted) {
      // The browser or the person took the sound away, and only a click gives it back.
      start.steady = undefined;
      start.waitedAt = now;
      this.#signal(asked, "blocked");
      return;
    }
    start.wasHeard = true;
    start.steady ??= { at: now, time: video.currentTime };
    const moved = (video.currentTime - start.steady.time) * 1000;
    if (now - start.steady.at >= STEADY && moved >= STEADY / 2) {
      this.#sounds(asked, start, video);
    } else if (now - start.waitedAt > START_LIMIT) {
      this.#fail(asked, "failed");
    } else if (video.readyState < HTMLMediaElement.HAVE_FUTURE_DATA) {
      start.steady = undefined;
      this.#signal(asked, "holding");
    }
  }

  /** The video does not move. The page can need a click before it plays sound. */
  #checkSilence(asked: Asked, start: Start, video: HTMLVideoElement): void {
    const now = performance.now();
    if (start.wasHeard || this.#last === "blocked" || now - start.waitedAt < START_ALONE) return;
    if (!start.didTry) {
      start.didTry = true;
      this.#play();
    } else if (document.hidden && video.readyState === HTMLMediaElement.HAVE_NOTHING) {
      // A page that nobody sees can wait to load its video.
      this.#signal(asked, "blocked");
    } else if (now - start.waitedAt > START_LIMIT) {
      this.#fail(asked, "failed");
    }
  }

  #play(): void {
    const stage = this.#stage;
    findVideo()
      ?.play()
      .catch((error: unknown) => {
        const isRefused = error instanceof DOMException && error.name === "NotAllowedError";
        // Other errors come from the page, which can still load the video.
        if (isRefused && this.#stage === stage && stage.is === "starting") {
          this.#signal(stage.asked, "blocked");
        }
      });
  }

  #sounds(asked: Asked, start: Start, video: HTMLVideoElement): void {
    const passed = (performance.now() - start.since) / 1000;
    const isNear =
      video.currentTime >= asked.from - NEAR && video.currentTime <= asked.from + passed + NEAR;
    // Before this moment, the place could be the one of an ad.
    if (!start.isPlaced && !isNear) video.currentTime = asked.from;
    this.#enter({ is: "playing", asked, length: video.duration });
    this.#settle();
  }

  #pausedInPage(video: HTMLVideoElement): void {
    this.#after(PAUSE_DOUBT, () => {
      const stage = this.#stage;
      const wasHeard = stage.is === "playing" || (stage.is === "starting" && stage.start.wasHeard);
      const isReal = video.paused && !video.ended && video.readyState > 0 && !isAdShowing();
      if (!wasHeard || !isReal || currentVideo() !== stage.asked.video) return;
      this.#enter({ is: "paused", asked: stage.asked, isNew: false });
      this.#signal(stage.asked, "paused");
    });
  }

  #ended(video: HTMLVideoElement): void {
    const stage = this.#stage;
    if (stage.is !== "playing" || isAdShowing()) return;
    // An ad in the same element ends too, with its own length.
    if (Math.abs(video.duration - stage.length) > SAME_LENGTH) return;
    this.#finished(stage.asked, "ended");
  }

  /** The page shows another video, or its address changed. */
  #moved(): void {
    const place = currentPlace();
    const isSame = place === this.#place;
    this.#place = place;
    if (isSame || this.#stage.is === "over") return;
    if (navigator.userActivation.isActive) {
      this.#taken();
      return;
    }
    const stage = this.#stage;
    const asked = this.#asked();
    if (asked && currentVideo() !== asked.video) {
      this.#finished(asked, stage.is === "starting" ? "failed" : "ended");
    }
  }

  #fail(asked: Asked, problem: "unavailable" | "failed"): void {
    findVideo()?.pause();
    this.#finished(asked, problem);
  }

  /** The video is over. YouTube can start its next one, which must not play. */
  #finished(asked: Asked, signal: Signal): void {
    this.#giveVolumeBack();
    this.#enter({ is: "quiet", alone: 1 });
    this.#signal(asked, signal);
    // The next one can already play.
    const video = findVideo();
    if (video && !video.paused && !video.ended) this.#started();
  }

  /** The person uses the tab, so everything goes back to them. */
  #taken(): void {
    const play = this.#asked()?.play ?? 0;
    this.#giveVolumeBack();
    this.#enter({ is: "over" });
    this.#send({ type: "signal", play, signal: "taken" });
  }

  #strange(): void {
    findVideo()?.pause();
    this.#giveVolumeBack();
    this.#enter({ is: "over" });
    this.#send({ type: "strange" });
  }

  #signal(asked: Asked, signal: Signal): void {
    if (this.#last === signal) return;
    this.#last = signal;
    this.#send({ type: "signal", play: asked.play, signal });
  }

  /** The only place that changes the stage. It ends everything that belongs to the last one. */
  #enter(stage: Stage): void {
    this.#stage = stage;
    for (const timer of this.#timers) clearTimeout(timer);
    this.#timers.clear();
    this.#stopAds();
    this.#stopAds = () => undefined;
    if (stage.is === "playing" || stage.is === "fading") {
      this.#stopAds = watchAds(() => {
        this.#settle();
      });
    } else if (stage.is === "over") {
      this.#listeners.abort();
    }
  }

  /** Does something later, if the stage is still the same. */
  #after(delay: number, act: () => void): void {
    const timer = setTimeout(() => {
      this.#timers.delete(timer);
      act();
    }, delay);
    this.#timers.add(timer);
  }

  #asked(): Asked | undefined {
    return "asked" in this.#stage ? this.#stage.asked : undefined;
  }

  #isNew(): boolean {
    return this.#stage.is === "paused" && this.#stage.isNew;
  }

  /** Whether the music itself plays now. Only then can the volume change. */
  #isSounding(): boolean {
    const video = findVideo();
    const isOurs = this.#stage.is === "playing" || this.#stage.is === "starting";
    return isOurs && video !== null && !video.paused && !isAdShowing();
  }

  #applyVolume(): void {
    const element = findVideo();
    if (!element) return;
    if (this.#sound?.element !== element) {
      this.#sound = { element, page: element.volume, own: undefined };
    }
    const volume = this.#sound.page * this.#volume * READING_VOLUME;
    this.#sound.own = volume;
    if (Math.abs(element.volume - volume) > SAME_VOLUME) element.volume = volume;
  }

  /** The page or the person moved the volume of YouTube, so the music follows it. */
  #volumeChanged(video: HTMLVideoElement): void {
    const sound = this.#sound;
    if (this.#stage.is === "fading") return;
    if (sound?.element === video && sound.own !== undefined) {
      if (Math.abs(video.volume - sound.own) > SAME_VOLUME) {
        sound.page = video.volume;
        sound.own = undefined;
        const now = performance.now();
        this.#changes = [...this.#changes.filter((time) => now - time < CHANGES_TIME), now];
        // A page that always answers with its own volume wins.
        if (this.#changes.length > MOST_CHANGES) return;
      }
    }
    this.#settle();
  }

  #giveVolumeBack(): void {
    const sound = this.#sound;
    this.#sound = undefined;
    if (sound?.own !== undefined && !isAdShowing()) sound.element.volume = sound.page;
  }

  /** Lowers the volume to silence, pauses, and goes on. An ad is never lowered. */
  #fade(then: () => void): void {
    const video = findVideo();
    const canFade = video !== null && this.#isSounding();
    this.#enter({ is: "fading", then });
    if (!canFade) {
      this.#finishFade(then);
      return;
    }
    const from = video.volume;
    const start = performance.now();
    const step = (): void => {
      const part = (performance.now() - start) / FADE;
      if (part >= 1 || video.paused) {
        this.#finishFade(then);
        return;
      }
      const volume = from * (1 - part);
      if (this.#sound) this.#sound.own = volume;
      video.volume = volume;
      this.#after(FADE_STEP, step);
    };
    step();
  }

  #finishFade(then: () => void): void {
    findVideo()?.pause();
    this.#giveVolumeBack();
    then();
  }
}
