/** The parts of the extension interface of Chromium that this extension uses. */

/** An event of the browser. */
export interface Happening<Values extends unknown[]> {
  addListener(listener: (...values: Values) => void): void;
}

/** A connection between two parts of the extension, or with the native host. */
export interface Port {
  readonly name: string;
  readonly sender?: { readonly tab?: { readonly id?: number }; readonly url?: string };
  readonly onMessage: Happening<[message: unknown]>;
  /** It does not happen in the part that closed the connection. */
  readonly onDisconnect: Happening<[]>;
  postMessage(message: unknown): void;
  disconnect(): void;
}

/** The interface of the browser. */
export interface Browser {
  readonly runtime: {
    readonly onConnect: Happening<[port: Port]>;
    readonly lastError?: { readonly message?: string };
    readonly onMessage: Happening<
      [message: unknown, sender: unknown, answer: (value: unknown) => void]
    >;
    connect(options: { name: string }): Port;
    connectNative(host: string): Port;
    reload(): void;
  };
  readonly storage: {
    readonly session: {
      get(key: string): Promise<Record<string, unknown>>;
      set(values: Record<string, unknown>): Promise<void>;
      remove(key: string): Promise<void>;
      setAccessLevel(options: { accessLevel: string }): Promise<void>;
    };
  };
  readonly tabs: {
    readonly onRemoved: Happening<[tab: number]>;
    update(tab: number, change: { url?: string; autoDiscardable?: boolean }): Promise<unknown>;
    sendMessage(tab: number, message: unknown): Promise<unknown>;
  };
  /** The button of the extension in the toolbar. */
  readonly action: {
    readonly onClicked: Happening<[tab: { readonly id?: number }]>;
    setBadgeText(options: { tabId: number; text: string }): Promise<void>;
    setTitle(options: { tabId: number; title: string }): Promise<void>;
  };
  readonly i18n: { getMessage(name: string): string };
}

declare global {
  const chrome: Browser;
}

/** The native host, as the setup of the app registers it. */
export const HOST = "org.opengrimoire.readsonance";
/** Where the worker says which tab it controls, so that other tabs stay out of it. */
export const TAB_KEY = "tab";
/** The start of the name of a connection that shows a mark. */
export const START = "start:";
/** The name of the connection of every other page. */
export const PAGE = "page";
