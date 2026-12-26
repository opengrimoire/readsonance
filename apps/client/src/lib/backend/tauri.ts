import { onBackButtonPress } from "@tauri-apps/api/app";
import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import { CONVERTER_VERSION } from "../../converter/protocol.ts";
import type { Locator } from "../reader/locator.ts";
import type { BookCharacters, CharacterTrack } from "./characters.ts";
import type { BookElsewhere, DevicesState, PlaceElsewhere } from "./devices.ts";
import type { Stage } from "./player.ts";
import type { BookScenes, SceneDetails, SceneTrack } from "./scenes.ts";
import type { TagsSummary } from "./tags.ts";
import type {
  AddedFile,
  AnalysisStatus,
  Backend,
  BookEntry,
  Conversion,
  Found,
  MusicOverview,
  OpenedBook,
  Phone,
  ScanStatus,
  SettingName,
  Subject,
  TrackEntry,
  TrackNames,
  Unsubscribe,
  VideoEntry,
  YoutubeOverview,
  YoutubeStatus,
} from "./types.ts";
import { BackendError, ERROR_CODES } from "./types.ts";

function toError(reason: unknown): BackendError {
  if (typeof reason === "object" && reason !== null && "code" in reason) {
    const code = ERROR_CODES.find((known) => known === reason.code);
    const detail = "detail" in reason && typeof reason.detail === "string" ? reason.detail : "";
    if (code) return new BackendError(code, detail);
  }
  return new BackendError("internal", String(reason));
}

/**
 * Calls a command of Rust. The types of the answers follow the structures in `src-tauri/src`, which
 * is part of the same program, so they are not checked again here.
 */
async function call<Answer>(
  command: string,
  values: Record<string, unknown> = {},
): Promise<Answer> {
  try {
    return await invoke<Answer>(command, values);
  } catch (reason) {
    throw toError(reason);
  }
}

/** Rust answers with no bytes when a file does not exist. */
async function callForFile(
  command: string,
  values: Record<string, unknown>,
): Promise<ArrayBuffer | null> {
  const bytes = await call<ArrayBuffer>(command, values);
  return bytes.byteLength > 0 ? bytes : null;
}

/** Writes bytes as text. The web view does it, so a large picture is fast. */
function toBase64(content: ArrayBuffer): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => {
      // The result is `data:TYPE;base64,TEXT`, or only `data:` for an empty file.
      resolve(typeof reader.result === "string" ? (reader.result.split(",")[1] ?? "") : "");
    };
    reader.onerror = () => {
      reject(reader.error ?? new Error("the content cannot be read"));
    };
    reader.readAsDataURL(new Blob([content]));
  });
}

/** These commands exist only in the app for phones. */
const PHONE: Phone = {
  onBack: async (listener) => {
    const pressed = await onBackButtonPress(() => {
      listener();
    });
    return () => {
      pressed.unregister().catch(console.error);
    };
  },
  leave: () => call<undefined>("leave_app"),
  paintBars: (color, isDark) => call<undefined>("paint_bars", { color, dark: isDark }),
};

