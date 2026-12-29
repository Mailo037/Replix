//! Clips on disk. Each media file has a JSON file in its folder's `.moki` directory with what
//! the file itself cannot say: the game, the names of the audio tracks, edits.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use chrono::Local;
use serde::{Deserialize, Serialize};

use crate::audio::TrackKind;
use crate::ffmpeg;
use crate::platform;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    #[default]
    Clip,
    Session,
    Screenshot,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackMeta {
    pub name: String,
    pub kind: TrackKind,
    /// The program's full path, for its icon; none for the desktop and the microphone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exe: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackEdit {
    pub enabled: bool,
    pub volume: f32,
    /// Where this track is heard, in seconds of the clip; the whole clip when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<f64>,
    /// Taken out of the clip in the editor: not shown and not exported.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub removed: bool,
    /// Stretches where this track is silent, in seconds of the clip: a part of it taken out
    /// while the other tracks play on.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub silent: Vec<[f64; 2]>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Draft {
    pub trim_start: f64,
    pub trim_end: f64,
    pub tracks: Vec<TrackEdit>,
    /// Ranges taken out between start and end.
    #[serde(default)]
    pub cuts: Vec<[f64; 2]>,
    /// Where the clip is split on the timeline, so the parts can be removed one by one.
    #[serde(default)]
    pub splits: Vec<f64>,
    #[serde(default)]
    pub vertical: bool,
    #[serde(default = "centre")]
    pub crop_x: f64,
    /// Where the frame sits: 0 at the top, 1 at the bottom.
    #[serde(default = "centre")]
    pub crop_y: f64,
    /// Frame height as a share of the video's; 1 is full height.
    #[serde(default = "full")]
    pub crop_scale: f64,
    /// All sound together: 1 as recorded, up to 2 for twice as loud.
    #[serde(default = "full")]
    pub master_volume: f64,
    /// Parts that play slower, in seconds of the clip.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub speeds: Vec<Speed>,
    /// Words laid over the picture.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub texts: Vec<TextOverlay>,
}

/// A stretch of the clip that plays slower: 0.5 is half speed. Sound keeps its pitch.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Speed {
    pub start: f64,
    pub end: f64,
    pub factor: f64,
}

/// Words over the picture. The page draws them (in Moki's own font, with an outline) and
/// keeps the drawing here, so an export lays the very same picture on top and needs no font.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextOverlay {
    pub text: String,
    /// Where the middle of the text sits in the frame, 0 to 1 from the left and the top. The
    /// frame is the 9:16 crop in that format, else the whole picture.
    pub x: f64,
    pub y: f64,
    /// The letters' size as a share of the frame's height, as set in the editor.
    pub size: f64,
    /// The drawing's height as a share of the frame's height.
    pub height: f64,
    /// Shown from and to, in seconds of the clip.
    pub start: f64,
    pub end: f64,
    /// The drawing, as a PNG data URL.
    pub png: String,
}

fn full() -> f64 {
    1.0
}

fn centre() -> f64 {
    0.5
}

/// A marked moment, with the name and icon the person may have given it in the editor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(from = "StoredMarker")]
pub struct Marker {
    /// Seconds of the clip.
    pub at: f64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// One of the page's marker icons; empty for the plain flag.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub icon: String,
}

impl Marker {
    pub fn at(at: f64) -> Self {
        Marker { at, ..Default::default() }
    }
}

/// Clips from before marker names kept each marker as a bare number of seconds.
#[derive(Deserialize)]
#[serde(untagged)]
enum StoredMarker {
    Seconds(f64),
    Full {
        at: f64,
        #[serde(default)]
        name: String,
        #[serde(default)]
        icon: String,
    },
}

impl From<StoredMarker> for Marker {
    fn from(m: StoredMarker) -> Self {
        match m {
            StoredMarker::Seconds(at) => Marker::at(at),
            StoredMarker::Full { at, name, icon } => Marker { at, name, icon },
        }
    }
}

/// Names longer than this are cut, so a pasted paragraph cannot swell the sidecar.
const MARKER_NAME: usize = 80;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Meta {
    pub kind: Kind,
    pub title: String,
    pub game: String,
    /// Epoch milliseconds.
    pub created: u64,
    pub duration: f64,
    pub width: u32,
    pub height: u32,
    pub tracks: Vec<TrackMeta>,
    pub draft: Option<Draft>,
    pub favorite: bool,
    pub seen: bool,
    /// The file could not be read when the sidecar was written (a busy drive, say); a
    /// later scan reads it and fills in its length and size.
    pub unread: bool,
    /// Moments marked while recording or in the editor.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub markers: Vec<Marker>,
    /// Brought in from elsewhere: the space limit leaves it alone, as it may be the only copy.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub imported: bool,
    /// Words the player gave the clip ("win", "funny") to find it again. Written even when
    /// empty, so taking the last one away reaches the page.
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: String,
    pub path: String,
    pub size: u64,
    pub thumb: Option<String>,
    #[serde(flatten)]
    pub meta: Meta,
}

pub const VIDEO: &[&str] = &["mp4", "mkv", "mov", "webm"];
pub const IMAGE: &[&str] = &["png", "jpg", "jpeg", "webp"];
/// Exports go here and stay out of the library.
pub const EXPORTS: &str = "Exports";

const META_DIR: &str = ".moki";
const META_END: &str = ".moki.json";
/// The same from when Moki was called Replix (up to 0.7.1). A scan moves what it finds there
/// over; until then, and where it cannot (a drive that is read only), it is read in place.
const OLD_META_DIR: &str = ".replix";
const OLD_META_END: &str = ".replix.json";

/// `clip.mp4` with `end` after it.
fn named(path: &Path, end: &str) -> std::ffi::OsString {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(end);
    name
}

fn sidecar(path: &Path) -> PathBuf {
    path.with_file_name(META_DIR).join(named(path, META_END))
}

