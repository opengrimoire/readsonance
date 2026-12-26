import { expect, it } from "vitest";

import { Reloader } from "./reloader.ts";

function fail(reason: unknown): void {
  throw reason;
}

/** A read or a save that ends when the test says so. */
function waiting(): { readonly ends: (() => void)[]; readonly start: () => Promise<void> } {
  const ends: (() => void)[] = [];
  const start = (): Promise<void> =>
    new Promise((resolve) => {
      ends.push(resolve);
    });
  return { ends, start };
}

const settled = (): Promise<void> =>
  new Promise((resolve) => {
    setTimeout(resolve);
  });

it("reads one more time after many changes", async () => {
  const { ends, start } = waiting();
  const reloader = new Reloader(start, fail);
  for (let change = 0; change < 5; change += 1) reloader.refresh();
  expect(ends).toHaveLength(1);
  ends[0]?.();
  await settled();
  expect(ends).toHaveLength(2);
  ends[1]?.();
  await settled();
  expect(ends).toHaveLength(2);
});

it("stores the choices in order, and shows only what was read after the last one", async () => {
  const reads = waiting();
  const saves = waiting();
  const shown: boolean[] = [];
  const reloader = new Reloader(async (isCurrent) => {
    await reads.start();
    shown.push(isCurrent());
  }, fail);
  reloader.refresh();
  reloader.save(saves.start);
  reloader.save(saves.start);
  await settled();
  expect(saves.ends).toHaveLength(1);
  reads.ends[0]?.();
  saves.ends[0]?.();
  await settled();
  expect(saves.ends).toHaveLength(2);
  saves.ends[1]?.();
  reads.ends[1]?.();
  await settled();
  reads.ends[2]?.();
  await settled();
  expect(shown.at(0)).toBe(false);
  expect(shown.at(-1)).toBe(true);
});

it("goes on after a choice that is not stored", async () => {
  const errors: unknown[] = [];
  let reads = 0;
  const reloader = new Reloader(
    () => {
      reads += 1;
      return Promise.resolve();
    },
    (reason) => errors.push(reason),
  );
  reloader.save(() => Promise.reject(new Error("full")));
  await settled();
  expect(errors).toHaveLength(1);
  expect(reads).toBe(1);
});

it("reads again after a read that failed, when something changed during it", async () => {
  const errors: unknown[] = [];
  const reads: ((fails: boolean) => void)[] = [];
  const reloader = new Reloader(
    () =>
      new Promise((resolve, reject) => {
        reads.push((fails) => {
          if (fails) reject(new Error("busy"));
          else resolve();
        });
      }),
    (reason) => errors.push(reason),
  );
  reloader.refresh();
  reloader.refresh();
  reads[0]?.(true);
  await settled();
  expect(errors).toHaveLength(1);
  expect(reads).toHaveLength(2);
  reads[1]?.(false);
  await settled();
  expect(reads).toHaveLength(2);
});
