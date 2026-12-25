import { expect, test } from "./stage.ts";
import { VIDEOS } from "./youtube.ts";

/** One video for each scene of the book. The second one starts with an ad. */
const SCENES = [VIDEOS.long, VIDEOS.ad, VIDEOS.other];

test.use({ program: ["reading", ...SCENES] });

test("follows a person who reads three scenes", async ({ stage }) => {
  const { app } = stage;
  const tab = await stage.begin();
  const plays = async (scene: number, change: string, functionName: string): Promise<void> => {
    const title = `Part ${"abc".charAt(scene)}`;
    await app.hears(`Play ${title} ${change}`);
    // The app shows why the track plays before it sounds.
    const view = await app.hears(/^View .*"starting"/);
    expect(view).toContain(functionName);
    await app.hears(/^View .*"sounding"/);
    const { address, isPaused } = await tab.look();
    expect(address).toContain(SCENES[scene]);
    expect(isPaused).toBe(false);
  };

  app.say("show 0");
  await plays(0, "Continuation", "rest");
  app.say("pause");
  await tab.isPaused(true);
  app.say("resume");
  await tab.isPaused(false);
  await app.hears(/^View .*"sounding"/);

  app.say("skip 120");
  app.say("show 1");
  // The person jumped, so the page counts a moment later.
  app.say("skip 30");
  await plays(1, "Scene", "grief");
  await tab.run('document.querySelector("video").pause()');
  await app.hears(/^View .*"paused"/);
  await tab.run('document.querySelector("video").play()');
  await app.hears(/^View .*"sounding"/);

  app.say("skip 120");
  app.say("show 2");
  app.say("skip 30");
  await plays(2, "Scene", "chase");
  await tab.page.close();
  await app.hears(/^View .*"taken"/);
});
