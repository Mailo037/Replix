import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { work } from "./work.svelte";

export type Kind = "clip" | "session" | "screenshot";
export type TrackKind = "game" | "app" | "mic" | "desktop";
export type Source = "game" | "screen" | "app";
export type Quality = "low" | "medium" | "high";
/** The format recordings are written in; exports are always H.264. */
export type Codec = "h264" | "hevc";
export type ToastPosition = "topLeft" | "topRight" | "bottomLeft" | "bottomRight";

export interface TrackMeta {
  name: string;
  kind: TrackKind;
  /** The program's full path, for its icon. */
  exe?: string;
}

export interface TrackEdit {
  enabled: boolean;
  volume: number;
  /** Where this track is heard, in seconds of the clip; the whole clip when left out. */
  start?: number;
  end?: number;
  /** Taken out of the clip: not shown and not exported. */
  removed?: boolean;
  /** Stretches where this track is silent, in seconds of the clip, while the others play on. */
  silent?: [number, number][];
}

export interface Draft {
  trimStart: number;
  trimEnd: number;
  tracks: TrackEdit[];
  /** Ranges taken out between start and end. */
  cuts: [number, number][];
  splits: number[];
  vertical: boolean;
  cropX: number;
  /** Where the frame sits top to bottom, 0 to 1. */
  cropY?: number;
  /** Frame height as a share of the video's. */
  cropScale?: number;
  /** All sound together: 1 as recorded, up to 2. */
  masterVolume?: number;
  /** Parts that play slower. */
  speeds?: Speed[];
  /** Words over the picture. */
  texts?: TextOverlay[];
}

/** A stretch of the clip that plays slower: 0.5 is half speed. In seconds of the clip. */
export interface Speed {
  start: number;
  end: number;
  factor: number;
}

/** Words over the picture, drawn by the page; the export lays the same drawing on top. */
export interface TextOverlay {
  text: string;
  /** Middle of the text in the frame (the 9:16 crop in that format), 0 to 1. */
  x: number;
  y: number;
  /** Letter size as a share of the frame's height. */
  size: number;
  /** The drawing's height as a share of the frame's height. */
  height: number;
  /** Shown from and to, in seconds of the clip. */
  start: number;
  end: number;
  /** The drawing as a PNG data URL. */
  png: string;
}

export interface Item {
  id: string;
  path: string;
  size: number;
  thumb: string | null;
  kind: Kind;
  title: string;
  game: string;
  created: number;
  duration: number;
  width: number;
  height: number;
  tracks: TrackMeta[];
  draft: Draft | null;
  favorite: boolean;
  seen: boolean;
  /** Moki could not read the file yet; its length and size follow on a later scan. */
  unread: boolean;
  /** Moments marked while recording or in the editor. */
  markers?: Marker[];
  /** Brought in from elsewhere; the space limit leaves it alone. */
  imported?: boolean;
  /** Words given to the clip to find it again. */
  tags?: string[];
}

/** A clip or session still being written; the library shows a placeholder for it. */
export interface PendingSave {
  id: string;
  kind: Kind;
  title: string;
  game: string;
  created: number;
  duration: number;
  /** A picture from the buffer, once made. */
  preview: string | null;
  /** The library item it became, until the library lists it. */
  item: string | null;
}

export interface Hotkeys {
  clip: string;
  screenshot: string;
  session: string;
  /** Marks a moment while recording. */
  marker: string;
}

/** A program that never ends up in a recording. */
export interface Excluded {
  exe: string;
  name: string;
  path?: string | null;
}

export interface Imported {
  count: number;
  /** Files left out: name and reason. */
  skipped: [string, string][];
}

/** One game or app's own settings; null keeps the general one. */
export interface Profile {
  exe: string;
  name: string;
  /** The program's full path, for its icon; profiles from before 0.1.8 have none. */
  path?: string | null;
  ignore: boolean;
  bufferSeconds: number | null;
  fps: number | null;
  quality: Quality | null;
  recordMic: boolean | null;
}

export interface StorageInfo {
  clips: number;
  exports: number;
  free: number;
}

export interface InputDevice {
  id: string;
  name: string;
  default: boolean;
}

export interface Settings {
  enabled: boolean;
  bufferSeconds: number;
  source: Source;
  appExe: string | null;
  monitor: number;
  fps: number;
  quality: Quality;
  height: number;
  encoder: string;
  codec: Codec;
  recordMic: boolean;
  micDevice: string | null;
  micVolume: number;
  micNoiseSuppression: boolean;
  captureCursor: boolean;
  clipsDir: string;
  storageLimitGb: number;
  hotkeys: Hotkeys;
  accent: string;
  /** Background colours; see lib/themes. */
  theme: string;
  /** The look the colours were saved under; only passed back, Moki's Rust side reads it. */
  look: number;
  launchAtStartup: boolean;
  closeToTray: boolean;
  showToast: boolean;
  /** A short sound when a hotkey saves something. */
  saveSound: boolean;
  toastPosition: ToastPosition;
  toastSize: "small" | "medium" | "large";
  profiles: Profile[];
  /** Kept out of every recording: not in the picture, not in the sound. */
  excluded: Excluded[];
  /** "auto" follows the system. */
  language: string;
  onboarded: boolean;
  /** How tracks start out in the editor; see lib/trackDefaults. */
  trackDefaults: TrackDefault[];
}

