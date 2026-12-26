/**
 * The files that PDF.js needs: its worker, and for some books maps of letters, fonts and decoders.
 * The frame has no network, so each file is a small script that gives its content as text.
 */

/** The names that a file can have. */
const NAME = /^[\w-]{1,64}\.(?:bcmap|pfb|ttf|wasm|js)$/;

/** What the worker asks from the frame. */
export type WorkerRequest =
  /** The worker runs and waits for its order. */
  { readonly kind: "ready" } | { readonly kind: "file"; readonly name: string };

/** The answer to a request for a file. */
export interface FileAnswer {
  readonly kind: "file";
  readonly name: string;
  /** The content in Base64, or as text for a script. It is `null` when there is no such file. */
  readonly text: string | null;
}

declare global {
  /** Each of the scripts calls this function. */
  var converterFile: ((name: string, text: string) => void) | undefined;
}

/** The files that a script gave and nobody took yet. */
const given = new Map<string, string>();

/**
 * Loads a file, in the frame.
 *
 * @param name - Its name.
 * @returns Its content, or `null` when it does not exist.
 */
export function loadFile(name: string): Promise<string | null> {
  if (!NAME.test(name)) return Promise.resolve(null);
  globalThis.converterFile = (file, text) => given.set(file, text);
  return new Promise((resolve) => {
    const script = document.createElement("script");
    const end = () => {
      script.remove();
      resolve(given.get(name) ?? null);
      given.delete(name);
    };
    script.onload = end;
    script.onerror = end;
    script.src = `pdf/${name}.js`;
    document.head.append(script);
  });
}

/** Asks the frame for files, in the worker. */
export class RemoteFiles {
  readonly #port: MessagePort;
  readonly #waiting = new Map<string, ((answer: FileAnswer) => void)[]>();

  /** @param port - The way to the frame. */
  constructor(port: MessagePort) {
    this.#port = port;
  }

  /** Takes an answer of the frame. */
  take(answer: FileAnswer): void {
    for (const resolve of this.#waiting.get(answer.name) ?? []) resolve(answer);
    this.#waiting.delete(answer.name);
  }

  /**
   * Gets a file.
   *
   * @param name - Its name.
   * @returns Its content.
   */
  async get(name: string): Promise<Uint8Array> {
    const { text } = await new Promise<FileAnswer>((resolve) => {
      const waiting = this.#waiting.get(name);
      if (waiting) waiting.push(resolve);
      else {
        this.#waiting.set(name, [resolve]);
        this.#port.postMessage({ kind: "file", name } satisfies WorkerRequest);
      }
    });
    if (text === null) throw new Error(`there is no file ${name}`);
    return Uint8Array.from(atob(text), (letter) => letter.charCodeAt(0));
  }
}
