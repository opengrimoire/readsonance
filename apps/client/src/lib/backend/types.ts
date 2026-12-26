import type { FailureReason, Outline, SourceFormat, Warning } from "../../converter/protocol.ts";
import type { Locator } from "../reader/locator.ts";
import type { BookChoice, Control, Stage } from "./player.ts";
import type { BookCharacters, CharacterTrack } from "./characters.ts";
import type { BookElsewhere, DevicesState, PlaceElsewhere } from "./devices.ts";
import type { BookScenes, SceneDetails, SceneTrack } from "./scenes.ts";
import type { Correction, TagsSummary, Vocals } from "./tags.ts";

/** A book in the library. */
export interface BookEntry {
  readonly id: string;
  readonly title: string | null;
  readonly authors: readonly string[];
  readonly language: string | null;
  /** How much of the text is read, from 0 to 1, or `null` when the book was never opened. */
  readonly progress: number | null;
  readonly cover: boolean;
}

/** Why a command failed. Each code has a text in the catalogs. */
export const ERROR_CODES = [
  "not-a-book",
  "protected",
  "closed-kindle",
  "password",
  "no-text",
  "stopped",
  "too-large",
  "file",
  "browser",
  "too-many-videos",
  "address",
  "folder-outside",
  "unknown-book",
  "request",
  "internal",
] as const;

/** One of the {@link ERROR_CODES}. */
export type ErrorCode = (typeof ERROR_CODES)[number];

/** An error of the backend that the interface can explain. */
export class BackendError extends Error {
  /** What kind of error it is. */
  readonly code: ErrorCode;

  /**
   * @param code - What kind of error it is.
   * @param detail - The technical reason.
   */
  constructor(code: ErrorCode, detail: string) {
    super(detail);
    this.name = "BackendError";
    this.code = code;
  }
}

/** A file that becomes an EPUB now. */
export interface Conversion {
  readonly job: number;
  readonly name: string;
  readonly format: SourceFormat;
}

/** What happened with one file that the person added. */
export interface AddedFile {
  /** The name of the file. */
  readonly name: string;
  /** The ID of the book, or `null` when it failed. */
  readonly book: string | null;
  /** Whether the library did not have the book. */
  readonly new: boolean;
  /** What the book does not have as the file. */
  readonly warnings: readonly Warning[];
  readonly error: { readonly code: ErrorCode; readonly detail: string } | null;
}

/** A section of a book, as Rust counts it. */
export interface SectionEntry {
  /** Its path in the archive. */
  readonly path: string;
  /** Its number of counted characters. */
  readonly length: number;
}

/** An entry of the table of contents. */
export interface Chapter {
  readonly title: string;
  /** How deep it is, from 0. */
  readonly depth: number;
  readonly start: Locator;
}

/** What the reader needs to show a book. */
export interface OpenedBook {
  readonly sections: readonly SectionEntry[];
  readonly chapters: readonly Chapter[];
  /** All files of the archive. */
  readonly files: readonly { readonly path: string; readonly size: number }[];
  /** The format of the file that the person added. */
  readonly format: SourceFormat | "epub";
  /** The last place on this device. */
  readonly place: Locator | null;
  /** A newer place on another device, when it is further. */
  readonly elsewhere: PlaceElsewhere | null;
}

/** A result of the search. */
export interface Found {
  readonly start: Locator;
  /** How many counted characters it has. */
  readonly length: number;
  readonly before: string;
  readonly text: string;
  readonly after: string;
}

/** What an analysis is about. */
export type Subject = "book" | "music";

/** What one of the analyses does now. */
export type AnalysisStatus =
  | { readonly state: "idle" | "stopped" | "complete" }
  | {
      readonly state: "needs-model";
      /** Size of the download. */
      readonly bytes: number;
      /** The person already said no, so the app does not ask again. */
      readonly declined: boolean;
    }
  | { readonly state: "downloading"; readonly done: number; readonly total: number }
  /** `done` is the part that is analyzed, from 0 to 1. A waiting one continues after the other. */
  | { readonly state: "working" | "waiting"; readonly done: number }
  | {
      readonly state: "failed";
      readonly problem: "download" | "disk" | "model" | "content";
      readonly detail: string;
    };