/** The backend of the app. */
export const tauriBackend: Backend = {
  phone: navigator.userAgent.includes("Android") ? PHONE : null,

  listBooks: () => call<BookEntry[]>("list_books"),
  chooseBooks: () => call<AddedFile[]>("choose_books"),
  removeBook: (id) => call<undefined>("remove_book", { id }),
  async cover(id) {
    const image = await callForFile("book_cover", { id });
    return image && new Blob([image]);
  },
  openedWith: () => call<AddedFile | null>("opened_with"),
  onBookOpened: (listener): Promise<Unsubscribe> =>
    listen("book-opened", () => {
      listener();
    }),

  converterPage: convertFileSrc("index.html", "converter"),
  conversion: () => call<Conversion | null>("conversion"),
  onConversionChanged: (listener): Promise<Unsubscribe> =>
    listen<Conversion | null>("conversion-changed", (event) => {
      listener(event.payload);
    }),
  conversionFile: (job) => call<ArrayBuffer>("conversion_file", { job }),
  addConverted: async (job, name, content) =>
    call<undefined>("add_converted", { job, name, content: await toBase64(content) }),
  endConversion: (job, outline, warnings) =>
    call<undefined>("end_conversion", { job, outline, converter: CONVERTER_VERSION, warnings }),
  failConversion: (job, reason, detail) =>
    call<undefined>("fail_conversion", { job, reason, detail }),

  openBook: (id, session) => call<OpenedBook>("open_book", { id, session }),
  closeBook: (session) => call<undefined>("close_book", { session }),
  readText: (id, path) => call<string | null>("read_text", { id, path }),
  readFile: (id, path) => callForFile("read_file", { id, path }),
  originalFile: (id) => call<ArrayBuffer>("original_file", { id }),
  savePlace: (id, place, end) => call<undefined>("save_place", { id, place, end }),
  resolvePlace: (id, place) => call<Locator | null>("resolve_place", { id, place }),
  search: (id, query) => call<Found[]>("search_book", { id, query }),
  openLink: (address) => call<undefined>("open_link", { address }),

  analysisStatus: (subject) => call<AnalysisStatus>("analysis_status", { subject }),
  resumeAnalysis: (subject) => call<undefined>("resume_analysis", { subject }),
  stopAnalysis: (subject) => call<undefined>("stop_analysis", { subject }),
  onAnalysisChanged: (subject, listener): Promise<Unsubscribe> =>
    listen<{ subject: Subject; status: AnalysisStatus }>("analysis-changed", ({ payload }) => {
      if (payload.subject === subject) listener(payload.status);
    }),

  musicOverview: () => call<MusicOverview>("music_overview"),
  chooseMusicFolder: () => call<boolean>("choose_music_folder"),
  removeMusicFolder: (id) => call<undefined>("remove_music_folder", { id }),
  scanMusic: () => call<undefined>("scan_music"),
  scanStatus: () => call<ScanStatus>("scan_status"),
  onScanChanged: (listener): Promise<Unsubscribe> =>
    listen<ScanStatus>("scan-changed", (event) => {
      listener(event.payload);
    }),
  listTracks: () => call<TrackEntry[]>("list_tracks"),
  listBlocked: () => call<TrackNames[]>("list_blocked"),
  trackTags: (tracks) => call<TagsSummary>("track_tags", { tracks }),
  correctTracks: (tracks, corrections) =>
    call<undefined>("correct_tracks", { tracks, corrections }),
  onTracksChanged: (listener): Promise<Unsubscribe> =>
    listen("tracks-changed", () => {
      listener();
    }),

  stage: () => call<Stage>("player_view"),
  controlPlayer: (control) => call<undefined>("control_player", { control }),
  onStageChanged: (listener): Promise<Unsubscribe> =>
    listen<Stage>("player-changed", (event) => {
      listener(event.payload);
    }),
  playOn: (id, replaces) => call<undefined>("play_on", { id, replaces }),
  playHere: () => call<undefined>("play_here"),
  dismissNotice: () => call<undefined>("dismiss_notice"),
  chooseForBook: (id, choice) => call<undefined>("choose_for_book", { id, choice }),
  bookScenes: (id) => call<BookScenes | null>("book_scenes", { id }),
  sceneDetails: (id, place) => call<SceneDetails | null>("scene_details", { id, place }),
  sceneTracks: (id, place, query) => call<SceneTrack[]>("scene_tracks", { id, place, query }),
  bookCharacters: (id) => call<BookCharacters | null>("book_characters", { id }),
  characterTracks: (id, place, query) =>
    call<CharacterTrack[]>("character_tracks", { id, place, query }),

  youtubeOverview: () => call<YoutubeOverview | null>("youtube_overview"),
  chooseBrowser: (kind) => call<undefined>("choose_browser", { kind }),
  startYoutube: () => call<undefined>("start_youtube"),
  showExtension: () => call<undefined>("show_extension"),
  onYoutubeChanged: (listener): Promise<Unsubscribe> =>
    listen<YoutubeStatus>("youtube-changed", (event) => {
      listener(event.payload);
    }),

  listVideos: () => call<VideoEntry[]>("list_videos"),
  addVideos: (videos) => call<undefined>("add_videos", { videos }),
  renameVideo: (video, title) => call<undefined>("rename_video", { video, title }),
  removeVideo: (video) => call<undefined>("remove_video", { video }),
  setTwin: (video, twin) => call<undefined>("set_twin", { video, twin }),
  onVideoAdded: (listener): Promise<Unsubscribe> =>
    listen("video-added", () => {
      listener();
    }),

  devices: () => call<DevicesState>("devices_view"),
  onDevicesChanged: (listener): Promise<Unsubscribe> =>
    listen<DevicesState>("devices-changed", (event) => {
      listener(event.payload);
    }),
  inviteDevice: () => call<undefined>("invite_device"),
  stopInviting: () => call<undefined>("stop_inviting"),
  pairDevice: (code, address) => call<undefined>("pair_device", { code, address }),
  removeDevice: (id) => call<undefined>("remove_device", { id }),
  renameDevice: (name) => call<undefined>("rename_device", { name }),
  lookForDevices: () => call<undefined>("look_for_devices"),

  booksElsewhere: () => call<BookElsewhere[]>("books_elsewhere"),
  fetchBook: (id) => call<undefined>("fetch_book", { id }),
  stopFetching: (id) => call<undefined>("stop_fetching", { id }),
  onBooksChanged: (listener): Promise<Unsubscribe> =>
    listen<string[]>("books-changed", (event) => {
      listener(event.payload);
    }),
  placeElsewhere: (id, end) => call<PlaceElsewhere | null>("place_elsewhere", { id, end }),

  readSetting: (name: SettingName) => call<unknown>("read_setting", { name }),
  saveSetting: (name, value) => call<undefined>("save_setting", { name, value }),

  onBooksAdded: (listener): Promise<Unsubscribe> =>
    listen<AddedFile[]>("books-added", (event) => {
      listener(event.payload);
    }),
  onFilesOver: (listener): Promise<Unsubscribe> =>
    listen<boolean>("files-over", (event) => {
      listener(event.payload);
    }),
};
