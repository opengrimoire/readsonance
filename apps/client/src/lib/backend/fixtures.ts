import type { Outline, SourceFormat, Warning } from "../../converter/protocol.ts";
import type { Locator } from "../reader/locator.ts";
import { progressAt } from "../reader/progress.ts";
import { FIXTURE_INVITATION, FixtureDevices } from "./devices-fixture.ts";
import type { FixtureVideo } from "./music-fixtures.ts";
import {
  entryOf,
  FIXTURE_FOLDERS,
  FIXTURE_TRACKS,
  FIXTURE_VIDEOS,
  tagsOf,
  UNKNOWN,
} from "./music-fixtures.ts";
import { FixturePhone } from "./phone-fixture.ts";
import { FixturePlayer } from "./player-fixture.ts";
import type { PlaceElsewhere } from "./devices.ts";
import type { Correction, TagsSummary } from "./tags.ts";
import type {
  AddedFile,
  AnalysisStatus,
  Backend,
  BookEntry,
  Conversion,
  Chapter,
  Found,
  MusicFolder,
  MusicOverview,
  ScanStatus,
  SettingName,
  Subject,
  TrackEntry,
  TrackNames,
  VideoEntry,
  YoutubeOverview,
  YoutubeStatus,
} from "./types.ts";

/** What Rust reads in a fixture. See `fixtures/README.md`. */
export interface ExpectedBook {
  readonly title: string | null;
  readonly authors: readonly string[];
  readonly language: string | null;
  readonly cover: string | null;
  readonly sections: readonly {
    readonly path: string;
    readonly length: number;
    readonly paragraphs: readonly {
      readonly offset: number;
      readonly context: number;
      readonly start: string;
    }[];
  }[];
  readonly chapters: readonly Chapter[];
  readonly found: readonly Found[];
}

const EXPECTED = import.meta.glob<ExpectedBook>("../../../../../fixtures/locators/*.json", {
  eager: true,
  import: "default",
});
const FILES = import.meta.glob<string>("../../../../../fixtures/books/**/*", {
  eager: true,
  query: "?url",
  import: "default",
});

/** Every fixture, by the name of its folder. */
export const FIXTURES: ReadonlyMap<string, ExpectedBook> = new Map(
  Object.entries(EXPECTED).map(([path, book]) => [path.replace(/^.*\/|\.json$/g, ""), book]),
);

function filesOf(id: string): Map<string, string> {
  const root = `/fixtures/books/${id}/`;
  return new Map(
    Object.entries(FILES).flatMap(([path, address]) => {
      const at = path.indexOf(root);
      return at < 0 ? [] : [[path.slice(at + root.length), address] as const];
    }),
  );
}

/** The states that `?analysis=` can choose for the book. */
const ANALYSIS: Readonly<Record<string, AnalysisStatus>> = {
  ask: { state: "needs-model", bytes: 135_390_915, declined: false },
  declined: { state: "needs-model", bytes: 135_390_915, declined: true },
  downloading: { state: "downloading", done: 52_000_000, total: 135_390_915 },
  reading: { state: "working", done: 0.37 },
  waiting: { state: "waiting", done: 0.37 },
  failed: { state: "failed", problem: "download", detail: "" },
};

const BRAVE = { kind: "brave", name: "Brave", access: "new" } as const;
const SNAP = { kind: "chromium", name: "Chromium", access: "closed" } as const;
const NEW_YOUTUBE: YoutubeOverview = {
  browsers: [BRAVE, { kind: "chrome", name: "Google Chrome", access: "new" }, SNAP],
  chosen: null,
  connected_before: false,
  folder: "/home/ana/.local/share/org.opengrimoire.readsonance/browser/extension",
  status: "idle",
};
/** The states that `?youtube=` can choose. */
const YOUTUBE: Readonly<Record<string, YoutubeOverview | null>> = {
  never: null,
  "no-browser": { ...NEW_YOUTUBE, browsers: [SNAP] },
  silent: { ...NEW_YOUTUBE, chosen: "brave", status: "silent" },
  ready: { ...NEW_YOUTUBE, chosen: "brave", connected_before: true },
};

