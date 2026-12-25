import { expect, it } from "vitest";

import { Latest } from "./latest.ts";

interface Save {
  readonly value: number;
  readonly finish: () => void;
  readonly fail: (reason: Error) => void;
}

function slowSaves(): { saves: Save[]; failures: unknown[]; latest: Latest<{ at: number }> } {
  const saves: Save[] = [];
  const failures: unknown[] = [];
  const latest = new Latest<{ at: number }>(
    ({ at }) =>
      new Promise((finish, fail) => {
        saves.push({ value: at, finish, fail });
      }),
    (reason) => failures.push(reason),
  );
  return { saves, failures, latest };
}

const pause = (): Promise<void> => new Promise((resolve) => setTimeout(resolve));

it("saves one value at a time and leaves out the old ones", async () => {
  const { saves, latest } = slowSaves();
  for (const at of [1, 2, 3]) latest.set({ at });
  expect(saves.map((save) => save.value)).toEqual([1]);
  saves[0]?.finish();
  await pause();
  expect(saves.map((save) => save.value)).toEqual([1, 3]);
  saves[1]?.finish();
  await pause();
  latest.set({ at: 4 });
  expect(saves.map((save) => save.value)).toEqual([1, 3, 4]);
});

it("goes on after a save that fails", async () => {
  const { saves, failures, latest } = slowSaves();
  latest.set({ at: 1 });
  latest.set({ at: 2 });
  saves[0]?.fail(new Error("disk"));
  await pause();
  expect(failures).toHaveLength(1);
  expect(saves.map((save) => save.value)).toEqual([1, 2]);
});