/// Where a clip's sidecar was before: in the old folder, and before that right beside the clip.
fn old_sidecars(path: &Path) -> [PathBuf; 2] {
    let name = named(path, OLD_META_END);
    [path.with_file_name(OLD_META_DIR).join(&name), path.with_file_name(name)]
}

/// Takes the old folder away once nothing is left in it.
fn drop_old_meta_dir(path: &Path) {
    let _ = std::fs::remove_dir(path.with_file_name(OLD_META_DIR));
}

fn ensure_meta_dir(path: &Path) -> std::io::Result<()> {
    let dir = path.with_file_name(META_DIR);
    match std::fs::create_dir(&dir) {
        Ok(()) => platform::hide_file(&dir),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && dir.is_dir() => {}
        Err(e) => return Err(e),
    }
    Ok(())
}

type MetaStamp = (u64, Option<std::time::SystemTime>);

/// Light sidecar cache for `scan()`, keyed by sidecar path and validated by
/// `(file_len, modified_time)`. Stores library-stripped metadata (without base64 text
/// overlay PNGs) so warm rescans avoid both disk I/O and cloning large PNG payloads.
static SCAN_CACHE: std::sync::LazyLock<parking_lot::Mutex<HashMap<PathBuf, (MetaStamp, Meta)>>> =
    std::sync::LazyLock::new(|| parking_lot::Mutex::new(HashMap::new()));

fn read_meta_for_scan(path: &Path, stamps: &HashMap<PathBuf, MetaStamp>) -> Option<Meta> {
    let mut file = sidecar(path);
    let stamp = if let Some(&stamp) = stamps.get(&file) {
        stamp
    } else {
        let (old, stamp) = old_sidecars(path).into_iter().find_map(|old| stamps.get(&old).map(|&stamp| (old, stamp)))?;
        // Only move files belonging to a clip. A concurrent edit may already have
        // written the new copy. On read-only drives keep using the old one.
        let _held = META_LOCK.lock();
        if !file.exists() {
            if ensure_meta_dir(path).and_then(|()| std::fs::rename(&old, &file)).is_err() {
                file = old;
            } else {
                drop_old_meta_dir(path);
            }
        }
        stamp
    };
    if let Some(meta) = SCAN_CACHE.lock().get(&file).filter(|(s, _)| *s == stamp).map(|(_, m)| m.clone()) {
        return Some(meta);
    }
    let text = std::fs::read_to_string(&file).ok()?;
    let mut meta: Meta = serde_json::from_str(&text).ok()?;
    strip_library_draft(&mut meta);
    SCAN_CACHE.lock().insert(file, (stamp, meta.clone()));
    Some(meta)
}

pub fn read_meta(path: &Path) -> Option<Meta> {
    let [old, oldest] = old_sidecars(path);
    let text = [sidecar(path), old, oldest].iter().find_map(|file| std::fs::read_to_string(file).ok())?;
    serde_json::from_str(&text).ok()
}

/// Held around reading, changing and writing a sidecar, so two changes to one item at
/// the same time cannot lose either. Every write takes it too, so a caller that already
/// holds it for a read, change and write may write inside.
pub static META_LOCK: parking_lot::ReentrantMutex<()> = parking_lot::const_reentrant_mutex(());

/// Numbers the temp files sidecars are written to.
static TEMP_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn write_meta(path: &Path, meta: &Meta) -> std::io::Result<()> {
    let file = sidecar(path);
    let text = serde_json::to_string_pretty(meta)?;
    let _held = META_LOCK.lock();
    ensure_meta_dir(path)?;
    // Hidden files cannot be overwritten in place on Windows. The new one is written next
    // to it and renamed over it, so a reader never finds the sidecar missing and a failed
    // write leaves the old one as it was. The temp file is always created new, never opened
    // over an old one: a name already taken, say by a file left from an earlier run with
    // the same process id, moves on to the next.
    let (temp, mut handle) = loop {
        let id = TEMP_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let temp = file.with_extension(format!("json.{}-{id}.tmp", std::process::id()));
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&temp) {
            Ok(handle) => break (temp, handle),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    };
    let written = std::io::Write::write_all(&mut handle, text.as_bytes()).and_then(|()| {
        drop(handle);
        platform::hide_file(&temp);
        std::fs::rename(&temp, &file)
    });
    if written.is_err() {
        let _ = std::fs::remove_file(&temp);
    } else {
        for old in old_sidecars(path) {
            if std::fs::remove_file(&old).is_ok() {
                drop_old_meta_dir(path);
            }
        }
        SCAN_CACHE.lock().remove(&file);
    }
    written
}

pub fn remove_meta(path: &Path) {
    let _held = META_LOCK.lock();
    let [old, oldest] = old_sidecars(path);
    for file in [sidecar(path), old, oldest] {
        let _ = std::fs::remove_file(&file);
        SCAN_CACHE.lock().remove(&file);
    }
}

