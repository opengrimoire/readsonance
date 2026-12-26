import { HOST, START, TAB_KEY, type Browser, type Port } from "./browser.ts";
import {
  PROTOCOL,
  readFromApp,
  readFromPage,
  type Order,
  type Signal,
  type ToApp,
  type ToPage,
  type Wanted,
} from "./messages.ts";
import { addressOf, videoIn } from "./address.ts";

/** How long a page may take to load, in milliseconds. */
const LOAD_LIMIT = 15_000;
/** How long a person may take to answer a question in front of the video, in milliseconds. */
const ANSWER_LIMIT = 45_000;
/** How long a page may take to fade out, in milliseconds. */
const LEAVE_LIMIT = 3_000;

/** The app and the tab that it controls. */
interface Session {
  readonly tab: number;
  readonly app: Port;
  /** The page in the tab. There is none while another one loads. */
  page: Port | undefined;
  volume: number;
  wanted: Wanted | undefined;
  /** What the tab does. */
  step: "here" | "leaving" | "opening";
  timer: ReturnType<typeof setTimeout> | undefined;
}

/** Runs the only session of this browser. The connection with the app keeps the worker alive. */
export function serve(browser: Browser): void {
  let session: Session | undefined;

  const { storage, runtime, tabs } = browser;
  const failed = (error: unknown): void => {
    console.warn("Readsonance:", error);
  };
  // A session never outlives the worker, so nothing that an earlier one wrote is true.
  storage.session
    .remove(TAB_KEY)
    .then(() => storage.session.setAccessLevel({ accessLevel: "TRUSTED_AND_UNTRUSTED_CONTEXTS" }))
    .catch(failed);

  runtime.onConnect.addListener((port) => {
    const tab = port.sender?.tab?.id;
    if (tab === undefined) {
      port.disconnect();
    } else if (port.name.startsWith(START)) {
      introduce(port, tab, port.name.slice(START.length));
    } else if (session?.tab === tab) {
      arrive(session, port);
    } else {
      port.disconnect();
    }
  });

  tabs.onRemoved.addListener((tab) => {
    if (session?.tab === tab) taken(session);
  });

  /** Shows the mark of a tab to the app. Only the app knows whether it is right. */
  function introduce(page: Port, tab: number, mark: string): void {
    const app = runtime.connectNative(HOST);
    let own: Session | undefined;
    let isPageHere = true;
    page.onDisconnect.addListener(() => {
      isPageHere = false;
      if (own) lost(own, page);
      else app.disconnect();
    });
    app.onDisconnect.addListener(() => {
      // Reading the error tells the browser that somebody saw it.
      if (runtime.lastError) failed(runtime.lastError.message);
      if (own) end(own);
      else page.disconnect();
    });
    app.onMessage.addListener((value) => {
      const message = readFromApp(value);
      if (own && message && message.type !== "welcome" && message.type !== "refused") {
        if (session === own) obey(own, message);
        return;
      }
      if (!own && message?.type === "welcome" && isPageHere) {
        own = begin(tab, app, page);
        return;
      }
      app.disconnect();
      if (own) end(own);
      else page.disconnect();
      // The app already put its own version in the folder of the extension.
      if (message?.type === "refused" && message.reason === "version") runtime.reload();
    });
    say(app, { type: "hello", protocol: PROTOCOL, mark });
  }

  function begin(tab: number, app: Port, page: Port): Session {
    if (session) {
      session.app.disconnect();
      end(session);
    }
    const own: Session = {
      tab,
      app,
      page: undefined,
      volume: 1,
      wanted: undefined,
      step: "here",
      timer: undefined,
    };
    session = own;
    storage.session.set({ [TAB_KEY]: tab }).catch(failed);
    // The browser can remove a quiet tab from memory. This one must stay.
    tabs.update(tab, { autoDiscardable: false }).catch(failed);
    listen(own, page);
    attach(own, page);
    return own;
  }

  /** A page of YouTube loaded in the tab of the session. */
  function arrive(own: Session, page: Port): void {
    page.onDisconnect.addListener(() => {
      lost(own, page);
    });
    listen(own, page);
    const isExpected = videoIn(page.sender?.url) === own.wanted?.video;
    if (own.step === "opening") {
      // The page before this one can still arrive late.
      if (isExpected) attach(own, page);
    } else {
      taken(own);
    }
  }

  function listen(own: Session, page: Port): void {
    page.onMessage.addListener((value) => {
      const message = readFromPage(value);
      if (!message || session !== own || own.page !== page) return;
      if (message.type === "left") {
        if (own.step === "leaving") open(own);
      } else if (message.type === "ad") {
        if (own.step !== "leaving") return;
        clearTimeout(own.timer);
        signal(own, "holding");
      } else if (message.type === "strange") {
        say(own.app, message);
        finish(own);
      } else if (message.signal === "taken") {
        taken(own);
      } else {
        say(own.app, message);
      }
    });
  }

  function attach(own: Session, page: Port): void {
    clearTimeout(own.timer);
    own.page = page;
    own.step = "here";
    tell(own, { type: "attach", volume: own.volume, wanted: own.wanted });
  }

  function obey(own: Session, order: Order): void {
    if (order.type === "play") {
      const { play, video, from } = order;
      own.wanted = { play, video, from, state: "playing" };
      if (own.step === "leaving") {
        // An ad that waits must know that somebody wants it to go on.
        tell(own, { type: "leave" });
      } else if (own.step === "here" && own.page) {
        own.step = "leaving";
        own.timer = setTimeout(() => {
          open(own);
        }, LEAVE_LIMIT);
        tell(own, { type: "leave" });
      } else {
        open(own);
      }
      return;
    }
    if (order.type === "volume") {
      own.volume = order.volume;
    } else if (order.play !== own.wanted?.play) {
      return;
    } else {
      const states = { pause: "paused", resume: "playing", stop: "stopped" } as const;
      own.wanted.state = states[order.type];
    }
    const isAboutAd = own.step === "leaving" && order.type !== "volume";
    if (own.step === "here" || isAboutAd) tell(own, order);
  }

  function open(own: Session): void {
    clearTimeout(own.timer);
    const { wanted } = own;
    if (!wanted) return;
    own.page = undefined;
    own.step = "opening";
    const fail = (): void => {
      // The page can still come, and the app does not wait for it now.
      wanted.state = "stopped";
      signal(own, "failed");
    };
    own.timer = setTimeout(() => {
      if (!navigator.onLine) {
        fail();
        return;
      }
      // Something is in front of the video, such as a question about cookies, or nothing loads.
      signal(own, "blocked");
      own.timer = setTimeout(fail, ANSWER_LIMIT);
    }, LOAD_LIMIT);
    tabs.update(own.tab, { url: addressOf(wanted.video, wanted.from) }).catch((error: unknown) => {
      failed(error);
      if (session === own) taken(own);
    });
  }

  /** A page is gone. The person did it, except when the extension opens the next one. */
  function lost(own: Session, page: Port): void {
    if (session === own && own.page === page && own.step !== "opening") taken(own);
    if (own.page === page) own.page = undefined;
  }

  function taken(own: Session): void {
    signal(own, "taken");
    finish(own);
  }

  function signal(own: Session, happened: Signal): void {
    say(own.app, { type: "signal", play: own.wanted?.play ?? 0, signal: happened });
  }

  /** The app closed, or the session is over. A page that still plays for the app pauses. */
  function end(own: Session): void {
    own.page?.disconnect();
    finish(own);
  }

  function finish(own: Session): void {
    clearTimeout(own.timer);
    if (session !== own) return;
    session = undefined;
    storage.session.remove(TAB_KEY).catch(failed);
    // The tab can be closed already.
    tabs.update(own.tab, { autoDiscardable: true }).catch(failed);
  }

  function say(app: Port, message: ToApp): void {
    try {
      app.postMessage(message);
    } catch (error) {
      // The connection closed a moment ago, and its event comes next.
      failed(error);
    }
  }

  function tell(own: Session, message: ToPage): void {
    try {
      own.page?.postMessage(message);
    } catch (error) {
      failed(error);
    }
  }
}