/** How a track starts out in the editor before anything is changed there. */
export interface TrackDefault {
  /** "game", "app", "desktop" or "mic" for a kind of track, or a program's executable name in lower case. */
  key: string;
  /** Shown in the settings for a program. */
  name: string;
  path?: string | null;
  enabled: boolean;
  volume: number;
}

export type RecState = "starting" | "off" | "waiting" | "recording" | "error";

export interface Status {
  state: RecState;
  target: string | null;
  sessionSince: number | null;
  encoder: string | null;
  error: string | null;
  /** Clip length of what is being recorded, which a game's own settings can change. */
  clipSeconds: number | null;
}

export interface EditorTrack extends TrackMeta {
  audio: string;
}

export interface EditorData {
  id: string;
  path: string;
  title: string;
  game: string;
  created: number;
  duration: number;
  width: number;
  height: number;
  tracks: EditorTrack[];
  filmstrip: string | null;
  draft: Draft | null;
  markers: Marker[];
}

/**
 * How far getting a clip ready for the editor is, as "editor-progress" events say. A long
 * session takes a while the first time: its tracks are copied out one by one.
 */
export type Preparing =
  | { step: "waiting" }
  | { step: "reading" }
  /** `done` of `total` seconds of the clip. */
  | { step: "splitting"; done: number; total: number };

/** The markers of the session being recorded, in seconds since it was started. */
export interface LiveMarks {
  /** When the session was started, epoch milliseconds, as `Status.sessionSince`. */
  since: number;
  markers: Marker[];
}

/** A marked moment; the name and icon are given in the editor. */
export interface Marker {
  /** Seconds of the clip. */
  at: number;
  name?: string;
  /** One of the editor's marker icons; none is the plain flag. */
  icon?: string;
}

export interface AppWindow {
  exe: string;
  /** The full path, for the program's icon. */
  path: string;
  name: string;
  title: string;
}

export interface Monitor {
  index: number;
  width: number;
  height: number;
  primary: boolean;
}

export interface EncoderOption {
  id: string;
  label: string;
}

/** "tracks" is an MKV with every audio track on its own, for video editors. */
export type Preset = "original" | "discord" | "gif" | "tracks";

let changes: Promise<unknown> = Promise.resolve();

/**
 * Library changes go to Moki one at a time, each once the one before it is done, so
 * they land in the order they were made: two quick saves of a draft never swap.
 */
function inOrder<T>(change: () => Promise<T>): Promise<T> {
  const next = changes.then(change, change);
  changes = next.catch(() => {});
  return work.during(next);
}

/** Getting FFmpeg onto the PC on first start (and after an update that pins a new one). */
export type FfmpegSetup =
  | { state: "checking" }
  | { state: "downloading"; done: number; total: number }
  | { state: "unpacking" }
  | { state: "ready" }
  | { state: "failed"; error: string };