/** What the scan of the music folders does now. */
export type ScanStatus =
  | { readonly state: "idle" }
  /** `total` is 0 until the scan knows which files it has to open. */
  | { readonly state: "scanning"; readonly done: number; readonly total: number }
  | { readonly state: "failed"; readonly detail: string };

/** A folder with music. */
export interface MusicFolder {
  readonly id: number;
  readonly path: string;
}

/** Why the app cannot use a music file. Each one has a text in the catalogs. */
export type FileProblem = "unsupported" | "damaged" | "empty" | "limit" | "unreadable" | "name";

/** The folders, and how much of the music works. */
export interface MusicOverview {
  readonly folders: readonly MusicFolder[];
  readonly count: { readonly tracks: number; readonly heard: number; readonly failed: number };
  readonly failed: readonly { readonly path: string; readonly problem: FileProblem }[];
}

/** A track with a file on this device. */
export interface TrackEntry {
  readonly id: string;
  readonly title: string;
  readonly artist: string | null;
  readonly album: string | null;
  /** The number of the track in its album. */
  readonly number: number | null;
  readonly vocals: Vocals | null;
  /** Where its tags come from, or `null` when it has none. */
  readonly tags_from: "person" | "sound" | "assistant" | "words" | null;
  /** The person said that it never plays. */
  readonly blocked: boolean;
}

/** A track of any source, by its names. */
export interface TrackNames {
  readonly id: string;
  readonly title: string;
  readonly artist: string | null;
  readonly album: string | null;
}

/** A YouTube video that the person added. */
export interface VideoEntry {
  /** The ID that YouTube gives it. */
  readonly video: string;
  /** The ID of the track with its tags. It is the twin, when there is one. */
  readonly track: string;
  readonly title: string;
  readonly vocals: Vocals | null;
  /** The app does not know enough to play it well. */
  readonly needs_tags: boolean;
  /** The person said that it never plays. */
  readonly blocked: boolean;
  /** The track with the same recording, when the person said so. */
  readonly twin: TrackNames | null;
  /** A track that is probably the same. The person did not answer yet. */
  readonly offer: TrackNames | null;
}

/** A video that the person wants to add. */
export interface NewVideo {
  readonly video: string;
  readonly title: string;
}

/** A family of browsers that can load the extension. */
export type BrowserKind = "brave" | "chrome" | "chromium" | "edge";

/** What the session with a YouTube tab does now. */
export type YoutubeStatus =
  | "idle"
  /** The browser opens a tab. */
  | "waiting"
  /** The extension did not answer in time. It still can. */
  | "silent"
  /** The extension had another version. It loads the new one alone. */
  | "outdated"
  /** The page does not look as the extension expects. */
  | "strange"
  | "connected";

/** The browsers of this computer, and what the person chose. */
export interface YoutubeOverview {
  readonly browsers: readonly {
    readonly kind: BrowserKind;
    readonly name: string;
    /** A `closed` one comes from Snap or Flatpak, which do not let it reach the app. */
    readonly access: "ready" | "new" | "closed";
  }[];
  readonly chosen: BrowserKind | null;
  /** The extension answered at least once in the chosen browser. */
  readonly connected_before: boolean;
  /** The folder with the extension. */
  readonly folder: string;
  readonly status: YoutubeStatus;
}

/** The groups of choices that the backend keeps. */
export type SettingName = "reading" | "interface";

/** Stops a subscription. */
export type Unsubscribe = () => void;

/** What only a phone can do. */
export interface Phone {
  /** Tells each press of the back button. The system no longer closes the app with it. */
  onBack(listener: () => void): Promise<Unsubscribe>;
  /** Shows the screen of the phone. The music continues. */
  leave(): Promise<void>;
  /**
   * Gives the bars of the system the color of the page.
   *
   * @param color - A color such as `#fdfdfc`.
   * @param isDark - Whether their icons must be light.
   */
  paintBars(color: string, isDark: boolean): Promise<void>;
}

/** Everything that the interface asks from the app. The tests use another implementation. */
export interface Backend {
  /** The phone that shows the app, or `null` on a computer. */
  readonly phone: Phone | null;

