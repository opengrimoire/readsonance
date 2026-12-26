import { expect, test, TEXTS } from "./stage.ts";
import { VIDEOS } from "./youtube.ts";

const { added: ADDED, known: KNOWN, noVideo: NO_VIDEO, noApp: NO_APP } = TEXTS;

/** The volume of the page, 9 dB lower. */
const READING = 0.35;

test("plays a video at its place, and quieter than the page", async ({ stage }) => {
  const { app } = stage;
  const tab = await stage.begin();
  app.say(`play 1 ${VIDEOS.long} 30`);
  await app.hearsSignal(1, "Sounding");
  const look = await tab.look();
  expect(look.address).toBe(`/watch?v=${VIDEOS.long}&t=30s`);
  expect(look.time).toBeGreaterThan(30);
  expect(look.time).toBeLessThan(35);
  expect(look.volume).toBeCloseTo(READING, 2);

  app.say("volume 0.5");
  await tab.hasVolume(READING / 2);
  // The person moves the volume of the page, and the music keeps its part of it.
  await tab.run('document.querySelector("video").volume = 0.8');
  await tab.hasVolume(0.8 * (READING / 2));

  app.say("pause 1");
  await tab.isPaused(true);
  app.say("resume 1");
  await tab.isPaused(false);
  await app.hearsSignal(1, "Sounding");
  app.say("stop 1");
  await tab.isPaused(true);
  await tab.hasVolume(0.8);
  expect(app.lines.filter((line) => line.includes("Paused"))).toEqual([]);
});

test("fades out before the next video", async ({ stage }) => {
  const { app } = stage;
  const tab = await stage.begin();
  app.say(`play 1 ${VIDEOS.long} 0`);
  await app.hearsSignal(1, "Sounding");
  app.say(`play 2 ${VIDEOS.other} 0`);
  await expect.poll(async () => (await tab.look()).volume).toBeLessThan(READING * 0.7);
  await app.hearsSignal(2, "Sounding");
  expect((await tab.look()).address).toContain(VIDEOS.other);
  await tab.hasVolume(READING);

  // Only the last of several quick choices plays.
  app.say(`play 3 ${VIDEOS.long} 0`);
  app.say(`play 4 ${VIDEOS.ad} 0`);
  app.say(`play 5 ${VIDEOS.long} 10`);
  await app.hearsSignal(5, "Sounding");
  expect((await tab.look()).address).toBe(`/watch?v=${VIDEOS.long}&t=10s`);
  expect(app.lines.filter((line) => /play: [34]/.test(line))).toEqual([]);
});

test("leaves an ad alone", async ({ stage }) => {
  const { app } = stage;
  const tab = await stage.begin();
  app.say(`play 1 ${VIDEOS.ad} 40`);
  await app.hearsSignal(1, "Holding");
  app.say("volume 0.1");
  await app.hearsSignal(1, "Sounding");
  const { log, time } = await tab.look();
  expect(log.filter((line) => line.startsWith("ad"))).toEqual([
    "ad playing",
    "ad pause",
    "ad ended",
  ]);
  expect(time).toBeGreaterThan(40);
  await tab.hasVolume(READING * 0.1);

  app.say(`play 2 ${VIDEOS.middle} 0`);
  await app.hearsSignal(2, "Sounding");
  await app.hearsSignal(2, "Holding");
  await tab.hasVolume(1);
  await app.hearsSignal(2, "Sounding");
  // The page got its own volume back once, and nothing else touched the ad.
  expect((await tab.look()).log.filter((line) => line === "ad volumechange")).toHaveLength(1);
  await tab.hasVolume(READING * 0.1);
  expect(app.lines.filter((line) => /Ended|Paused|Taken/.test(line))).toEqual([]);
});

test("lets an ad end before the next video", async ({ stage }) => {
  const { app } = stage;
  const tab = await stage.begin();
  const endedAds = (): Promise<string | null> => tab.run('sessionStorage.getItem("ended ads")');
  app.say(`play 1 ${VIDEOS.middle} 0`);
  await app.hearsSignal(1, "Sounding");
  await app.hearsSignal(1, "Holding");
  app.say(`play 2 ${VIDEOS.middle} 0`);
  await app.hearsSignal(2, "Holding");
  expect((await tab.look()).isPaused).toBe(false);
  await app.hearsSignal(2, "Sounding");
  expect(await endedAds()).toBe("1");

  // Without music the ad stops, and it goes on before the next video.
  await app.hearsSignal(2, "Holding");
  app.say("stop 2");
  await tab.isPaused(true);
  app.say(`play 3 ${VIDEOS.long} 0`);
  await app.hearsSignal(3, "Holding");
  await tab.isPaused(false);
  await app.hearsSignal(3, "Sounding");
  expect(await endedAds()).toBe("2");
});

