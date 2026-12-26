import type { Backend, Conversion } from "../backend/types.ts";
import { convert } from "./convert.ts";

/** Converts the files that the backend gives, one at a time, and says how far it is. */
export class Conversions {
  readonly #backend: Backend;
  readonly #explain: (reason: unknown) => void;
  #stop: AbortController | null = null;
  #job: number | null = null;
  #current = $state.raw<{ readonly name: string; readonly done: number } | null>(null);

  /**
   * @param backend - It gives the files and keeps the new books.
   * @param explain - It hears about the failures that have no file to blame.
   */
  constructor(backend: Backend, explain: (reason: unknown) => void) {
    this.#backend = backend;
    this.#explain = explain;
  }

  /** The file that becomes an EPUB now, and how much is done, from 0 to 1. */
  get current(): { readonly name: string; readonly done: number } | null {
    return this.#current;
  }

  /** Starts to take files. @returns What ends it. */
  follow(): () => void {
    const change = this.#backend.onConversionChanged((conversion) => {
      this.#take(conversion);
    });
    // A file can wait since before this page was there.
    change
      .then(() => this.#backend.conversion())
      .then((conversion) => {
        if (conversion) this.#take(conversion);
      })
      .catch(this.#explain);
    return () => {
      this.stop();
      change.then((stop) => {
        stop();
      }, this.#explain);
    };
  }

  /** Stops the conversion that runs. */
  stop(): void {
    this.#stop?.abort();
  }

  #take(conversion: Conversion | null): void {
    if (conversion && conversion.job === this.#job) return;
    this.stop();
    this.#job = conversion?.job ?? null;
    this.#current = conversion && { name: conversion.name, done: 0 };
    if (!conversion) return;
    const stop = new AbortController();
    this.#stop = stop;
    const { name } = conversion;
    const tell = (done: number): void => {
      if (this.#job === conversion.job) this.#current = { name, done };
    };
    convert(this.#backend, conversion, tell, stop.signal).catch(this.#explain);
  }
}
