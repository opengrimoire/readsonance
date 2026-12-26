import { PAGE, START, TAB_KEY } from "./browser.ts";
import { WHICH, type ToPage } from "./messages.ts";
import { currentTitle, currentVideo } from "./page.ts";
import { Player } from "./player.ts";

const MARK = /^#readsonance=([0-9a-f]{32})$/;

function connect(name: string): void {
  const port = chrome.runtime.connect({ name });
  const player = new Player((message) => {
    try {
      port.postMessage(message);
    } catch {
      // The connection closed a moment ago, and its event comes next.
    }
  });
  port.onMessage.addListener((message) => {
    // It comes from our own worker, which checked it.
    player.receive(message as ToPage);
  });
  port.onDisconnect.addListener(() => {
    player.detach();
  });
}

// The page says which video it has only when the person presses the button of the extension.
chrome.runtime.onMessage.addListener((message, _sender, answer) => {
  if (message === WHICH) answer({ video: currentVideo(), title: currentTitle() });
});

const mark = MARK.exec(location.hash)?.[1];
if (mark) {
  connect(START + mark);
} else {
  // Every other tab stops here. The worker does not even start.
  chrome.storage.session.get(TAB_KEY).then(
    (values) => {
      if (values[TAB_KEY] !== undefined) connect(PAGE);
    },
    () => {
      // The browser closes this storage until the first session, so there is none.
    },
  );
}