pub fn id_for(path: &Path) -> String {
    // FNV-1a: stable across runs, unlike std's hasher.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in path.to_string_lossy().to_lowercase().bytes() {
        hash ^= byte as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

fn kind_of(path: &Path) -> Option<Kind> {
    let ext = path.extension()?.to_str()?.to_lowercase();
    if VIDEO.contains(&ext.as_str()) {
        Some(Kind::Clip)
    } else if IMAGE.contains(&ext.as_str()) {
        Some(Kind::Screenshot)
    } else {
        None
    }
}

struct ScannedDir {
    files: Vec<(PathBuf, u64)>,
    sidecars: HashMap<PathBuf, MetaStamp>,
}

/// Media files and sidecar `(len, modified)` stamps in the clips folder and one level of
/// game folders below it. On Windows the directory listing already carries type, size and
/// mtime, so collecting sidecar stamps here costs no extra file system call per file.
fn scan_dir_entries(root: &Path) -> ScannedDir {
    let mut out = ScannedDir { files: Vec::new(), sidecars: HashMap::new() };
    let Ok(entries) = std::fs::read_dir(root) else { return out };
    // A link has to be followed to see what it points to.
    let metadata = |entry: &std::fs::DirEntry| match entry.metadata() {
        Ok(m) if m.is_symlink() => std::fs::metadata(entry.path()),
        other => other,
    };
    let mut visit_file = |entry: std::fs::DirEntry, metadata_only: bool| {
        let Ok(meta) = metadata(&entry) else { return };
        if !meta.is_file() {
            return;
        }
        let path = entry.path();
        if path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.ends_with(META_END) || n.ends_with(OLD_META_END)) {
            out.sidecars.insert(path, (meta.len(), meta.modified().ok()));
            return;
        }
        // A session still being recorded is no library item yet; it grows by the second.
        if metadata_only || crate::recorder::is_live_file(&path) {
            return;
        }
        if kind_of(&path).is_some() {
            out.files.push((path, meta.len()));
        }
    };
    let mut folders = vec![root.to_path_buf()];
    for entry in entries.flatten() {
        if metadata(&entry).is_ok_and(|m| m.is_dir()) {
            if [EXPORTS, META_DIR, OLD_META_DIR].iter().any(|own| entry.file_name() == *own) {
                continue;
            }
            folders.push(entry.path());
            if let Ok(inner) = std::fs::read_dir(entry.path()) {
                for child in inner.flatten() {
                    visit_file(child, false);
                }
            }
        } else {
            visit_file(entry, false);
        }
    }
    for folder in folders {
        for dir in [META_DIR, OLD_META_DIR] {
            if let Ok(entries) = std::fs::read_dir(folder.join(dir)) {
                for entry in entries.flatten() {
                    visit_file(entry, true);
                }
            }
        }
    }
    out
}

/// Media files in the clips folder and one level of game folders below it, with their sizes.
fn media_files(root: &Path) -> Vec<(PathBuf, u64)> {
    scan_dir_entries(root).files
}

/// Bytes of every clip, screenshot and session, and of the exports.
pub fn usage(root: &Path) -> (u64, u64) {
    let clips = media_files(root).iter().map(|f| f.1).sum();
    let exports = std::fs::read_dir(root.join(EXPORTS))
        .map(|d| d.flatten().map(|e| e.metadata().map(|m| m.len()).unwrap_or(0)).sum())
        .unwrap_or(0);
    (clips, exports)
}

/// What a file is from its name and place alone, for when it cannot be read now.
fn stand_in(path: &Path, root: &Path) -> Meta {
    let kind = kind_of(path).unwrap_or_default();
    let game = path
        .parent()
        .filter(|p| *p != root)
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let created = std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    Meta {
        kind,
        title: path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
        game,
        created,
        seen: true,
        unread: true,
        ..Default::default()
    }
}