export const api = {
  ffmpegSetup: () => invoke<FfmpegSetup>("ffmpeg_setup"),
  retryFfmpeg: () => invoke<void>("retry_ffmpeg"),
  /** The settings in effect, with their revision: a page counts on from there. */
  getSettings: () => invoke<[Settings, number]>("get_settings"),
  /** Answers with the revision in effect afterwards: this one or a later one. */
  setSettings: (settings: Settings, revision: number) => invoke<number>("set_settings", { settings, revision }),
  getStatus: () => invoke<Status>("get_status"),
  getEncoders: () => invoke<EncoderOption[]>("get_encoders"),
  /** The formats this PC can record in. */
  getCodecs: () => invoke<Codec[]>("get_codecs"),
  listApps: () => invoke<AppWindow[]>("list_apps"),
  listMonitors: () => invoke<Monitor[]>("list_monitors"),
  /** A small picture of what a display shows now, as a data URL; null where none could be taken. */
  monitorPreview: (index: number) => invoke<string | null>("monitor_preview", { index }),
  listLibrary: () => invoke<Item[]>("list_library"),
  /** Opens a clip in the editor; its media work belongs to the editor round given. */
  // After the changes asked for before it, so a draft saved a moment ago opens as saved;
  // it does not hold up changes asked for after it while the clip is prepared.
  openEditor: (id: string, round: number) => changes.then(() => invoke<EditorData>("open_editor", { id, round })),
  /** Gets a clip ready for the editor in the background. */
  warmEditor: (id: string) => invoke<boolean>("warm_editor", { id }),
  /** A track's loudness over time, 0 to 1, for the editor. */
  waveform: (id: string, track: number, duration: number, round: number) =>
    invoke<number[]>("waveform", { id, track, duration, round }),
  /** Stops the media work of this editor round and the ones before it, started or not. */
  endEditorRound: (round: number) => invoke<void>("end_editor_round", { round }),
  /** Where this page load's editor rounds start. */
  firstEditorRound: () => invoke<number>("first_editor_round"),
  saveDraft: (id: string, title: string, draft: Draft) => inOrder(() => invoke<void>("save_draft", { id, title, draft })),
  renameItem: (id: string, title: string) => inOrder(() => invoke<void>("rename_item", { id, title })),
  setFavorite: (ids: string[], favorite: boolean) => inOrder(() => invoke<void>("set_favorite", { ids, favorite })),
  /** Puts tags on clips and takes tags off them. */
  tagItems: (ids: string[], add: string[], remove: string[]) => inOrder(() => invoke<void>("tag_items", { ids, add, remove })),
  setMarkers: (id: string, markers: Marker[]) => inOrder(() => invoke<void>("set_markers", { id, markers })),
  /** Copies videos and pictures (or the ones in a folder) into the library. */
  importFiles: (paths: string[]) => work.during(invoke<Imported>("import_files", { paths })),
  /** Says where the files were, for `restoreItems`. */
  deleteItems: (ids: string[]) => inOrder(() => invoke<string[]>("delete_items", { ids })),
  restoreItems: (paths: string[]) => inOrder(() => invoke<number>("restore_items", { paths })),
  revealItem: (id: string) => invoke<void>("reveal_item", { id }),
  revealPath: (path: string) => invoke<void>("reveal_path", { path }),
  openClipsFolder: () => invoke<void>("open_clips_folder"),
  /** `ticket` names this export in its "export-progress" events. */
  exportClip: (id: string, title: string, request: Draft & { preset: Preset }, ticket: number) =>
    work.during(invoke<string>("export_clip", { id, title, request, ticket })),
  /** Tells Moki whether the page has the focus; its work ahead of time goes by this. */
  reportFocus: (focused: boolean) => invoke<void>("report_focus", { focused }),
  /** Tells Moki whether the window, closed to the tray, has to stay for what the page is doing. */
  keepPage: (keep: boolean) => invoke<void>("keep_page", { keep }),
  /** Joins clips, oldest first, into a new clip; says its id. Progress comes as "export-progress" for `ticket`. */
  combineClips: (ids: string[], title: string, ticket: number) => work.during(invoke<string>("combine_clips", { ids, title, ticket })),
  /** Stops an export, running or still waiting for its turn. */
  cancelExport: (ticket: number) => invoke<void>("cancel_export", { ticket }),
  saveFrame: (id: string, time: number) => work.during(invoke<string>("save_frame", { id, time })),
  saveClipNow: () => invoke<void>("save_clip_now"),
  takeScreenshot: () => invoke<void>("take_screenshot"),
  toggleSession: () => invoke<void>("toggle_session"),
  addMarker: () => invoke<void>("add_marker"),
  /** The running session's markers; null while no session records. Changes come as "session-marks". */
  sessionMarks: () => invoke<LiveMarks | null>("session_marks"),
  /** Marks the moment `ago` seconds before now in the running session. */
  markSession: (ago: number, name = "", icon = "") => invoke<void>("mark_session", { ago, name, icon }),
  /** `at` as the session's markers give it. */
  editSessionMarker: (at: number, name: string, icon: string) => invoke<void>("edit_session_marker", { at, name, icon }),
  removeSessionMarker: (at: number) => invoke<void>("remove_session_marker", { at }),
  /** The page shows the running session in its own view: its picture is renewed more often. */
  watchSession: (on: boolean) => invoke<void>("watch_session", { on }),
  previewToast: () => invoke<void>("preview_toast"),
  previewSound: () => invoke<void>("preview_sound"),
  hotkeyConflicts: () => invoke<string[]>("hotkey_conflicts"),
  pauseHotkeys: (paused: boolean) => {
    work.hotkeysPaused = paused;
    return invoke<void>("pause_hotkeys", { paused });
  },
  extractTrack: (id: string, track: number, title: string, start: number, end: number) =>
    work.during(invoke<string>("extract_track", { id, track, title, start, end })),
  checkHotkey: (keys: string) => invoke<"free" | "taken" | "invalid">("check_hotkey", { keys }),
  listMics: () => invoke<InputDevice[]>("list_mics"),
  storageInfo: () => invoke<StorageInfo>("storage_info"),
  /** Puts the files on the clipboard, ready to paste into Discord or a folder. */
  copyItems: (ids: string[]) => invoke<void>("copy_items", { ids }),
  copyPath: (path: string) => invoke<void>("copy_path", { path }),
  /** Uploads to a temporary host and copies the link; returns the link. */
  shareLink: (path: string) => work.during(invoke<string>("share_link", { path })),
  startMicTest: (device: string | null) => invoke<void>("start_mic_test", { device }),
  stopMicTest: () => invoke<void>("stop_mic_test"),
};

/** A local file as a URL the webview may load. */
export const fileUrl = (path: string) => convertFileSrc(path);
