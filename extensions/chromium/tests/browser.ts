import { START, type Browser, type Happening, type Port } from "../src/browser.ts";

/** The tab of the tests. */
export const TAB = 5;

export class Event<Values extends unknown[]> implements Happening<Values> {
  readonly #listeners: ((...values: Values) => void)[] = [];

  addListener(listener: (...values: Values) => void): void {
    this.#listeners.push(listener);
  }

  happen(...values: Values): void {
    for (const listener of this.#listeners) listener(...values);
  }
}

/** One end of a connection. The test is the other end. */
export class FalsePort implements Port {
  readonly name: string;
  readonly sender: { tab: { id: number }; url: string };
  readonly onMessage = new Event<[unknown]>();
  readonly onDisconnect = new Event<[]>();
  readonly said: unknown[] = [];
  isClosed = false;

  constructor(name: string, tab = TAB, url = "https://www.youtube.com/") {
    this.name = name;
    this.sender = { tab: { id: tab }, url };
  }

  postMessage(message: unknown): void {
    if (this.isClosed) throw new Error("The connection is closed.");
    this.said.push(message);
  }

  disconnect(): void {
    this.isClosed = true;
  }

  hears(message: unknown): void {
    this.onMessage.happen(message);
  }

  /** The other side closes. */
  close(): void {
    this.isClosed = true;
    this.onDisconnect.happen();
  }
}

export class FalseBrowser implements Browser {
  readonly hosts: FalsePort[] = [];
  readonly addresses: (string | undefined)[] = [];
  readonly stored: Record<string, unknown> = {};
  /** What the page of the tab answers. There is none when nobody listens. */
  found: unknown;
  readonly button = { text: "", title: "" };
  reloads = 0;

  readonly runtime = {
    onConnect: new Event<[Port]>(),
    onMessage: new Event<[unknown, unknown, (value: unknown) => void]>(),
    connect: (): Port => {
      throw new Error("Only a page connects to the worker.");
    },
    connectNative: (name: string): Port => {
      const host = new FalsePort(name);
      this.hosts.push(host);
      return host;
    },
    reload: (): void => {
      this.reloads += 1;
    },
  };

  readonly storage = {
    session: {
      get: (): Promise<Record<string, unknown>> => Promise.resolve(this.stored),
      set: (values: Record<string, unknown>): Promise<void> => {
        Object.assign(this.stored, values);
        return Promise.resolve();
      },
      remove: (key: string): Promise<void> => {
        Reflect.deleteProperty(this.stored, key);
        return Promise.resolve();
      },
      setAccessLevel: (): Promise<void> => Promise.resolve(),
    },
  };

  readonly tabs = {
    onRemoved: new Event<[number]>(),
    update: (_tab: number, change: { url?: string }): Promise<unknown> => {
      if (change.url !== undefined) this.addresses.push(change.url);
      return Promise.resolve();
    },
    sendMessage: (): Promise<unknown> =>
      this.found === undefined
        ? Promise.reject(new Error("Nobody listens."))
        : Promise.resolve(this.found),
  };

  readonly action = {
    onClicked: new Event<[{ id?: number }]>(),
    setBadgeText: ({ text }: { text: string }): Promise<void> => {
      this.button.text = text;
      return Promise.resolve();
    },
    setTitle: ({ title }: { title: string }): Promise<void> => {
      this.button.title = title;
      return Promise.resolve();
    },
  };

  readonly i18n = { getMessage: (name: string): string => name };

  opens(page: FalsePort): FalsePort {
    this.runtime.onConnect.happen(page);
    return page;
  }

  /** The tab of a new session, and the app. */
  async begins(): Promise<{ page: FalsePort; app: FalsePort }> {
    const page = this.opens(new FalsePort(`${START}mark`));
    const app = this.hosts.at(-1);
    if (!app) throw new Error("The worker did not start the host.");
    app.hears({ type: "welcome" });
    await Promise.resolve();
    return { page, app };
  }
}
