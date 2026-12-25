import { expect, it, vi } from "vitest";

import type { Correction, TagsSummary } from "../backend/tags.ts";
import type { Backend } from "../backend/types.ts";
import { TagsView } from "./tags.svelte.ts";

// Svelte is not a part of these tests.
vi.hoisted(() => {
  const raw = (value: unknown): unknown => value;
  Object.assign(globalThis, { $state: Object.assign(raw, { raw }) });
});

const BLOCK: Correction = { field: "blocked", value: true };

/** The view only reads `blocked` in these tests. */
function tags(blocked: boolean): TagsSummary {
  return { blocked } as TagsSummary;
}

/** A backend that answers only when the test says so. */
function slowBackend(): {
  backend: Backend;
  reads: ((tags: TagsSummary) => void)[];
  saves: PromiseWithResolvers<undefined>[];
  change: () => void;
} {
  const reads: ((tags: TagsSummary) => void)[] = [];
  const saves: PromiseWithResolvers<undefined>[] = [];
  let listener = (): void => undefined;
  const backend: Partial<Backend> = {
    trackTags: () =>
      new Promise((resolve) => {
        reads.push(resolve);
      }),
    correctTracks: () => {
      const save = Promise.withResolvers<undefined>();
      saves.push(save);
      return save.promise;
    },
    onTracksChanged: (told) => {
      listener = told;
      return Promise.resolve(() => undefined);
    },
  };
  return {
    backend: backend as Backend,
    reads,
    saves,
    change: () => {
      listener();
    },
  };
}

it("does not show an answer from before a correction", async () => {
  const { backend, reads, saves, change } = slowBackend();
  const view = new TagsView(
    backend,
    () => ["one"],
    (reason) => {
      throw reason;
    },
  );
  view.follow();
  reads[0]?.(tags(false));
  await vi.waitFor(() => {
    expect(view.shown).toEqual(tags(false));
  });

  change();
  view.correct(BLOCK);
  reads[1]?.(tags(false));
  // Another change arrives while the backend stores the correction.
  change();
  await Promise.resolve();
  expect(view.shown).toEqual(tags(true));
  expect(reads).toHaveLength(2);

  saves[0]?.resolve(undefined);
  await vi.waitFor(() => {
    expect(reads).toHaveLength(3);
  });
  expect(view.shown).toEqual(tags(true));
});

it("goes back to the stored tags when a correction fails", async () => {
  const { backend, reads, saves } = slowBackend();
  const fail = vi.fn();
  const view = new TagsView(backend, () => ["one"], fail);
  view.follow();
  reads[0]?.(tags(false));
  await vi.waitFor(() => {
    expect(view.shown).toEqual(tags(false));
  });
  view.correct(BLOCK);
  saves[0]?.reject(new Error("no space"));
  await vi.waitFor(() => {
    expect(reads).toHaveLength(2);
  });
  reads[1]?.(tags(false));
  await vi.waitFor(() => {
    expect(view.shown).toEqual(tags(false));
  });
  expect(fail).toHaveBeenCalledOnce();
});