/// Reads a file's header during a scan. That is optional work like thumbnails: it takes
/// the shared media turn, one file at a time whatever the number of scan threads, gives
/// way to the editor and stops while Moki is hidden or in the background.
fn probe_in_turn(path: &Path) -> anyhow::Result<ffmpeg::MediaInfo> {
    if PROBE_FAILURES.recent(path) {
        anyhow::bail!("could not be read a moment ago");
    }
    // A scan does not wait behind an editor's long job: the file is left for the next one.
    let probed = crate::media::run_if_free(&crate::media::Demand::new(crate::media::AHEAD), |go| ffmpeg::probe_while(path, go)).result();
    match &probed {
        Err(e) if crate::media::is_stopped(e) => {
            DEFERRED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        Err(_) => PROBE_FAILURES.note(path),
        Ok(_) => PROBE_FAILURES.forget(path),
    }
    probed
}

/// Files some work failed on, with their size and change time then and when it was. A
/// broken file is tried again after a while, or as soon as it changes, not on every scan.
/// Size and change time of a file when work on it failed, and when that was.
type Failure = (u64, Option<std::time::SystemTime>, std::time::Instant);

pub struct Failures(parking_lot::Mutex<std::collections::BTreeMap<PathBuf, Failure>>);
const RETRY_AFTER: std::time::Duration = std::time::Duration::from_secs(10 * 60);

impl Failures {
    const fn new() -> Self {
        Self(parking_lot::const_mutex(std::collections::BTreeMap::new()))
    }

    pub fn note(&self, path: &Path) {
        let (size, modified) = stamp(path);
        self.0.lock().insert(path.to_path_buf(), (size, modified, std::time::Instant::now()));
    }

    pub fn forget(&self, path: &Path) {
        self.0.lock().remove(path);
    }

    pub fn recent(&self, path: &Path) -> bool {
        let failed = self.0.lock();
        let Some(&(size, modified, at)) = failed.get(path) else { return false };
        at.elapsed() < RETRY_AFTER && stamp(path) == (size, modified)
    }
}

static PROBE_FAILURES: Failures = Failures::new();
pub static THUMB_FAILURES: Failures = Failures::new();

fn stamp(path: &Path) -> (u64, Option<std::time::SystemTime>) {
    std::fs::metadata(path).map(|m| (m.len(), m.modified().ok())).unwrap_or((0, None))
}

/// Counts files a scan left unread because its reading gave way.
static DEFERRED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn tracks_of(info: &ffmpeg::MediaInfo) -> Vec<TrackMeta> {
    info.audio_titles
        .iter()
        .enumerate()
        .map(|(i, t)| TrackMeta { name: t.clone().unwrap_or_else(|| format!("Track {}", i + 1)), kind: TrackKind::App, exe: None })
        .collect()
}

/// Reads a file whose sidecar says it could not be read before, and fills its details in.
fn repair(path: &Path) -> Option<Meta> {
    let info = probe_in_turn(path).ok()?;
    let _held = META_LOCK.lock();
    let mut meta = read_meta(path)?;
    if !meta.unread {
        return Some(meta);
    }
    // A file that broke off may not say how long it is; a length known before stays.
    if info.duration > 0.0 {
        meta.duration = info.duration;
    }
    meta.width = info.width;
    meta.height = info.height;
    if meta.tracks.is_empty() {
        meta.tracks = tracks_of(&info);
    }
    meta.unread = false;
    write_meta(path, &meta).ok()?;
    Some(meta)
}

/// A file someone put into the folder without Moki: describe it once. The second value
/// says whether the file could be read; if not (a slow drive, or a scan that gave way), the
/// description is marked unread, and a later scan reads the file. It is read in the shared
/// media turn, like other optional work.
fn infer_meta(path: &Path, root: &Path) -> (Meta, bool) {
    let kind = kind_of(path).unwrap_or_default();
    let created = std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let game = path
        .parent()
        .filter(|p| *p != root)
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    // Only the header is read, within a time limit.
    let probed = probe_in_turn(path);
    let read = probed.is_ok();
    let info = probed.unwrap_or_default();
    let tracks = tracks_of(&info);
    let meta = Meta {
        kind,
        title: path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
        game,
        created,
        duration: info.duration,
        width: info.width,
        height: info.height,
        tracks,
        seen: true,
        unread: !read,
        ..Default::default()
    };
    (meta, read)
}

/// What the sidecar says, or, without one, what the file is from its name and place, so a
/// change made to it keeps its kind, title and date instead of starting from nothing. The
/// file itself is not read here: the caller holds `META_LOCK`, which every other change
/// waits for. It is marked unread, and a later scan fills in length and size.
pub fn meta_or_describe(path: &Path, root: &Path) -> Meta {
    read_meta(path).unwrap_or_else(|| stand_in(path, root))
}

/// Strips bulky base64 PNG text-overlay data URLs from a library item's draft before
/// sending it to the library UI (which only checks whether a draft exists; the editor loads
/// the full draft with PNGs via `open_editor`).
pub(crate) fn strip_library_draft(meta: &mut Meta) {
    if let Some(draft) = meta.draft.as_mut() {
        for text in &mut draft.texts {
            text.png.clear();
        }
    }
}

/// Every item, newest first, and whether reading some files had to wait: they are listed
/// as unread, and a scan once Moki is free again completes them.
pub fn scan(root: &Path, thumbs: &Path) -> (Vec<Item>, bool) {
    let deferred_before = DEFERRED.load(std::sync::atomic::Ordering::Relaxed);
    let ScannedDir { files, sidecars } = scan_dir_entries(root);
    // Prune sidecars belonging to clips that are no longer in this root.
    if !sidecars.is_empty() {
        SCAN_CACHE.lock().retain(|k, _| !k.starts_with(root) || sidecars.contains_key(k));
    }
    // One listing of the thumbnail folder instead of a lookup per item.
    let made: std::collections::HashSet<std::ffi::OsString> = std::fs::read_dir(thumbs)
        .map(|d| d.flatten().map(|e| e.file_name()).collect())
        .unwrap_or_default();
    let describe = |(path, size): &(PathBuf, u64)| {
        let sidecar_meta = read_meta_for_scan(path, &sidecars);
        // A file just described without success is not read a second time in this scan.
        let had_sidecar = sidecar_meta.is_some();
        let mut meta = sidecar_meta.unwrap_or_else(|| {
            // Without a sidecar the file is described from itself. While Moki is hidden
            // only from its name and place; the next scan reads the file.
            if !crate::page_visible() {
                DEFERRED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                return stand_in(path, root);
            }
            let (meta, read) = infer_meta(path, root);
            let _held = META_LOCK.lock();
            // A command may have written one meanwhile; that one wins.
            read_meta(path).unwrap_or_else(|| {
                if read {
                    let _ = write_meta(path, &meta);
                }
                meta
            })
        });
        if had_sidecar && meta.unread {
            if crate::page_visible() {
                meta = repair(path).unwrap_or(meta);
            } else {
                // Left for later: the scan says so, and the next one repairs it.
                DEFERRED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
        }
        strip_library_draft(&mut meta);
        let id = id_for(path);
        let name = format!("{id}.jpg");
        Item {
            size: *size,
            thumb: made.contains(std::ffi::OsStr::new(&name)).then(|| thumbs.join(&name).to_string_lossy().into_owned()),
            path: path.to_string_lossy().into_owned(),
            id,
            meta,
        }
    };
    // Reading the sidecars, and probing files Moki has not seen, waits on the disk; a few
    // threads overlap that. Small libraries are not worth the threads.
    let workers = std::thread::available_parallelism().map_or(2, |n| n.get()).clamp(1, 4);
    // They take the next file in turn; once Moki is hidden or in the background, all
    // but one stop, and that one finishes the list alone.
    let mut items: Vec<Item> = if files.len() < 64 || workers == 1 {
        files.iter().map(describe).collect()
    } else {
        let next = std::sync::atomic::AtomicUsize::new(0);
        let work = |helper: bool| {
            let mut done = Vec::new();
            while !(helper && !(crate::page_visible() && crate::app_focused())) {
                let Some(file) = files.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) else { break };
                done.push(describe(file));
            }
            done
        };
        std::thread::scope(|s| {
            let helpers: Vec<_> = (1..workers).map(|_| s.spawn(|| work(true))).collect();
            let mut all = work(false);
            all.extend(helpers.into_iter().flat_map(|h| h.join().unwrap_or_default()));
            all
        })
    };
    items.sort_by_key(|i| std::cmp::Reverse(i.meta.created));
    (items, DEFERRED.load(std::sync::atomic::Ordering::Relaxed) != deferred_before)
}

/// Creates the thumbnail of one item; returns its path.
pub fn make_thumb(item_path: &Path, kind: Kind, duration: f64, out: &Path, go: &(dyn Fn() -> bool + Sync)) -> anyhow::Result<()> {
    if let Some(dir) = out.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let part = out.with_extension("part.jpg");
    // One thread and only the keyframe at the seek point: a new clip's thumbnail is made
    // while the game is still running and should not cost it a frame.
    let mut args: Vec<String> = vec!["-threads".into(), "1".into()];
    if kind != Kind::Screenshot {
        args.extend(["-ss".into(), format!("{:.2}", (duration / 3.0).min(2.0)), "-noaccurate_seek".into()]);
        args.extend(["-skip_frame".into(), "nokey".into()]);
    }
    args.extend([
        "-filter_threads".into(),
        "1".into(),
        "-i".into(),
        ffmpeg::path_arg(item_path),
        "-frames:v".into(),
        "1".into(),
        "-vf".into(),
        "scale=480:-2".into(),
        "-q:v".into(),
        "4".into(),
        "-threads".into(),
        "1".into(),
        "-y".into(),
        ffmpeg::path_arg(&part),
    ]);
    // Made under another name and renamed when whole: a thumbnail's file is taken as ready
    // as soon as it exists, so a stopped one must not leave half a picture behind.
    let made = ffmpeg::run_while(&args, go).and_then(|()| Ok(std::fs::rename(&part, out)?));
    if made.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    made
}

fn safe_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| if "<>:\"/\\|?*".contains(c) || c.is_control() { ' ' } else { c })
        .collect();
    let trimmed = cleaned.trim().trim_end_matches('.').trim();
    if trimmed.is_empty() { "Clips".to_string() } else { trimmed.chars().take(60).collect() }
}