test("lets the ad after a video end", async ({ stage }) => {
  const { app } = stage;
  const tab = await stage.begin();
  const endedAds = (): Promise<string | null> => tab.run('sessionStorage.getItem("ended ads")');
  app.say(`play 1 ${VIDEOS.after} 0`);
  await app.hearsSignal(1, "Ended");
  app.say(`play 2 ${VIDEOS.after} 0`);
  await app.hearsSignal(2, "Holding");
  expect((await tab.look()).isPaused).toBe(false);
  await app.hearsSignal(2, "Sounding");
  expect(await endedAds()).toBe("1");

  // Nobody wants another video. The ad ends, and the next video of the page does not play.
  await app.hearsSignal(2, "Ended");
  await expect.poll(async () => (await tab.look()).address).toContain(VIDEOS.other);
  expect(await endedAds()).toBe("2");
  await tab.isPaused(true);
});

test("hears the end of a video that was paused just before", async ({ stage }) => {
  const { app } = stage;
  const tab = await stage.begin();
  app.say(`play 1 ${VIDEOS.short} 0`);
  await app.hearsSignal(1, "Sounding");
  app.say("pause 1");
  await tab.isPaused(true);
  await tab.run('document.querySelector("video").currentTime = 3.9');
  app.say("resume 1");
  await app.hearsSignal(1, "Ended");
});

test("gives the tab to the person who goes back", async ({ stage }) => {
  const { app } = stage;
  const tab = await stage.begin();
  app.say(`play 1 ${VIDEOS.short} 0`);
  await app.hearsSignal(1, "Ended");
  await expect.poll(async () => (await tab.look()).address).toContain(VIDEOS.other);
  await tab.isPaused(true);
  await tab.run("history.back()");
  await app.hearsSignal(1, "Taken");
  await app.hears("Over");
});

test("stops the video that YouTube starts by itself", async ({ stage }) => {
  const { app } = stage;
  const tab = await stage.begin();
  app.say(`play 1 ${VIDEOS.short} 0`);
  await app.hearsSignal(1, "Sounding");
  await app.hearsSignal(1, "Ended");
  await expect.poll(async () => (await tab.look()).address).toContain(VIDEOS.other);
  await tab.isPaused(true);
  await tab.page.waitForTimeout(1500);
  await tab.isPaused(true);
  app.say(`play 2 ${VIDEOS.long} 0`);
  await app.hearsSignal(2, "Sounding");
  expect(app.lines).not.toContain("Over");
});

test("says which videos do not work", async ({ stage }) => {
  const { app } = stage;
  await stage.begin();
  app.say(`play 1 ${VIDEOS.unavailable} 0`);
  await app.hearsSignal(1, "Unavailable");
  app.say(`play 2 ${VIDEOS.broken} 0`);
  await app.hearsSignal(2, "Failed");
  app.say(`play 3 ${VIDEOS.long} 0`);
  await app.hearsSignal(3, "Sounding");
});

test("ends the session when it does not know the page", async ({ stage }) => {
  const { app } = stage;
  const tab = await stage.begin();
  app.say(`play 1 ${VIDEOS.strange} 0`);
  await app.hears("Over");
  await app.hears("Status Strange");
  expect((await tab.look()).address).toContain(VIDEOS.strange);
});

test("respects the pause of the person", async ({ stage }) => {
  const { app } = stage;
  const tab = await stage.begin();
  app.say(`play 1 ${VIDEOS.long} 0`);
  await app.hearsSignal(1, "Sounding");
  await tab.run('document.querySelector("video").pause()');
  await app.hearsSignal(1, "Paused");
  await tab.page.waitForTimeout(1000);
  await tab.isPaused(true);
  await tab.run('void document.querySelector("video").play()');
  await app.hearsSignal(1, "Resumed");
  await app.hearsSignal(1, "Sounding");
});

test("gives the tab to the person who clicks on another video", async ({ stage }) => {
  const { app } = stage;
  const tab = await stage.begin();
  app.say(`play 7 ${VIDEOS.long} 0`);
  await app.hearsSignal(7, "Sounding");
  await tab.page.click("#next");
  await app.hearsSignal(7, "Taken");
  await app.hears("Over");
  await tab.hasVolume(1);
  app.say(`play 8 ${VIDEOS.long} 0`);
  await tab.page.waitForTimeout(2000);
  const look = await tab.look();
  expect(look.address).toContain(VIDEOS.other);
  expect(look.isPaused).toBe(false);
});

