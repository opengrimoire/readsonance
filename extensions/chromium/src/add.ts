import { HOST, type Browser } from "./browser.ts";
import { PROTOCOL, readAnswer, readFound, WHICH, type Answer, type ToApp } from "./messages.ts";

/** What the button says after a press. Each one is a text of the extension. */
type Outcome = "added" | "known" | "failed" | "noApp" | "noVideo";

/** How long the button says that it worked, in milliseconds. */
const SHORT = 4_000;
/** How long it says what is wrong. The browser stops a quiet worker after 30 seconds. */
const LONG = 20_000;

/**
 * Sends the video of a tab to the app when the person presses the button of the extension. Each
 * press has its own connection, so it cannot disturb a session.
 */
export function serveButton(browser: Browser): void {
  const { runtime, tabs, action, i18n } = browser;
  const presses = new Map<number, number>();
  const failed = (error: unknown): void => {
    console.warn("Readsonance:", error);
  };

  action.onClicked.addListener(({ id }) => {
    if (id !== undefined) press(id).catch(failed);
  });

  async function press(tab: number): Promise<void> {
    const number = (presses.get(tab) ?? 0) + 1;
    presses.set(tab, number);
    const outcome = await add(tab);
    if (presses.get(tab) !== number || !outcome) return;
    const isDone = outcome === "added" || outcome === "known";
    await show(tab, isDone ? "✓" : "!", outcome);
    setTimeout(
      () => {
        if (presses.get(tab) !== number) return;
        presses.delete(tab);
        // The tab can be closed by now.
        show(tab, "", "add").catch(failed);
      },
      isDone ? SHORT : LONG,
    );
  }

  /** It gives nothing when the extension loads again. */
  async function add(tab: number): Promise<Outcome | undefined> {
    // A page of another site, or one from before the extension, has nobody who answers.
    const found = readFound(await tabs.sendMessage(tab, WHICH).catch(() => undefined));
    if (!found) return "noVideo";
    const answer = await ask({ type: "add", protocol: PROTOCOL, ...found });
    if (answer !== "version") return answer;
    // The app already put its own version in the folder of the extension.
    runtime.reload();
    return undefined;
  }

  function ask(message: ToApp): Promise<Answer | "noApp"> {
    return new Promise((resolve) => {
      const app = runtime.connectNative(HOST);
      app.onDisconnect.addListener(() => {
        // Reading the error tells the browser that somebody saw it.
        if (runtime.lastError) failed(runtime.lastError.message);
        resolve("noApp");
      });
      app.onMessage.addListener((value) => {
        app.disconnect();
        resolve(readAnswer(value) ?? "failed");
      });
      app.postMessage(message);
    });
  }

  async function show(tab: number, text: string, title: Outcome | "add"): Promise<void> {
    await action.setBadgeText({ tabId: tab, text });
    await action.setTitle({ tabId: tab, title: i18n.getMessage(title) });
  }
}