/// `<clips>/<Game>/<Game> 2026-11-03 21-12-04.mp4`, unique.
pub fn new_path(root: &Path, game: &str, ext: &str, label: Option<&str>) -> PathBuf {
    let folder = safe_name(game);
    let dir = root.join(&folder);
    let _ = std::fs::create_dir_all(&dir);
    let stamp = Local::now().format("%Y-%m-%d %H-%M-%S");
    let base = match label {
        Some(l) => format!("{folder} {l} {stamp}"),
        None => format!("{folder} {stamp}"),
    };
    let mut path = dir.join(format!("{base}.{ext}"));
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("{base} ({n}).{ext}"));
        n += 1;
    }
    path
}

/// A free name in the exports folder, taken at once with an empty file, so two exports of
/// the same title never pick the same one, however long either takes.
pub fn export_path(root: &Path, title: &str, ext: &str) -> PathBuf {
    let dir = root.join(EXPORTS);
    let _ = std::fs::create_dir_all(&dir);
    let base = safe_name(title);
    let mut path = dir.join(format!("{base}.{ext}"));
    let mut n = 2;
    loop {
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(_) => return path,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            // Not writable: FFmpeg will say why when it tries.
            Err(_) => return path,
        }
        path = dir.join(format!("{base} ({n}).{ext}"));
        n += 1;
    }
}

pub fn default_title(kind: Kind, game: &str) -> String {
    match kind {
        Kind::Session => format!("{game} session"),
        Kind::Screenshot => "Screenshot".into(),
        Kind::Clip => format!("{game} clip"),
    }
}

pub fn format_duration(seconds: f64) -> String {
    let s = seconds.round() as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// Deletes the oldest clips until the folder fits the limit. Favourites, drafts and
/// imported videos stay.
pub fn enforce_limit(root: &Path, limit_bytes: u64) -> bool {
    let all = media_files(root);
    // Runs after every save; the sizes alone usually show there is nothing to do. Every
    // file takes up room, but only one Moki knows (it has a sidecar) is ever deleted.
    let mut total: u64 = all.iter().map(|f| f.1).sum();
    if total <= limit_bytes {
        return false;
    }
    let mut files: Vec<(PathBuf, Meta, u64)> =
        all.into_iter().filter_map(|(p, size)| read_meta(&p).map(|m| (p, m, size))).collect();
    files.sort_by_key(|f| f.1.created);
    let mut changed = false;
    for (path, meta, size) in files {
        if total <= limit_bytes {
            break;
        }
        let kept = |m: &Meta| m.favorite || m.draft.is_some() || m.imported;
        if kept(&meta) {
            continue;
        }
        // Someone may have starred it or saved a draft since it was read; look again while
        // no change can come in between.
        let _held = META_LOCK.lock();
        if read_meta(&path).is_none_or(|m| kept(&m)) {
            continue;
        }
        if trash::delete(&path).is_ok() {
            changed = true;
            remove_meta(&path);
            total = total.saturating_sub(size);
            log::info!("storage limit: moved {} to the recycle bin", path.display());
        }
    }
    changed
}

/// The clip and its title, favourite and draft go to the recycle bin together, so a
/// restore brings all of it back.
pub fn delete(path: &Path) -> anyhow::Result<()> {
    let _held = META_LOCK.lock();
    platform::bin::put(path)?;
    let [old, oldest] = old_sidecars(path);
    for meta in [sidecar(path), old, oldest] {
        SCAN_CACHE.lock().remove(&meta);
        if meta.exists() && platform::bin::put(&meta).is_err() {
            let _ = std::fs::remove_file(&meta);
        }
    }
    Ok(())
}

/// Takes clips back out of the recycle bin, with their sidecars; the newest copy of each
/// if the bin has several. Says how many clips came back.
pub fn restore(paths: &[PathBuf]) -> anyhow::Result<usize> {
    let wanted: Vec<PathBuf> = paths.iter().flat_map(|p| {
        let [old, oldest] = old_sidecars(p);
        [p.clone(), sidecar(p), old, oldest]
    }).collect();
    let clips = platform::bin::restore(paths, &wanted)?;
    if clips == 0 {
        anyhow::bail!(platform::bin::gone());
    }
    Ok(clips)
}

/// Markers sorted, inside the clip and not on top of each other, with tidy names.
pub fn tidy_markers(mut markers: Vec<Marker>, duration: f64) -> Vec<Marker> {
    markers.retain(|m| m.at.is_finite() && m.at >= 0.0 && (duration <= 0.0 || m.at <= duration));
    markers.sort_by(|a, b| a.at.total_cmp(&b.at));
    markers.dedup_by(|a, b| (a.at - b.at).abs() < MARKER_GAP);
    for m in &mut markers {
        tidy_marker(m);
    }
    markers
}

/// Markers closer together than this, in seconds, are one.
pub const MARKER_GAP: f64 = 0.25;

/// A marker's name and icon as they are kept: spaces collapsed, not too long.
pub fn tidy_marker(m: &mut Marker) {
    m.name = m.name.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MARKER_NAME).collect();
    m.icon = m.icon.chars().filter(|c| c.is_ascii_alphanumeric()).take(24).collect();
}