  listBooks(): Promise<readonly BookEntry[]>;
  /** Lets the person choose files. The result is empty when they choose nothing. */
  chooseBooks(): Promise<readonly AddedFile[]>;
  removeBook(id: string): Promise<void>;
  cover(id: string): Promise<Blob | null>;
  /** Gives the file that the person opened from the system, once. */
  openedWith(): Promise<AddedFile | null>;
  /** Tells when the person opened one more file from the system. */
  onBookOpened(listener: () => void): Promise<Unsubscribe>;

  /** The address of the page that converts files, which runs in a frame. */
  readonly converterPage: string;
  /** Gives the file that waits for a conversion. */
  conversion(): Promise<Conversion | null>;
  onConversionChanged(listener: (conversion: Conversion | null) => void): Promise<Unsubscribe>;
  /** Starts a conversion again from its first part, and gives the content of the file. */
  conversionFile(job: number): Promise<ArrayBuffer>;
  addConverted(job: number, name: string, content: ArrayBuffer): Promise<void>;
  endConversion(job: number, outline: Outline, warnings: readonly Warning[]): Promise<void>;
  failConversion(job: number, reason: FailureReason | "stopped", detail: string): Promise<void>;

  /**
   * Opens a book, and closes the one before.
   *
   * @param id - The book.
   * @param session - A number from `newSession`. An older one than the last does nothing and fails.
   */
  openBook(id: string, session: number): Promise<OpenedBook>;
  /** Closes the book of a session. Nothing happens when a newer one is open. */
  closeBook(session: number): Promise<void>;
  readText(id: string, path: string): Promise<string | null>;
  readFile(id: string, path: string): Promise<ArrayBuffer | null>;
  /** The file that a book came from, before its conversion. */
  originalFile(id: string): Promise<ArrayBuffer>;
  /**
   * Stores what the page shows. The music follows it too.
   *
   * @param id - The book.
   * @param place - The first text on the page.
   * @param end - The offset after the last text on the page, in the same section.
   */
  savePlace(id: string, place: Locator, end: number): Promise<void>;
  /** Finds a place in the whole book, when the text of its section changed. */
  resolvePlace(id: string, place: Locator): Promise<Locator | null>;
  search(id: string, query: string): Promise<readonly Found[]>;
  openLink(address: string): Promise<void>;

  analysisStatus(subject: Subject): Promise<AnalysisStatus>;
  /** Continues an analysis. It downloads the model when it is missing. */
  resumeAnalysis(subject: Subject): Promise<void>;
  /** Stops an analysis or its download until the person continues it. */
  stopAnalysis(subject: Subject): Promise<void>;
  /** Tells each change of an analysis. */
  onAnalysisChanged(
    subject: Subject,
    listener: (status: AnalysisStatus) => void,
  ): Promise<Unsubscribe>;

  musicOverview(): Promise<MusicOverview>;
  /** Lets the person choose a folder with music. The answer is whether they chose one. */
  chooseMusicFolder(): Promise<boolean>;
  /** Forgets a folder. Its files stay as they are. */
  removeMusicFolder(id: number): Promise<void>;
  /** Looks for files that changed in the folders. */
  scanMusic(): Promise<void>;
  scanStatus(): Promise<ScanStatus>;
  onScanChanged(listener: (status: ScanStatus) => void): Promise<Unsubscribe>;
  listTracks(): Promise<readonly TrackEntry[]>;
  /** The tags of a track, or what several tracks have in common. */
  trackTags(tracks: readonly string[]): Promise<TagsSummary>;
  /** The tracks that the person never wants to hear. */
  listBlocked(): Promise<readonly TrackNames[]>;
  correctTracks(tracks: readonly string[], corrections: readonly Correction[]): Promise<void>;
  /** Tells when the tracks or their tags changed. */
  onTracksChanged(listener: () => void): Promise<Unsubscribe>;