test("ends when the person leaves or closes the tab", async ({ stage }) => {
  const { app } = stage;
  const first = await stage.begin();
  app.say(`play 1 ${VIDEOS.long} 0`);
  await app.hearsSignal(1, "Sounding");
  await first.page.goto(`https://www.youtube.com/watch?v=${VIDEOS.other}`);
  await app.hearsSignal(1, "Taken");
  await app.hears("Over");

  const second = await stage.begin();
  app.say(`play 2 ${VIDEOS.long} 0`);
  await app.hearsSignal(2, "Sounding");
  await second.page.close();
  await app.hearsSignal(2, "Taken");
  await app.hears("Over");
  await first.isPaused(false);
});

test("pauses when the app is killed", async ({ stage }) => {
  const { app } = stage;
  const tab = await stage.begin();
  app.say(`play 1 ${VIDEOS.long} 0`);
  await app.hearsSignal(1, "Sounding");
  app.kill();
  await tab.isPaused(true);
  await tab.hasVolume(1);
});

test("pauses when the app ends the session or starts another one", async ({ stage }) => {
  const { app } = stage;
  const first = await stage.begin();
  app.say(`play 1 ${VIDEOS.long} 0`);
  await app.hearsSignal(1, "Sounding");
  const second = await stage.begin();
  await first.isPaused(true);
  app.say(`play 2 ${VIDEOS.long} 0`);
  await app.hearsSignal(2, "Sounding");
  app.say("end");
  await second.isPaused(true);
});

test("pauses when the browser stops the extension", async ({ stage }) => {
  const { app, context } = stage;
  const tab = await stage.begin();
  app.say(`play 1 ${VIDEOS.long} 0`);
  await app.hearsSignal(1, "Sounding");
  const session = await context.newCDPSession(tab.page);
  await session.send("ServiceWorker.enable");
  await session.send("ServiceWorker.stopAllWorkers");
  await tab.isPaused(true);
  await app.hears("Over");
});

test("does not touch other tabs", async ({ stage }) => {
  const { app } = stage;
  const before = await stage.open(`https://www.youtube.com/watch?v=${VIDEOS.long}`);
  await before.isPaused(false);
  await stage.begin();
  const after = await stage.open(`https://www.youtube.com/watch?v=${VIDEOS.long}`);
  const marked = await stage.open(
    `https://www.youtube.com/watch?v=${VIDEOS.long}#readsonance=${"0".repeat(32)}`,
  );
  app.say(`play 1 ${VIDEOS.other} 0`);
  await app.hearsSignal(1, "Sounding");
  app.say("volume 0.2");
  app.say("pause 1");
  await after.page.waitForTimeout(1500);
  for (const tab of [before, after, marked]) {
    const look = await tab.look();
    expect(look.address).toContain(VIDEOS.long);
    expect(look.log).toEqual(["video playing"]);
    expect(look.isPaused).toBe(false);
  }
  expect(app.lines).not.toContain("Over");
});

test.describe("in a browser that waits for a click", () => {
  test.use({ canPlay: false });

  test("says it, and plays after one click", async ({ stage }) => {
    const { app } = stage;
    const tab = await stage.begin();
    app.say(`play 1 ${VIDEOS.long} 0`);
    await app.hearsSignal(1, "Blocked");
    await tab.page.mouse.click(30, 100);
    await tab.run('void document.querySelector("video").play()');
    await app.hearsSignal(1, "Sounding");
    app.say(`play 2 ${VIDEOS.other} 0`);
    await app.hearsSignal(2, "Sounding");
    expect(app.lines.filter((line) => line.includes("Blocked"))).toHaveLength(1);
  });
});

test("adds the video of a tab while another one plays", async ({ stage }) => {
  const { app } = stage;
  const music = await stage.begin();
  app.say(`play 1 ${VIDEOS.other} 0`);
  await app.hearsSignal(1, "Sounding");
  await stage.open(`https://www.youtube.com/watch?v=${VIDEOS.long}`);
  await stage.press();
  await app.hears(`Add ${VIDEOS.long} The sea - live`);
  await expect.poll(() => stage.button()).toEqual({ text: "✓", title: ADDED });
  await stage.press();
  await app.hears(`Add ${VIDEOS.long} The sea - live`);
  await expect.poll(() => stage.button()).toEqual({ text: "✓", title: KNOWN });
  await music.isPaused(false);
  app.say("pause 1");
  await music.isPaused(true);
  expect(app.lines).not.toContain("Over");
  expect(app.lines.filter((line) => line === "Connected")).toHaveLength(1);
});

test("says why it cannot add a video", async ({ stage }) => {
  const { app } = stage;
  await stage.open("https://www.youtube.com/");
  await stage.press();
  await expect.poll(() => stage.button()).toEqual({ text: "!", title: NO_VIDEO });
  await stage.open(`https://www.youtube.com/watch?v=${VIDEOS.long}`);
  app.kill();
  await stage.press();
  await expect.poll(() => stage.button()).toEqual({ text: "!", title: NO_APP });
});