/// Tags longer than this are cut, and a clip keeps at most `MAX_TAGS` of them.
const TAG_LENGTH: usize = 32;
const MAX_TAGS: usize = 12;

/// One tag as it is kept: spaces collapsed, no leading `#`, not too long. Empty if nothing is left.
pub fn tidy_tag(tag: &str) -> String {
    tag.trim().trim_start_matches('#').split_whitespace().collect::<Vec<_>>().join(" ").chars().take(TAG_LENGTH).collect()
}

/// `tags` with `add` put in and `remove` taken out, compared ignoring case. A tag that is
/// there already keeps its spelling; new ones go at the end.
pub fn change_tags(tags: &[String], add: &[String], remove: &[String]) -> Vec<String> {
    let gone: Vec<String> = remove.iter().map(|t| tidy_tag(t).to_lowercase()).collect();
    let mut out: Vec<String> = Vec::new();
    for tag in tags.iter().chain(add).map(|t| tidy_tag(t)) {
        let key = tag.to_lowercase();
        if tag.is_empty() || gone.contains(&key) || out.iter().any(|t| t.to_lowercase() == key) {
            continue;
        }
        out.push(tag);
    }
    out.truncate(MAX_TAGS);
    out
}

/// Copies a video or picture from elsewhere into `<clips>/<folder>`, under its own name,
/// and describes it. The original stays where it was. Copied under a hidden name first,
/// so a scan never lists half a file.
pub fn import(root: &Path, source: &Path, folder: &str) -> anyhow::Result<PathBuf> {
    use anyhow::Context;
    let ext = source.extension().and_then(|e| e.to_str()).map(str::to_lowercase).unwrap_or_default();
    let kind = kind_of(source).with_context(|| crate::i18n::tr("Moki can't show this kind of file"))?;
    if let (Ok(from), Ok(inside)) = (std::fs::canonicalize(source), std::fs::canonicalize(root)) {
        if from.starts_with(inside) {
            anyhow::bail!(crate::i18n::tr("It's already in your Moki folder"));
        }
    }
    let modified = std::fs::metadata(source).with_context(|| crate::i18n::tr("The file can't be read"))?.modified().ok();
    let dir = root.join(safe_name(folder));
    std::fs::create_dir_all(&dir)?;
    let stem = safe_name(&source.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default());
    let part = dir.join(format!(".moki-import-{}-{}.part", std::process::id(), TEMP_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    std::fs::copy(source, &part).with_context(|| crate::i18n::tr("Copying failed"))?;
    let _publish = META_LOCK.lock();
    let mut out = dir.join(format!("{stem}.{ext}"));
    let mut n = 2;
    while out.exists() {
        out = dir.join(format!("{stem} ({n}).{ext}"));
        n += 1;
    }
    let info = ffmpeg::probe(&part);
    let created = modified.and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_millis() as u64).unwrap_or(0);
    let meta = Meta {
        kind,
        title: stem,
        game: folder.to_string(),
        created,
        duration: info.as_ref().map_or(0.0, |i| i.duration),
        width: info.as_ref().map_or(0, |i| i.width),
        height: info.as_ref().map_or(0, |i| i.height),
        tracks: info.as_ref().map(tracks_of).unwrap_or_default(),
        unread: info.is_err(),
        imported: true,
        ..Default::default()
    };
    let _ = write_meta(&out, &meta);
    if let Err(e) = std::fs::rename(&part, &out) {
        let _ = std::fs::remove_file(&part);
        remove_meta(&out);
        return Err(e).with_context(|| crate::i18n::tr("Could not move the copy into the library"));
    }
    Ok(out)
}

/// id → path for everything the last scan found.
#[derive(Default)]
pub struct Index {
    pub paths: HashMap<String, PathBuf>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("moki-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn scan_moves_old_metadata_into_each_recording_folder() {
        let root = temp_dir("move-meta");
        let game = root.join("Game");
        std::fs::create_dir_all(&game).unwrap();
        // From the folder of the old name, and from right beside the clip, as it was before that.
        for (folder, old) in [(&root, 0), (&game, 1), (&root, 1), (&game, 0)] {
            let _ = std::fs::remove_dir_all(folder.join(META_DIR));
            let clip = folder.join("clip.mp4");
            let old = &old_sidecars(&clip)[old];
            std::fs::create_dir_all(old.parent().unwrap()).unwrap();
            std::fs::write(&clip, b"").unwrap();
            let meta = Meta { title: "Keep me".into(), favorite: true, ..Default::default() };
            let bytes = serde_json::to_vec(&meta).unwrap();
            std::fs::write(old, &bytes).unwrap();
            assert!(read_meta(&clip).unwrap().favorite);
            let entries = scan_dir_entries(&root);
            assert_eq!(read_meta_for_scan(&clip, &entries.sidecars).unwrap().title, "Keep me");
            assert!(!old.exists());
            assert!(!folder.join(OLD_META_DIR).exists(), "the empty folder goes too");
            assert_eq!(std::fs::read(folder.join(".moki").join("clip.mp4.moki.json")).unwrap(), bytes);
            let again = scan_dir_entries(&root);
            assert!(read_meta_for_scan(&clip, &again.sidecars).unwrap().favorite);
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn scan_keeps_old_metadata_readable_when_the_folder_is_blocked() {
        let root = temp_dir("blocked-meta");
        let clip = root.join("clip.mp4");
        std::fs::write(&clip, b"").unwrap();
        std::fs::write(root.join(META_DIR), b"occupied").unwrap();
        let old = &old_sidecars(&clip)[0];
        std::fs::create_dir(old.parent().unwrap()).unwrap();
        std::fs::write(old, serde_json::to_vec(&Meta::default()).unwrap()).unwrap();
        let entries = scan_dir_entries(&root);
        assert!(read_meta_for_scan(&clip, &entries.sidecars).is_some());
        assert!(old.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A change to a clip that was not scanned yet: what the old file said is kept, under the new name.
    #[test]
    fn a_change_takes_the_old_file_along() {
        let dir = temp_dir("change-old-meta");
        let clip = dir.join("clip.mp4");
        std::fs::write(&clip, b"").unwrap();
        let old = &old_sidecars(&clip)[0];
        std::fs::create_dir(old.parent().unwrap()).unwrap();
        std::fs::write(old, serde_json::to_vec(&Meta { title: "Mine".into(), tags: vec!["win".into()], ..Default::default() }).unwrap()).unwrap();
        let mut meta = read_meta(&clip).unwrap();
        meta.favorite = true;
        write_meta(&clip, &meta).unwrap();
        let kept = read_meta(&clip).unwrap();
        assert_eq!((kept.title.as_str(), kept.favorite, kept.tags), ("Mine", true, vec!["win".to_string()]));
        assert!(!old.parent().unwrap().exists());
        remove_meta(&clip);
        assert!(read_meta(&clip).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sidecar_is_replaced_while_hidden_and_survives_a_stale_temp_file() {
        let dir = temp_dir("meta");
        let clip = dir.join("clip.mp4");
        std::fs::write(&clip, b"").unwrap();
        write_meta(&clip, &Meta { title: "one".into(), ..Default::default() }).unwrap();
        // A crash between writing and renaming leaves a hidden temp file behind, here on
        // exactly the names the next writes would pick.
        let next = TEMP_ID.load(std::sync::atomic::Ordering::Relaxed);
        let taken = |n: u64| sidecar(&clip).with_extension(format!("json.{}-{n}.tmp", std::process::id()));
        for n in next..next + 3 {
            std::fs::write(taken(n), b"{}").unwrap();
            platform::hide_file(&taken(n));
        }
        write_meta(&clip, &Meta { title: "two".into(), ..Default::default() }).unwrap();
        assert_eq!(read_meta(&clip).unwrap().title, "two");
        let temps = std::fs::read_dir(dir.join(META_DIR)).unwrap().flatten().filter(|e| e.path().to_string_lossy().ends_with(".tmp")).count();
        assert_eq!(temps, 3, "only the stale files stay behind");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Starring a screenshot Moki has no sidecar for yet keeps what it is.
    #[test]
    fn a_change_to_an_undescribed_file_keeps_its_kind_title_and_date() {
        let dir = temp_dir("describe");
        std::fs::create_dir_all(dir.join("Game")).unwrap();
        let shot = dir.join("Game").join("Big moment.png");
        std::fs::write(&shot, b"").unwrap();
        let started = std::time::Instant::now();
        let mut meta = meta_or_describe(&shot, &dir);
        // Described from its name at once, without reading it: a later scan reads it.
        assert!(started.elapsed() < std::time::Duration::from_millis(200), "no probe under the lock");
        assert!(meta.unread);
        meta.favorite = true;
        write_meta(&shot, &meta).unwrap();
        let kept = read_meta(&shot).unwrap();
        assert_eq!(kept.kind, Kind::Screenshot);
        assert_eq!(kept.title, "Big moment");
        assert_eq!(kept.game, "Game");
        assert!(kept.created > 0 && kept.favorite);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A clip whose sidecar was written while the file could not be read gets its details
    /// on a later scan.
    #[test]
    fn an_unread_clip_is_filled_in_later() {
        let ok = std::process::Command::new("ffmpeg").arg("-version").stdout(std::process::Stdio::null()).status().is_ok_and(|s| s.success());
        if !ok {
            return;
        }
        let dir = temp_dir("repair");
        let clip = dir.join("clip.mp4");
        let made = std::process::Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i", "testsrc2=size=320x180:rate=30:d=1", "-y"])
            .arg(&clip)
            .status()
            .unwrap();
        assert!(made.success());
        write_meta(&clip, &Meta { title: "Mine".into(), unread: true, ..Default::default() }).unwrap();
        // Repairs are made ahead of time, which needs Moki in use.
        let (_rounds, _) = crate::media::test_rounds();
        crate::FOCUSED.store(true, std::sync::atomic::Ordering::Relaxed);
        let fixed = repair(&clip);
        crate::FOCUSED.store(false, std::sync::atomic::Ordering::Relaxed);
        let fixed = fixed.unwrap();
        assert_eq!((fixed.width, fixed.height, fixed.unread, fixed.title.as_str()), (320, 180, false, "Mine"));
        assert!(fixed.duration > 0.9);
        assert!(!read_meta(&clip).unwrap().unread);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn markers_are_kept_tidy() {
        let at = |list: &[f64]| list.iter().map(|s| Marker::at(*s)).collect::<Vec<_>>();
        assert_eq!(tidy_markers(at(&[5.0, -1.0, 2.0, 2.1, f64::NAN, 40.0]), 30.0), at(&[2.0, 5.0]));
        assert_eq!(tidy_markers(at(&[3.0]), 0.0), at(&[3.0]), "a clip of unknown length keeps its markers");
        let named = Marker { at: 1.0, name: "  big 
  play ".into(), icon: "star<>".into() };
        let tidy = tidy_markers(vec![named], 10.0);
        assert_eq!((tidy[0].name.as_str(), tidy[0].icon.as_str()), ("big play", "star"));
    }

    #[test]
    fn markers_load_from_numbers_and_objects() {
        let meta: Meta = serde_json::from_str(r#"{"markers":[2.5,{"at":4,"name":"Ace","icon":"star"}]}"#).unwrap();
        assert_eq!(meta.markers, vec![Marker::at(2.5), Marker { at: 4.0, name: "Ace".into(), icon: "star".into() }]);
        let back: Meta = serde_json::from_str(&serde_json::to_string(&meta).unwrap()).unwrap();
        assert_eq!(back.markers, meta.markers);
    }

    /// An imported file is copied, not moved, gets a name of its own next to one already
    /// there, is described, and is spared by the space limit.
    #[test]
    fn imports_are_copied_described_and_kept() {
        let dir = temp_dir("import");
        let elsewhere = dir.join("elsewhere");
        let root = dir.join("clips");
        std::fs::create_dir_all(&elsewhere).unwrap();
        let shot = elsewhere.join("Ace.png");
        std::fs::write(&shot, vec![0u8; 64]).unwrap();
        let first = import(&root, &shot, "Imported").unwrap();
        let second = import(&root, &shot, "Imported").unwrap();
        assert!(shot.exists(), "the original stays");
        assert_eq!(first.file_name().unwrap(), "Ace.png");
        assert_eq!(second.file_name().unwrap(), "Ace (2).png");
        let meta = read_meta(&first).unwrap();
        assert_eq!((meta.kind, meta.title.as_str(), meta.game.as_str(), meta.imported), (Kind::Screenshot, "Ace", "Imported", true));
        assert!(meta.created > 0);
        assert!(import(&root, &first, "Imported").is_err(), "nothing from the library itself");
        assert!(import(&root, &elsewhere.join("notes.txt"), "Imported").is_err());
        assert!(!enforce_limit(&root, 1), "imported files are not removed for space");
        assert!(first.exists() && second.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn two_exports_of_one_title_get_two_names() {
        let dir = temp_dir("exports");
        let a = export_path(&dir, "Ace", "mp4");
        let b = export_path(&dir, "Ace", "mp4");
        assert_ne!(a, b);
        assert!(a.exists() && b.exists(), "each name is taken at once");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A file that could not be read is not read again on the next scan, unless it changed.
    #[test]
    fn a_broken_file_is_not_probed_on_every_scan() {
        let dir = temp_dir("backoff");
        let clip = dir.join("broken.mp4");
        std::fs::write(&clip, b"x").unwrap();
        PROBE_FAILURES.note(&clip);
        assert!(PROBE_FAILURES.recent(&clip));
        std::fs::write(&clip, b"changed").unwrap();
        assert!(!PROBE_FAILURES.recent(&clip), "a changed file is tried again");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tags_are_tidied_and_kept_once() {
        let had = vec!["Win".to_string()];
        let add = ["  #clutch  play ".to_string(), "win".to_string(), "".to_string()];
        assert_eq!(change_tags(&had, &add, &[]), ["Win", "clutch play"]);
        assert_eq!(change_tags(&had, &[], &["WIN".to_string()]), Vec::<String>::new());
        let many: Vec<String> = (0..20).map(|i| format!("t{i}")).collect();
        assert_eq!(change_tags(&[], &many, &[]).len(), MAX_TAGS);
        assert_eq!(tidy_tag(&"x".repeat(50)).len(), TAG_LENGTH);
    }

    #[test]
    fn scan_finds_media_with_sizes_and_skips_exports() {
        let dir = temp_dir("scan");
        std::fs::create_dir_all(dir.join("Game")).unwrap();
        std::fs::create_dir_all(dir.join(EXPORTS)).unwrap();
        std::fs::write(dir.join("Game").join("a.mp4"), vec![0u8; 10]).unwrap();
        std::fs::write(dir.join("b.png"), vec![0u8; 3]).unwrap();
        std::fs::write(dir.join(EXPORTS).join("c.mp4"), vec![0u8; 5]).unwrap();
        std::fs::write(dir.join("notes.txt"), b"x").unwrap();
        let mut found: Vec<(String, u64)> =
            media_files(&dir).into_iter().map(|(p, s)| (p.file_name().unwrap().to_string_lossy().into_owned(), s)).collect();
        found.sort();
        assert_eq!(found, vec![("a.mp4".to_string(), 10), ("b.png".to_string(), 3)]);
        assert_eq!(usage(&dir), (13, 5));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn scan_strips_draft_pngs_and_invalidates_cache_on_write() {
        let dir = temp_dir("scan-cache");
        let thumbs = dir.join("thumbs");
        std::fs::create_dir_all(&thumbs).unwrap();
        let clip = dir.join("clip.mp4");
        std::fs::write(&clip, b"video").unwrap();
        let png = "data:image/png;base64,AAAA".to_string();
        let mut meta = Meta {
            title: "First".into(),
            duration: 10.0,
            draft: Some(Draft {
                trim_start: 0.0,
                trim_end: 10.0,
                tracks: Vec::new(),
                cuts: Vec::new(),
                splits: Vec::new(),
                vertical: false,
                crop_x: 0.5,
                crop_y: 0.5,
                crop_scale: 1.0,
                master_volume: 1.0,
                speeds: Vec::new(),
                texts: vec![TextOverlay { text: "GG".into(), x: 0.5, y: 0.5, size: 0.1, height: 0.1, start: 0.0, end: 2.0, png: png.clone() }],
            }),
            ..Default::default()
        };
        write_meta(&clip, &meta).unwrap();
        let (items, _) = scan(&dir, &thumbs);
        assert_eq!(items.len(), 1);
        assert!(items[0].meta.draft.as_ref().unwrap().texts[0].png.is_empty());
        // Full sidecar on disk is untouched for open_editor.
        assert_eq!(read_meta(&clip).unwrap().draft.unwrap().texts[0].png, png);
        // Updating the sidecar invalidates the scan cache immediately.
        meta.title = "Renamed".into();
        write_meta(&clip, &meta).unwrap();
        let (items, _) = scan(&dir, &thumbs);
        assert_eq!(items[0].meta.title, "Renamed");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