  /** What plays now, and where. */
  stage(): Promise<Stage>;
  controlPlayer(control: Control): Promise<void>;
  onStageChanged(listener: (stage: Stage) => void): Promise<Unsubscribe>;
  /**
   * Plays the music of the open book on another device.
   *
   * @param device - The other device.
   * @param replaces - Whether the person knows that it plays for another one.
   */
  playOn(device: string, replaces: boolean): Promise<void>;
  /** Plays the music on this device again. */
  playHere(): Promise<void>;
  /** Forgets why the music does not play on the other device. */
  dismissNotice(): Promise<void>;
  /** Changes what the person wants to hear in a book. */
  chooseForBook(id: string, choice: BookChoice): Promise<void>;
  /** The scenes of the open book, or `null` before the player knows the book. */
  bookScenes(id: string): Promise<BookScenes | null>;
  /** The scene that contains a place, or `null` when it is ahead of the person. */
  sceneDetails(id: string, place: Locator): Promise<SceneDetails | null>;
  /**
   * The tracks that the person can choose for a scene, the best first.
   *
   * @param id - The book.
   * @param place - A place in the scene.
   * @param query - Words of their names, or nothing for the first tracks.
   */
  sceneTracks(id: string, place: Locator, query: string): Promise<readonly SceneTrack[]>;
  /** The characters whom the person has met, or `null` before the player knows the book. */
  bookCharacters(id: string): Promise<BookCharacters | null>;
  /**
   * The tracks that the person can choose for the theme of a character, the best first.
   *
   * @param id - The book.
   * @param place - The place of the character.
   * @param query - Words of their names, or nothing for the first tracks.
   */
  characterTracks(id: string, place: Locator, query: string): Promise<readonly CharacterTrack[]>;

  /** What the setup of YouTube shows, or `null` where it cannot work, such as on a phone. */
  youtubeOverview(): Promise<YoutubeOverview | null>;
  chooseBrowser(kind: BrowserKind): Promise<void>;
  /** Opens a tab for the music in the chosen browser. */
  startYoutube(): Promise<void>;
  /** Shows the folder of the extension in the file manager. */
  showExtension(): Promise<void>;
  onYoutubeChanged(listener: (status: YoutubeStatus) => void): Promise<Unsubscribe>;

  /** The videos of the person, the newest first. */
  listVideos(): Promise<readonly VideoEntry[]>;
  /** Adds videos. One that is already there keeps its name. */
  addVideos(videos: readonly NewVideo[]): Promise<void>;
  renameVideo(video: string, title: string): Promise<void>;
  removeVideo(video: string): Promise<void>;
  /** Says which track has the same recording as a video. `null` means none. */
  setTwin(video: string, twin: string | null): Promise<void>;
  /** Tells when the person added a new video in the browser. */
  onVideoAdded(listener: () => void): Promise<Unsubscribe>;

  devices(): Promise<DevicesState>;
  onDevicesChanged(listener: (state: DevicesState) => void): Promise<Unsubscribe>;
  /** Shows a code to pair another device. */
  inviteDevice(): Promise<void>;
  /** Hides the code, which then stops working. */
  stopInviting(): Promise<void>;
  /**
   * Pairs with the device that shows a code. The state of the devices says what came of it.
   *
   * @param code - The code.
   * @param address - Where the other device listens, or `null` to look for it.
   */
  pairDevice(code: string, address: string | null): Promise<void>;
  /** Stops trusting a device. */
  removeDevice(id: string): Promise<void>;
  /** Gives this device another name. */
  renameDevice(name: string): Promise<void>;
  /** Exchanges with every device now. */
  lookForDevices(): Promise<void>;

  /** The books that are only on other devices, the newest first. */
  booksElsewhere(): Promise<readonly BookElsewhere[]>;
  /** Brings a book from another device. */
  fetchBook(id: string): Promise<void>;
  stopFetching(id: string): Promise<void>;
  /** Tells which books changed because of another device. */
  onBooksChanged(listener: (books: readonly string[]) => void): Promise<Unsubscribe>;
  /**
   * The place where the person read last on another device, if it is newer and further.
   *
   * @param id - The book.
   * @param end - The last place on the screen.
   */
  placeElsewhere(id: string, end: Locator): Promise<PlaceElsewhere | null>;

  /** Reads choices. The caller checks them, because an older version can have written them. */
  readSetting(name: SettingName): Promise<unknown>;
  saveSetting(name: SettingName, value: object): Promise<void>;

  /** Tells when files that the person dropped on the window were added. */
  onBooksAdded(listener: (files: readonly AddedFile[]) => void): Promise<Unsubscribe>;
  /** Tells when files are over the window, and when they leave it. */
  onFilesOver(listener: (over: boolean) => void): Promise<Unsubscribe>;
}