/** What came out of a conversion. */
export interface Converted {
  readonly outline: Outline | null;
  readonly warnings: readonly Warning[];
  readonly failure: { readonly reason: string; readonly detail: string } | null;
  readonly parts: ReadonlyMap<string, ArrayBuffer>;
}

/** The state of the fake library. An address such as `?books=alice,quiroga&place=alice:1:200` sets it. */
class FixtureBackend implements Backend {
  /** Other content for some files of the books. `null` makes a file fail. */
  readonly changes = new Map<string, string | null>();
  /** The PDF files that some books came from. */
  readonly originals = new Map<string, ArrayBuffer>();
  readonly #books: string[];
  #opened: string | null;
  readonly #places = new Map<string, Locator>();
  readonly #settings = new Map<SettingName, unknown>();
  readonly #analysis: Record<Subject, AnalysisStatus>;
  #folders: MusicFolder[];
  #scan: ScanStatus = { state: "idle" };
  #youtube: YoutubeOverview | null;
  readonly #onYoutube = new Set<(status: YoutubeStatus) => void>();
  readonly #said = new Map<string, readonly Correction[]>();
  #videos: readonly FixtureVideo[];
  readonly #onVideo = new Set<() => void>();
  readonly #onBooks = new Set<(books: readonly string[]) => void>();
  readonly #onOpened = new Set<() => void>();
  readonly #onConversion = new Set<(conversion: Conversion | null) => void>();
  #conversion: {
    readonly about: Conversion;
    readonly content: ArrayBuffer;
    readonly resolve: (result: Converted) => void;
  } | null = null;
  readonly #conversionParts = new Map<string, ArrayBuffer>();
  readonly #onTracks = new Set<() => void>();
  readonly #onAnalysis = new Map<Subject, (status: AnalysisStatus) => void>();
  /** The player. The tests change its state. */
  readonly music: FixturePlayer;
  /** The other devices. The tests change their state. */
  readonly others: FixtureDevices;
  /** Where the person read last on another device. */
  elsewhere: PlaceElsewhere | null = null;
  /** The fake phone, with `?phone`. */
  readonly phone: FixturePhone | null;
  /** What the reader asked for. The tests read it. */
  readonly links: string[] = [];
  /** Where the person asked the music to play. The tests read it. */
  readonly asked: { readonly device: string; readonly replaces: boolean }[] = [];

  constructor(options: URLSearchParams) {
    this.phone = options.has("phone") ? new FixturePhone() : null;
    this.#books = (options.get("books") ?? "alice,quiroga").split(",").filter(Boolean);
    this.#opened = options.get("open");
    const place = options.get("place")?.split(":");
    if (place?.[0]) {
      const [id, section, offset] = place;
      this.#places.set(id, { section: Number(section), offset: Number(offset), context: 0 });
    }
    const style = Object.fromEntries(
      ["theme", "font", "flow"].flatMap((name) => {
        const value = options.get(name);
        return value ? [[name, value]] : [];
      }),
    );
    this.#settings.set("reading", style);
    const book = ANALYSIS[options.get("analysis") ?? ""] ?? { state: "complete" };
    const music = ANALYSIS[options.get("listening") ?? ""] ?? { state: "complete" };
    this.#analysis = { book, music };
    const youtube = YOUTUBE[options.get("youtube") ?? ""];
    this.#youtube = youtube === undefined ? NEW_YOUTUBE : youtube;
    const isEmpty = options.get("music") === "none";
    this.#folders = isEmpty ? [] : [...FIXTURE_FOLDERS];
    this.#videos = isEmpty ? [] : FIXTURE_VIDEOS;
    this.music = new FixturePlayer(options.get("player"), options.get("where"), (track) =>
      this.#isBlocked(track),
    );
    this.others = new FixtureDevices(options.get("devices"));
    const further = options.get("further")?.split(":");
    if (further) {
      const [section, offset] = further;
      const there = { section: Number(section), offset: Number(offset), context: 0 };
      this.elsewhere = { device: "Phone", place: there };
    }
    if (options.get("scan") === "running") this.#scan = { state: "scanning", done: 40, total: 212 };
  }

  /** The last place that the reader saved. */
  placeOf(id: string): Locator | null {
    return this.#places.get(id) ?? null;
  }

  #entry(id: string): BookEntry {
    const book = this.#expected(id);
    const place = this.#places.get(id);
    return {
      id,
      title: book.title,
      authors: book.authors,
      language: book.language,
      progress: place ? progressAt(book.sections, place.section, place.offset) : null,
      cover: book.cover !== null,
    };
  }

  #expected(id: string): ExpectedBook {
    const book = FIXTURES.get(id);
    if (!book) throw new Error(`There is no fixture ${id}`);
    return book;
  }

  #changed(path: string): string | undefined {
    const text = this.changes.get(path);
    if (text === null) throw new Error(`${path} is damaged`);
    return text;
  }

  async #file(id: string, path: string): Promise<Response | null> {
    const address = filesOf(id).get(path);
    return address === undefined ? null : fetch(address);
  }

  listBooks = (): Promise<BookEntry[]> => Promise.resolve(this.#books.map((id) => this.#entry(id)));

  chooseBooks = (): Promise<AddedFile[]> => {
    const missing = [...FIXTURES.keys()].find((id) => !this.#books.includes(id));
    const id = missing ?? "alice";
    if (missing) this.#books.push(missing);
    return Promise.resolve([
      { name: `${id}.epub`, book: id, new: missing !== undefined, warnings: [], error: null },
      {
        name: "notes.txt",
        book: null,
        new: false,
        warnings: [],
        error: { code: "not-a-book", detail: "" },
      },
    ]);
  };

  removeBook = (id: string): Promise<void> => {
    this.#books.splice(this.#books.indexOf(id), 1);
    this.#places.delete(id);
    return Promise.resolve();
  };

  cover = async (id: string): Promise<Blob | null> => {
    const { cover } = this.#expected(id);
    const file = cover === null ? null : await this.#file(id, cover);
    return file && (await file.blob());
  };

  openedWith: Backend["openedWith"] = () => {
    const book = this.#opened;
    this.#opened = null;
    return Promise.resolve(
      book ? { name: book, book, new: false, warnings: [], error: null } : null,
    );
  };

  onBookOpened: Backend["onBookOpened"] = (listener) => {
    this.#onOpened.add(listener);
    return Promise.resolve(() => {
      this.#onOpened.delete(listener);
    });
  };

  /** Opens a book from outside, as a second start of the app does. */
  openFromSystem(book: string): void {
    this.#opened = book;
    for (const listener of this.#onOpened) listener();
  }

  openBook: Backend["openBook"] = async (id) => {
    const { sections, chapters } = this.#expected(id);
    this.music.open(id, sections, this.placeOf(id) ?? { section: 0, offset: 0, context: 0 });
    const files = [...filesOf(id).keys()].map((path) => ({ path, size: 1 }));
    return Promise.resolve({
      sections,
      chapters,
      files,
      format: this.originals.has(id) ? "pdf" : "epub",
      place: this.placeOf(id),
      elsewhere: this.elsewhere,
    });
  };

  closeBook = (): Promise<void> => {
    this.music.close();
    return Promise.resolve();
  };

  readText = async (id: string, path: string): Promise<string | null> =>
    this.#changed(path) ?? (await this.#file(id, path))?.text() ?? null;

  readFile = async (id: string, path: string): Promise<ArrayBuffer | null> =>
    this.#changed(path) === undefined
      ? ((await this.#file(id, path))?.arrayBuffer() ?? null)
      : null;

  originalFile = (id: string): Promise<ArrayBuffer> => {
    const original = this.originals.get(id);
    if (!original) throw new Error(`${id} is not a PDF file`);
    return Promise.resolve(original.slice(0));
  };

  savePlace = (id: string, place: Locator): Promise<void> => {
    this.#places.set(id, place);
    this.music.move(id, place);
    return Promise.resolve();
  };

  resolvePlace = (): Promise<null> => Promise.resolve(null);

  search = (id: string): Promise<readonly Found[]> => Promise.resolve(this.#expected(id).found);

  openLink = (address: string): Promise<void> => {
    this.links.push(address);
    return Promise.resolve();
  };

  analysisStatus = (subject: Subject): Promise<AnalysisStatus> =>
    Promise.resolve(this.#analysis[subject]);

  resumeAnalysis = (subject: Subject): Promise<void> =>
    this.#changeAnalysis(subject, { state: "working", done: 0 });

  stopAnalysis = (subject: Subject): Promise<void> => {
    const status = this.#analysis[subject];
    return this.#changeAnalysis(
      subject,
      status.state === "needs-model" ? { ...status, declined: true } : { state: "stopped" },
    );
  };

  onAnalysisChanged: Backend["onAnalysisChanged"] = (subject, listener) => {
    this.#onAnalysis.set(subject, listener);
    return Promise.resolve(() => {
      this.#onAnalysis.delete(subject);
    });
  };

  #changeAnalysis(subject: Subject, status: AnalysisStatus): Promise<void> {
    this.#analysis[subject] = status;
    this.#onAnalysis.get(subject)?.(status);
    return Promise.resolve();
  }

  musicOverview = (): Promise<MusicOverview> => {
    const count = { tracks: this.#tracks().length, heard: 0, failed: 1 };
    const failed = [{ path: "/home/ana/Music/old/interview.ra", problem: "unsupported" }] as const;
    return Promise.resolve({ folders: [...this.#folders], count, failed });
  };

  chooseMusicFolder = (): Promise<boolean> => {
    const folder = FIXTURE_FOLDERS.find(({ id }) => this.#folders.every((own) => own.id !== id));
    if (folder) this.#folders.push(folder);
    this.#tellTracks();
    return Promise.resolve(folder !== undefined);
  };

  removeMusicFolder = (id: number): Promise<void> => {
    this.#folders = this.#folders.filter((folder) => folder.id !== id);
    this.#tellTracks();
    return Promise.resolve();
  };

  scanMusic = (): Promise<void> => Promise.resolve();

  scanStatus = (): Promise<ScanStatus> => Promise.resolve(this.#scan);

  onScanChanged = (): Promise<() => void> => Promise.resolve(() => undefined);

  listTracks = (): Promise<readonly TrackEntry[]> => Promise.resolve(this.#tracks());

  trackTags = (tracks: readonly string[]): Promise<TagsSummary> => {
    const isVideo = this.#videos.some(({ video }) => tracks.includes(video));
    const said = tracks.map((id) => this.#said.get(id) ?? []);
    return Promise.resolve(tagsOf(said, isVideo ? UNKNOWN : undefined));
  };

  listBlocked = (): Promise<readonly TrackNames[]> => {
    const videos = this.#videos.map((video) => ({
      id: video.video,
      title: video.title,
      artist: null,
      album: null,
    }));
    return Promise.resolve([...FIXTURE_TRACKS, ...videos].filter(({ id }) => this.#isBlocked(id)));
  };

  #isBlocked(track: string): boolean {
    return tagsOf([this.#said.get(track) ?? []]).blocked;
  }

  stage: Backend["stage"] = () => Promise.resolve(this.music.stage);

  controlPlayer: Backend["controlPlayer"] = (control) => {
    this.music.control(control);
    return Promise.resolve();
  };

  onStageChanged: Backend["onStageChanged"] = (listener) =>
    Promise.resolve(this.music.listen(listener));

  playOn: Backend["playOn"] = (device, replaces) => {
    this.asked.push({ device, replaces });
    this.music.playAt({ state: "there", device, is_connected: true });
    return Promise.resolve();
  };

  playHere = (): Promise<void> => {
    this.music.playAt({ state: "here", notice: null });
    return Promise.resolve();
  };

  dismissNotice: Backend["dismissNotice"] = () => this.playHere();

  chooseForBook: Backend["chooseForBook"] = (id, choice) => {
    this.music.choose(id, choice);
    return Promise.resolve();
  };

  bookScenes: Backend["bookScenes"] = () => Promise.resolve(this.music.scenes?.all() ?? null);

  sceneDetails: Backend["sceneDetails"] = (_id, place) => {
    const { status } = this.music.player;
    const isElsewhere = this.music.stage.place.state === "there";
    const playing = "track" in status && !isElsewhere ? status : null;
    const scene = this.music.scenes?.details(place, playing) ?? null;
    return Promise.resolve(scene && isElsewhere ? { ...scene, track: null, reasons: [] } : scene);
  };

  sceneTracks: Backend["sceneTracks"] = (_id, place, query) =>
    Promise.resolve(this.music.scenes?.tracks(place, query) ?? []);

  bookCharacters: Backend["bookCharacters"] = () => {
    const { characters, place } = this.music;
    const list = place && characters?.all(place);
    return Promise.resolve(list ? { search: "done", list } : null);
  };

  characterTracks: Backend["characterTracks"] = (_id, place, query) =>
    Promise.resolve(this.music.characters?.tracks(place, query) ?? []);

  correctTracks: Backend["correctTracks"] = (tracks, corrections) => {
    for (const id of tracks) this.#said.set(id, [...(this.#said.get(id) ?? []), ...corrections]);
    this.#tellTracks();
    this.music.leaveBlocked();
    return Promise.resolve();
  };

  onTracksChanged: Backend["onTracksChanged"] = (listener) => {
    this.#onTracks.add(listener);
    return Promise.resolve(() => {
      this.#onTracks.delete(listener);
    });
  };

  #tracks(): readonly TrackEntry[] {
    if (this.#folders.length === 0) return [];
    return FIXTURE_TRACKS.map((track) => {
      const tags = tagsOf([this.#said.get(track.id) ?? []]);
      const vocals = tags.vocals.chosen ? tags.vocals.value : track.vocals;
      return { ...track, vocals, blocked: tags.blocked };
    });
  }

  #tellTracks(): void {
    for (const listener of this.#onTracks) listener();
  }

  youtubeOverview = (): Promise<YoutubeOverview | null> => Promise.resolve(this.#youtube);

  chooseBrowser: Backend["chooseBrowser"] = (kind) => {
    if (this.#youtube) this.#youtube = { ...this.#youtube, chosen: kind, connected_before: false };
    return Promise.resolve();
  };

  startYoutube = (): Promise<void> => {
    this.tellYoutube("waiting");
    return Promise.resolve();
  };

  showExtension = (): Promise<void> => Promise.resolve();

  onYoutubeChanged: Backend["onYoutubeChanged"] = (listener) => {
    this.#onYoutube.add(listener);
    return Promise.resolve(() => {
      this.#onYoutube.delete(listener);
    });
  };

  /** Changes the state of the session, as the browser does. */
  tellYoutube(status: YoutubeStatus): void {
    if (!this.#youtube) return;
    const connected = status === "connected" || this.#youtube.connected_before;
    this.#youtube = { ...this.#youtube, status, connected_before: connected };
    for (const listener of this.#onYoutube) listener(status);
  }

  listVideos = (): Promise<readonly VideoEntry[]> =>
    Promise.resolve(this.#videos.map((video) => entryOf(video, this.#said)));

  addVideos: Backend["addVideos"] = (videos) => {
    this.#videos = [...videos, ...this.#videos];
    this.#tellTracks();
    return Promise.resolve();
  };

  renameVideo = (video: string, title: string): Promise<void> =>
    this.#changeVideo(video, { title });

  removeVideo = (video: string): Promise<void> => {
    this.#videos = this.#videos.filter((own) => own.video !== video);
    this.#tellTracks();
    return Promise.resolve();
  };

  setTwin = (video: string, twin: string | null): Promise<void> =>
    this.#changeVideo(video, { twin });

  onVideoAdded: Backend["onVideoAdded"] = (listener) => {
    this.#onVideo.add(listener);
    return Promise.resolve(() => {
      this.#onVideo.delete(listener);
    });
  };

  /** Adds a video, as the extension does. */
  addFromBrowser(video: string, title: string): void {
    void this.addVideos([{ video, title }]);
    for (const listener of this.#onVideo) listener();
  }

  #changeVideo(video: string, change: Partial<FixtureVideo>): Promise<void> {
    this.#videos = this.#videos.map((own) => (own.video === video ? { ...own, ...change } : own));
    this.#tellTracks();
    return Promise.resolve();
  }

  devices: Backend["devices"] = () => Promise.resolve(this.others.state);

  onDevicesChanged: Backend["onDevicesChanged"] = (listener) =>
    Promise.resolve(this.others.listen(listener));

  inviteDevice = (): Promise<void> => {
    this.others.tell({ invitation: FIXTURE_INVITATION });
    return Promise.resolve();
  };

  stopInviting = (): Promise<void> => {
    this.others.tell({ invitation: null });
    return Promise.resolve();
  };

  pairDevice: Backend["pairDevice"] = (code, address) => {
    this.others.pairings.push({ code, address });
    this.others.tell({ pairing: { state: "searching" } });
    return Promise.resolve();
  };

  removeDevice = (id: string): Promise<void> => {
    this.others.tell({ devices: this.others.state.devices.filter((own) => own.id !== id) });
    return Promise.resolve();
  };

  renameDevice = (name: string): Promise<void> => {
    this.others.tell({ name });
    return Promise.resolve();
  };

  lookForDevices = (): Promise<void> => Promise.resolve();

  booksElsewhere: Backend["booksElsewhere"] = () => Promise.resolve(this.others.elsewhere);

  fetchBook = (id: string): Promise<void> => {
    this.others.download(id, { here: 0, bytes: 0, trouble: null });
    return Promise.resolve();
  };

  stopFetching = (id: string): Promise<void> => {
    this.others.download(id, null);
    return Promise.resolve();
  };

  onBooksChanged: Backend["onBooksChanged"] = (listener) => {
    this.#onBooks.add(listener);
    return Promise.resolve(() => {
      this.#onBooks.delete(listener);
    });
  };

  placeElsewhere: Backend["placeElsewhere"] = () => Promise.resolve(this.elsewhere);

  /** Ends a download, as the other device does. */
  bringBook(id: string): void {
    this.#books.unshift(id);
    this.others.elsewhere = this.others.elsewhere.filter((book) => book.id !== id);
    this.others.download(id, null);
    this.tellBooks([id]);
  }

  /** Says that another device changed some books. */
  tellBooks(ids: readonly string[]): void {
    for (const listener of this.#onBooks) listener(ids);
  }

  readonly converterPage = "/converter/index.html";

  conversion = (): Promise<Conversion | null> => Promise.resolve(this.#conversion?.about ?? null);

  onConversionChanged: Backend["onConversionChanged"] = (listener) => {
    this.#onConversion.add(listener);
    return Promise.resolve(() => {
      this.#onConversion.delete(listener);
    });
  };

  /** Converts a file as the app does, and gives the parts of the new book. The tests call it. */
  convertFile(name: string, format: SourceFormat, content: ArrayBuffer): Promise<Converted> {
    return new Promise((resolve) => {
      this.#conversion = { about: { job: Date.now(), name, format }, content, resolve };
      this.#conversionParts.clear();
      this.#tellConversion();
    });
  }

  conversionFile = (): Promise<ArrayBuffer> => {
    if (!this.#conversion) throw new Error("There is no conversion");
    return Promise.resolve(this.#conversion.content.slice(0));
  };

  addConverted: Backend["addConverted"] = (_, name, content) => {
    this.#conversionParts.set(name, content);
    return Promise.resolve();
  };

  endConversion: Backend["endConversion"] = (_, outline, warnings) => {
    this.#endConversion({ outline, warnings, failure: null });
    return Promise.resolve();
  };

  failConversion: Backend["failConversion"] = (_, reason, detail) => {
    this.#endConversion({ outline: null, warnings: [], failure: { reason, detail } });
    return Promise.resolve();
  };

  #endConversion(result: Omit<Converted, "parts">): void {
    this.#conversion?.resolve({ ...result, parts: new Map(this.#conversionParts) });
    this.#conversion = null;
    this.#tellConversion();
  }

  #tellConversion(): void {
    for (const listener of this.#onConversion) listener(this.#conversion?.about ?? null);
  }

  readSetting = (name: SettingName): Promise<unknown> =>
    Promise.resolve(this.#settings.get(name) ?? null);

  saveSetting = (name: SettingName, value: object): Promise<void> => {
    this.#settings.set(name, value);
    return Promise.resolve();
  };

  onBooksAdded = (): Promise<() => void> => Promise.resolve(() => undefined);

  onFilesOver = (listener: (over: boolean) => void): Promise<() => void> => {
    const over = (): void => {
      listener(true);
    };
    window.addEventListener("dragenter", over);
    return Promise.resolve(() => {
      window.removeEventListener("dragenter", over);
    });
  };
}

/** The backend of the tests and the screenshots, in a normal browser and without Tauri. */
export const fixtureBackend = new FixtureBackend(new URLSearchParams(location.search));
