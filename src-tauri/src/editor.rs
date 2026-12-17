//! Editing: preview material, drafts, exports and stills.

use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, OnceLock};

use anyhow::{bail, Context, Result};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

use crate::encoder::Encoder;
use crate::ffmpeg::SpawnTied;
use crate::{ffmpeg, media};
use crate::library::{Draft, Meta, Speed, TextOverlay, TrackEdit, TrackMeta};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EditorTrack {
    #[serde(flatten)]
    pub meta: TrackMeta,
    /// The track on its own, so the editor can play and mute each one.
    pub audio: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EditorData {
    pub id: String,
    pub path: String,
    pub title: String,
    pub game: String,
    pub created: u64,
    pub duration: f64,
    pub width: u32,
    pub height: u32,
    pub tracks: Vec<EditorTrack>,
    pub filmstrip: Option<String>,
    pub draft: Option<Draft>,
    /// Moments marked while recording or here.
    pub markers: Vec<crate::library::Marker>,
}

pub const FILMSTRIP_FRAMES: u32 = 14;

/// What ffprobe said about a clip, kept next to its preview material so a second open skips it.
#[derive(Serialize, Deserialize)]
struct Probed {
    duration: f64,
    width: u32,
    height: u32,
    titles: Vec<Option<String>>,
    /// Channels of each audio stream, kept so waveforms skip probing each split track.
    #[serde(default)]
    channels: Vec<u32>,
}

/// One preparation per clip at a time: opening while a warm-up runs waits for it instead of repeating it.
fn lock_for(id: &str) -> Arc<Mutex<()>> {
    static LOCKS: OnceLock<Mutex<HashMap<String, Arc<Mutex<()>>>>> = OnceLock::new();
    LOCKS.get_or_init(Default::default).lock().entry(id.to_string()).or_default().clone()
}

/// How long a clip's editor material stays after the editor last opened it. The tracks
/// copied out of a long session can take hundreds of megabytes; opened again later, the
/// clip simply gets them again.
const KEEP_UNUSED: std::time::Duration = std::time::Duration::from_secs(14 * 24 * 60 * 60);

/// Says the editor used a clip's material now, so `prune` keeps it.
fn mark_used(dir: &Path) {
    let _ = std::fs::File::options()
        .write(true)
        .open(dir.join("info.json"))
        .and_then(|f| f.set_modified(std::time::SystemTime::now()));
}

/// Removes the editor material of clips that are no longer in the library (`ids`), and of
/// clips the editor has not opened for two weeks. Material a preparation is working on
/// stays. Returns how many bytes it freed.
pub fn prune(cache: &Path, ids: &std::collections::HashSet<String>) -> u64 {
    prune_older_than(&cache.join("editor"), ids, KEEP_UNUSED)
}

fn prune_older_than(root: &Path, ids: &std::collections::HashSet<String>, keep: std::time::Duration) -> u64 {
    let Ok(entries) = std::fs::read_dir(root) else { return 0 };
    let mut freed = 0;
    for entry in entries.flatten() {
        let dir = entry.path();
        let Some(id) = entry.file_name().to_str().map(str::to_string) else { continue };
        // The last open touched info.json; a folder without one counts from its own date.
        let used = std::fs::metadata(dir.join("info.json")).or_else(|_| entry.metadata()).and_then(|m| m.modified());
        let unused = used.ok().and_then(|t| t.elapsed().ok()).is_some_and(|age| age > keep);
        if ids.contains(&id) && !unused {
            continue;
        }
        let lock = lock_for(&id);
        let Some(_held) = lock.try_lock() else { continue };
        let size = folder_size(&dir);
        if std::fs::remove_dir_all(&dir).is_ok() {
            freed += size;
        }
    }
    freed
}

fn folder_size(dir: &Path) -> u64 {
    std::fs::read_dir(dir)
        .map(|d| d.flatten().filter_map(|e| e.metadata().ok()).map(|m| if m.is_dir() { 0 } else { m.len() }).sum())
        .unwrap_or(0)
}

/// Filmstrips under way, by clip.
fn pending() -> &'static media::Pending {
    static PENDING: OnceLock<media::Pending> = OnceLock::new();
    PENDING.get_or_init(Default::default)
}

/// How far getting a clip ready for the editor is, for the page to show while it waits. A
/// long session takes a while the first time it opens: its tracks are copied out of a file
/// that may be many gigabytes.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", tag = "step")]
pub enum Preparing {
    /// Other media work goes first: a warm-up of this clip, or the last editor's waveforms.
    Waiting,
    /// Reading the clip's length, size and tracks.
    Reading,
    /// Copying each audio track out on its own: `done` of `total` seconds of the clip.
    Splitting { done: f64, total: f64 },
}

/// Gets a clip ready for the editor. `need` is the editor round asking, or `media::AHEAD`
/// when preparing on a hunch. `strip_ready` runs once a missing filmstrip has been made;
/// `report` hears how far it is, for an editor that waits.
pub fn prepare(
    id: &str,
    path: &Path,
    meta: &Meta,
    cache: &Path,
    need: u64,
    strip_ready: impl FnOnce(PathBuf) + Send + 'static,
    report: &(dyn Fn(Preparing) + Sync),
) -> Result<EditorData> {
    let lock = lock_for(id);
    // A warm-up of this clip may hold its lock; waiting as the editor makes it stop.
    let _held = match lock.try_lock() {
        Some(held) => held,
        None if need == media::AHEAD => lock.lock(),
        None => {
            report(Preparing::Waiting);
            media::wait_as_editor(|| lock.lock())
        }
    };
    let dir = cache.join("editor").join(id);
    std::fs::create_dir_all(&dir)?;

    let probed_path = dir.join("info.json");
    let info = match std::fs::read(&probed_path).ok().and_then(|b| serde_json::from_slice::<Probed>(&b).ok()) {
        Some(p) => p,
        None => {
            // Even reading the header waits on the disk; it takes its turn like the rest.
            // For the editor it waits while the window is hidden, like the rest of its work;
            // made ahead of time, it simply stops.
            let demand = media::Demand::new(need);
            report(Preparing::Waiting);
            let probe = |go: &(dyn Fn() -> bool + Sync)| {
                report(Preparing::Reading);
                ffmpeg::probe_while(path, go)
            };
            let i = if need == media::AHEAD { media::run(&demand, probe) } else { media::run_needed(&demand, probe) }.result()?;
            let p = Probed {
                duration: i.duration,
                width: i.width,
                height: i.height,
                titles: i.audio_titles,
                channels: i.audio_channels,
            };
            let _ = std::fs::write(&probed_path, serde_json::to_vec(&p)?);
            p
        }
    };
    mark_used(&dir);
    let count = info.titles.len();
    let audio: Vec<PathBuf> = (0..count).map(|i| dir.join(format!("a{i}.m4a"))).collect();
    let strip = dir.join("strip.jpg");

    // The tracks first: the editor needs them to open; the filmstrip can come later.
    if count > 0 && audio.iter().any(|p| !p.exists()) {
        split_tracks(path, &audio, need, info.duration, report)?;
    }

    // The filmstrip decodes keyframes only, and in the background: the editor opens
    // without it and shows it once it's ready. A request for a clip whose filmstrip is
    // under way joins that job.
    // It gives way to waveforms of the same editor, which are quicker to want.
    let job = (!strip.exists() && info.duration > 0.0).then(|| pending().claim(id, need, true)).flatten();
    if let Some(demand) = job {
        let (id, input, out, rate) = (id.to_string(), path.to_path_buf(), strip.clone(), FILMSTRIP_FRAMES as f64 / info.duration);
        // Written under another name and renamed when whole: the strip's own name is how
        // the editor tells it is ready, so a half-made or stopped one must never carry it.
        let part = out.with_file_name("strip.part.jpg");
        // Says whether the filmstrip is settled: made, or failed for good.
        let worker = std::thread::spawn(move || -> bool {
            let args: Vec<String> = vec![
                // Two threads: it is background work beside a game, not a race.
                "-threads".into(),
                "2".into(),
                "-skip_frame".into(),
                "nokey".into(),
                "-i".into(),
                ffmpeg::path_arg(&input),
                "-an".into(),
                "-vf".into(),
                format!("fps={rate:.5},scale=-2:96,tile={FILMSTRIP_FRAMES}x1"),
                "-frames:v".into(),
                "1".into(),
                "-q:v".into(),
                "5".into(),
                "-filter_threads".into(),
                "1".into(),
                "-threads".into(),
                "1".into(),
                "-y".into(),
                ffmpeg::path_arg(&part),
            ];
            loop {
                match media::run(&demand, |go| ffmpeg::run_while(&args, go)) {
                    media::Outcome::Done(()) => {
                        let published = std::fs::rename(&part, &out);
                        pending().finish(&id);
                        match published {
                            Ok(()) => strip_ready(out),
                            Err(e) => log::warn!("filmstrip could not be kept: {e}"),
                        }
                        return true;
                    }
                    media::Outcome::Stopped => {
                        let _ = std::fs::remove_file(&part);
                        // Gave way to other editor work: wait for it, then go on. Otherwise
                        // nobody needs it now; it ends unless a request came in meanwhile.
                        if demand.alive() && media::wait_until_wanted(&demand) {
                            continue;
                        }
                        if !pending().stopped(&id) {
                            return false;
                        }
                    }
                    media::Outcome::Failed(e) => {
                        let _ = std::fs::remove_file(&part);
                        pending().finish(&id);
                        log::warn!("filmstrip failed: {e}");
                        return true;
                    }
                }
            }
        });
        // Made ahead of time, the filmstrip belongs to the warm-up: it holds the warm-up's
        // slot until it ends, and one that stopped leaves the clip free to warm up again.
        if need == media::AHEAD && !worker.join().unwrap_or(true) {
            return Err(media::Stopped.into());
        }
    }
    let tracks = (0..count)
        .map(|i| EditorTrack {
            meta: meta.tracks.get(i).cloned().unwrap_or(TrackMeta {
                name: info.titles[i].clone().unwrap_or_else(|| format!("Track {}", i + 1)),
                kind: crate::audio::TrackKind::App,
                exe: None,
            }),
            audio: audio[i].to_string_lossy().into_owned(),
        })
        .collect();

    Ok(EditorData {
        id: id.to_string(),
        path: path.to_string_lossy().into_owned(),
        title: meta.title.clone(),
        game: meta.game.clone(),
        created: meta.created,
        duration: info.duration,
        width: info.width,
        height: info.height,
        tracks,
        filmstrip: strip.exists().then(|| strip.to_string_lossy().into_owned()),
        draft: meta.draft.clone(),
        markers: meta.markers.clone(),
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Preset {
    /// Full quality.
    Original,
    /// Small enough to upload to Discord without Nitro.
    Discord,
    /// A silent, looping GIF.
    Gif,
    /// Full quality as MKV with every track on its own, for video editors; the mix of
    /// all of them comes first, for players that play only one.
    Tracks,
}

impl Preset {
    pub fn extension(self) -> &'static str {
        match self {
            Preset::Gif => "gif",
            Preset::Tracks => "mkv",
            _ => "mp4",
        }
    }
}

fn full() -> f64 {
    1.0
}

fn centre() -> f64 {
    0.5
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportRequest {
    pub trim_start: f64,
    pub trim_end: f64,
    pub tracks: Vec<TrackEdit>,
    pub preset: Preset,
    /// Parts taken out between start and end, in seconds of the original.
    #[serde(default)]
    pub cuts: Vec<[f64; 2]>,
    /// 9:16 for TikTok, Shorts and Reels.
    #[serde(default)]
    pub vertical: bool,
    /// Where the 9:16 frame sits: 0 at the left edge, 1 at the right.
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
    #[serde(default)]
    pub speeds: Vec<Speed>,
    /// Words laid over the picture.
    #[serde(default)]
    pub texts: Vec<TextOverlay>,
}

const DISCORD_BYTES: f64 = 10.0 * 1024.0 * 1024.0;

/// The parts that stay, in seconds from the trim start.
pub(crate) fn kept(request: &ExportRequest) -> Vec<(f64, f64)> {
    let start = request.trim_start.max(0.0);
    let end = request.trim_end.max(start + 0.1);
    let mut cuts: Vec<(f64, f64)> =
        request.cuts.iter().map(|c| (c[0].max(start), c[1].min(end))).filter(|(a, b)| b > a).collect();
    cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut parts = Vec::new();
    let mut at = start;
    for (a, b) in cuts {
        if a > at {
            parts.push((at - start, a - start));
        }
        at = at.max(b);
    }
    if end > at {
        parts.push((at - start, end - start));
    }
    parts
}

/// The slowest a part can play: FFmpeg's atempo keeps the pitch down to half speed per pass,
/// and two passes reach a quarter.
const SLOWEST: f64 = 0.25;

/// The kept parts as pieces that each play at one speed, in seconds of the cut-together clip
/// (start, end, factor). Neighbours at the same speed are one piece.
pub(crate) fn pieces(request: &ExportRequest) -> Vec<(f64, f64, f64)> {
    let start = request.trim_start.max(0.0);
    let speed_at = |t: f64| {
        request.speeds.iter().find(|s| t >= s.start && t < s.end).map_or(1.0, |s| s.factor.clamp(SLOWEST, 1.0))
    };
    let mut out: Vec<(f64, f64, f64)> = Vec::new();
    let mut before = 0.0;
    for (a, b) in kept(request) {
        let mut edges = vec![a, b];
        for s in &request.speeds {
            edges.extend([s.start - start, s.end - start].into_iter().filter(|t| *t > a && *t < b));
        }
        edges.sort_by(f64::total_cmp);
        for w in edges.windows(2) {
            let (x, y) = (w[0], w[1]);
            if y - x < 0.001 {
                continue;
            }
            let factor = speed_at(start + (x + y) / 2.0);
            let (from, to) = (before + x - a, before + y - a);
            match out.last_mut() {
                Some(last) if last.2 == factor && (last.1 - from).abs() < 0.001 => last.1 = to,
                _ => out.push((from, to, factor)),
            }
        }
        before += b - a;
    }
    out
}

/// Sound at `factor` of its speed with the pitch kept; atempo goes down to 0.5 per pass.
fn tempo(mut factor: f64) -> String {
    let mut passes = Vec::new();
    while factor < 0.5 - 1e-6 {
        passes.push("atempo=0.5".to_string());
        factor /= 0.5;
    }
    if (factor - 1.0).abs() > 1e-6 {
        passes.push(format!("atempo={}", (factor * 10_000.0).round() / 10_000.0));
    }
    if passes.is_empty() {
        "anull".into()
    } else {
        passes.join(",")
    }
}

/// Plays `[from]` piece by piece at each piece's speed into `[to]`; `audio` for sound.
fn speed_graph(from: &str, to: &str, pieces: &[(f64, f64, f64)], audio: bool) -> Vec<String> {
    let (a, trim, setpts) = if audio { ("a", "atrim", "asetpts") } else { ("", "trim", "setpts") };
    let slow = |f: f64| if audio { format!("{setpts}=PTS-STARTPTS,{}", tempo(f)) } else { format!("{setpts}=(PTS-STARTPTS)/{f:.4}") };
    if let [(_, _, f)] = pieces {
        return vec![format!("[{from}]{}[{to}]", slow(*f))];
    }
    let n = pieces.len();
    let mut graph = vec![format!("[{from}]{a}split={n}{}", (0..n).map(|i| format!("[{to}p{i}]")).collect::<String>())];
    let mut joined = String::new();
    for (i, (x, y, f)) in pieces.iter().enumerate() {
        graph.push(format!("[{to}p{i}]{trim}=start={x:.3}:end={y:.3},{}[{to}q{i}]", slow(*f)));
        joined.push_str(&format!("[{to}q{i}]"));
    }
    graph.push(format!("{joined}concat=n={n}:v={}:a={}[{to}]", u8::from(!audio), u8::from(audio)));
    graph
}

/// The part of the source picture the export shows, in pixels: the 9:16 crop, worked out as
/// the crop filter does, or the whole picture. Words are placed within it.
fn frame_box(width: u32, height: u32, request: &ExportRequest) -> (f64, f64, f64, f64) {
    let (iw, ih) = (width as f64, height as f64);
    if !request.vertical {
        return (0.0, 0.0, iw, ih);
    }
    let w = ((iw.min(ih * 9.0 / 16.0) * request.crop_scale.clamp(0.2, 1.0)) / 2.0).trunc() * 2.0;
    let h = (w * 16.0 / 9.0 / 2.0).trunc() * 2.0;
    ((iw - w) * request.crop_x.clamp(0.0, 1.0), (ih - h) * request.crop_y.clamp(0.0, 1.0), w, h)
}

/// The PNG inside a `data:image/png;base64,` URL.
fn png_bytes(url: &str) -> Result<Vec<u8>> {
    use base64::Engine;
    let data = url.split_once(',').map_or(url, |(_, d)| d);
    Ok(base64::engine::general_purpose::STANDARD.decode(data.trim())?)
}

/// A folder for an export's text pictures, removed when the export is done.
struct TextFiles(Option<std::path::PathBuf>);

impl Drop for TextFiles {
    fn drop(&mut self) {
        if let Some(dir) = &self.0 {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

/// Extra shaping used by `montage::combine`, so each part is encoded once at the montage's
/// own size, frame rate and audio layout and then concatenated without a second pass.
#[derive(Default)]
pub(crate) struct ExportTarget {
    /// Target `(width, height, fps)` to fit the picture into.
    pub video: Option<(u32, u32, f64)>,
    /// Write MPEG-TS with a 48 kHz stereo audio stream (silence if muted) ready for `-c copy` concat.
    pub for_concat: bool,
    /// Caller verified all montage parts share identical H.264 stream parameters, so untouched
    /// video can be stream-copied directly into MPEG-TS (`-c:v copy -bsf:v h264_mp4toannexb`).
    pub copy_video_for_concat: bool,
}

/// `names` are the clip's track names, for the separate tracks of an MKV.
pub fn export(
    source: &Path,
    request: &ExportRequest,
    names: &[String],
    encoder: &Encoder,
    out: &Path,
    on_progress: impl Fn(f64),
    cancelled: &dyn Fn() -> bool,
) -> Result<()> {
    export_with(source, request, names, encoder, out, &ExportTarget::default(), on_progress, cancelled)
}

/// Like `export`, with optional target sizing and MPEG-TS output for single-pass montages.
#[allow(clippy::too_many_arguments)]
pub(crate) fn export_with(
    source: &Path,
    request: &ExportRequest,
    names: &[String],
    encoder: &Encoder,
    out: &Path,
    target: &ExportTarget,
    on_progress: impl Fn(f64),
    cancelled: &dyn Fn() -> bool,
) -> Result<()> {
    let start = request.trim_start.max(0.0);
    let span = (request.trim_end - start).max(0.1);
    let parts = kept(request);
    if parts.is_empty() {
        bail!(crate::i18n::tr("Nothing is left after the cuts."));
    }
    let pieces = pieces(request);
    let slowed = pieces.iter().any(|p| p.2 < 1.0);
    // Slower parts make the export longer.
    let length: f64 = pieces.iter().map(|(a, b, f)| (b - a) / f).sum();
    // With cuts, keep only the frames and samples inside the parts and close the gaps.
    let pick = (parts.len() > 1)
        .then(|| parts.iter().map(|(a, b)| format!("between(t,{a:.3},{b:.3})")).collect::<Vec<_>>().join("+"));

    let gif = request.preset == Preset::Gif;
    // Each track with where it is heard and the stretches where it is silent, in seconds of
    // the input (which begins at `start`).
    type Heard = (usize, f32, Option<(f64, f64)>, Vec<(f64, f64)>);
    let enabled: Vec<Heard> = if gif {
        Vec::new()
    } else {
        request
            .tracks
            .iter()
            .enumerate()
            .filter(|(_, t)| t.enabled && !t.removed && t.volume > 0.0 && request.master_volume > 0.0)
            .filter(|(_, t)| t.start.unwrap_or(0.0) < request.trim_end && t.end.unwrap_or(f64::MAX) > request.trim_start)
            .map(|(i, t)| {
                let t = &TrackEdit { volume: t.volume * request.master_volume.clamp(0.0, 2.0) as f32, ..t.clone() };
                let window = (t.start.is_some() || t.end.is_some())
                    .then(|| (t.start.unwrap_or(0.0) - start, t.end.unwrap_or(1e9) - start));
                let silent = t.silent.iter().filter(|[a, b]| b > a).map(|[a, b]| (a - start, b - start)).collect();
                (i, t.volume, window, silent)
            })
            .collect()
    };

    let separate = request.preset == Preset::Tracks;
    let texts: Vec<&TextOverlay> = request.texts.iter().filter(|t| !t.png.is_empty() && t.end > t.start).collect();

    // Lossless fast path: when the picture is untouched (no crop, text, cuts, slow-mo or
    // re-sizing), the source is already H.264, and `start` lands on a keyframe, copy the
    // video stream verbatim instead of decoding and re-encoding it.
    let copy_video_candidate = (target.video.is_none() && !target.for_concat || target.copy_video_for_concat)
        && matches!(request.preset, Preset::Original | Preset::Tracks)
        && !request.vertical
        && texts.is_empty()
        && parts.len() == 1
        && !slowed;
    let probed = if copy_video_candidate && !target.copy_video_for_concat || !texts.is_empty() {
        ffmpeg::probe(source).ok()
    } else {
        None
    };
    let copy_video = if target.copy_video_for_concat {
        copy_video_candidate
    } else {
        copy_video_candidate
            && probed.as_ref().is_some_and(|i| i.video_codec.as_deref() == Some("h264"))
            && ffmpeg::has_keyframe_near(source, start, 0.05)
    };

    let (video_kbps, audio_kbps) = match request.preset {
        Preset::Original | Preset::Gif | Preset::Tracks => (16_000, 192),
        Preset::Discord => {
            let audio = if enabled.is_empty() { 0.0 } else { 96.0 };
            let total_kbps = DISCORD_BYTES * 8.0 * 0.9 / 1000.0 / length;
            (((total_kbps - audio).max(250.0)) as u32, 96)
        }
    };

    let mut args: Vec<String> = vec![
        "-hide_banner".into(),
        "-loglevel".into(),
        "error".into(),
        "-nostdin".into(),
        "-progress".into(),
        "pipe:1".into(),
    ];
    if !copy_video {
        // Decoding and the filters share the export's thread budget too, not only encoding.
        args.extend([
            "-threads".into(),
            export_threads().to_string(),
            "-filter_complex_threads".into(),
            export_threads().to_string(),
        ]);
    }
    args.extend([
        "-ss".into(),
        format!("{start:.3}"),
        "-t".into(),
        format!("{span:.3}"),
        "-i".into(),
        ffmpeg::path_arg(source),
    ]);

    // Check whether a single untouched AAC track can also be stream-copied directly.
    let copy_single_audio = copy_video
        && !separate
        && enabled.len() == 1
        && (enabled[0].1 - 1.0).abs() < 0.001
        && enabled[0].2.is_none()
        && enabled[0].3.is_empty()
        && probed
            .as_ref()
            .and_then(|i| i.audio_codecs.get(enabled[0].0))
            .and_then(|c| c.as_deref())
            == Some("aac");

    if copy_video && !target.for_concat && (enabled.is_empty() || copy_single_audio) {
        args.extend(["-map".into(), "0:v:0".into(), "-c:v".into(), "copy".into()]);
        if copy_single_audio {
            args.extend(["-map".into(), format!("0:a:{}", enabled[0].0), "-c:a".into(), "copy".into()]);
        } else {
            args.push("-an".into());
        }
        return run_mp4_or_direct(&args, length, out, !separate, probed.as_ref(), enabled.len().max(1), &on_progress, cancelled);
    }

    // Before the main chain: words over the picture (on the source's own timeline, so they
    // go with the frames they were placed on), then the cuts and the slow parts.
    let mut filters: Vec<String> = Vec::new();
    let mut text_files = TextFiles(None);
    if !copy_video {
        let mut head = "[0:v]".to_string();
        if !texts.is_empty() {
            static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!("replix-text-{}-{n}", std::process::id()));
            std::fs::create_dir_all(&dir)?;
            text_files.0 = Some(dir.clone());
            let info = match probed.as_ref() {
                Some(i) if i.width > 0 && i.height > 0 => i.clone(),
                _ => ffmpeg::probe(source)?,
            };
            let (bx, by, bw, bh) = frame_box(info.width, info.height, request);
            for (k, text) in texts.iter().enumerate() {
                let file = dir.join(format!("text{k}.png"));
                std::fs::write(&file, png_bytes(&text.png)?)?;
                args.extend(["-i".into(), ffmpeg::path_arg(&file)]);
                let tall = ((text.height.clamp(0.01, 1.0) * bh / 2.0).round() * 2.0).max(2.0);
                filters.push(format!("[{}:v]scale=-2:{tall},format=rgba[tx{k}]", k + 1));
                let (x, y) = (bx + text.x.clamp(0.0, 1.0) * bw, by + text.y.clamp(0.0, 1.0) * bh);
                let (a, b) = (text.start - start, text.end - start);
                filters.push(format!(
                    "{head}[tx{k}]overlay=x={x:.1}-overlay_w/2:y={y:.1}-overlay_h/2:enable='between(t,{a:.3},{b:.3})'[ov{k}]"
                ));
                head = format!("[ov{k}]");
            }
        }
        let select = pick.as_ref().map(|p| format!("select='{p}',setpts=N/FRAME_RATE/TB"));
        let mut video: Vec<String> = Vec::new();
        if slowed {
            let cut = select.map(|s| format!("{s},")).unwrap_or_default();
            filters.push(format!("{head}{cut}null[vcut]"));
            filters.extend(speed_graph("vcut", "vslow", &pieces, false));
            head = "[vslow]".into();
        } else if let Some(s) = select {
            video.push(s);
        }
        if request.vertical {
            // Even sizes, as the encoders want them; the scale afterwards brings it to 1080x1920.
            video.push(format!(
                "crop=w='trunc(min(iw,ih*9/16)*{:.4}/2)*2':h='trunc(ow*16/9/2)*2':x='(iw-ow)*{:.3}':y='(ih-oh)*{:.3}'",
                request.crop_scale.clamp(0.2, 1.0),
                request.crop_x.clamp(0.0, 1.0),
                request.crop_y.clamp(0.0, 1.0)
            ));
        }
        match (request.preset, request.vertical) {
            (Preset::Original | Preset::Tracks, true) => video.push("scale=1080:1920:flags=lanczos".into()),
            (Preset::Original | Preset::Tracks, false) => {}
            (Preset::Discord, true) => video.push("scale=720:1280".into()),
            (Preset::Discord, false) => video.push("scale=-2:'min(720,ih)'".into()),
            (Preset::Gif, true) => video.push("fps=15,scale=360:640:flags=lanczos".into()),
            (Preset::Gif, false) => video.push("fps=15,scale=480:-2:flags=lanczos".into()),
        }
        if let Some((tw, th, tfps)) = target.video {
            video.push(format!(
                "scale={tw}:{th}:force_original_aspect_ratio=decrease,pad={tw}:{th}:(ow-iw)/2:(oh-ih)/2,setsar=1,fps={tfps}"
            ));
        } else if request.vertical {
            // A smaller frame rounds to sizes a hair off 9:16; the pixels stay square anyway.
            video.push("setsar=1".into());
        }
        if request.preset == Preset::Discord && video_kbps < 2500 {
            video.push("fps=30".into());
        }

        if gif {
            // A palette of its own keeps the colours clean within 256 of them.
            video.push("split[g0][g1]".into());
            filters.push(format!("{head}{}", video.join(",")));
            filters.push("[g0]palettegen=stats_mode=diff[pal]".into());
            filters.push("[g1][pal]paletteuse=dither=bayer:bayer_scale=4[v]".into());
        } else {
            video.push(format!("format={}", encoder.export_pix_fmt));
            filters.push(format!("{head}{}[v]", video.join(",")));
        }
    }

    // Cuts close the gaps in the sound too.
    let close = |from: &str, to: &str| -> Vec<String> {
        let cut = match &pick {
            Some(p) => format!("aselect='{p}',asetpts=N/SR/TB"),
            None => "anull".into(),
        };
        if slowed {
            // The slow parts after the cuts, as for the picture.
            let mut graph = vec![format!("[{from}]{cut}[{to}cut]")];
            graph.extend(speed_graph(&format!("{to}cut"), to, &pieces, true));
            graph
        } else {
            vec![format!("[{from}]{cut}[{to}]")]
        }
    };
    let mut has_audio = !enabled.is_empty();
    if !enabled.is_empty() {
        let mut inputs = String::new();
        for (k, (i, volume, window, silent)) in enabled.iter().enumerate() {
            let mut silence = window
                .map(|(a, b)| format!(",volume=0:enable='not(between(t,{a:.3},{b:.3}))'"))
                .unwrap_or_default();
            for (a, b) in silent {
                silence.push_str(&format!(",volume=0:enable='between(t,{a:.3},{b:.3})'"));
            }
            if separate {
                // One copy for the mix, one for the track's own stream.
                filters.push(format!("[0:a:{i}]volume={volume:.3}{silence},asplit[a{k}][s{k}]"));
                filters.extend(close(&format!("s{k}"), &format!("t{k}")));
            } else {
                filters.push(format!("[0:a:{i}]volume={volume:.3}{silence}[a{k}]"));
            }
            inputs.push_str(&format!("[a{k}]"));
        }
        if enabled.len() == 1 {
            filters.push(format!("{inputs}anull[mix]"));
        } else {
            filters.push(format!("{inputs}amix=inputs={}:normalize=0:dropout_transition=0[mix]", enabled.len()));
        }
        if target.for_concat {
            filters.extend(close("mix", "aout_raw"));
            filters.push("[aout_raw]aresample=48000,aformat=sample_fmts=fltp:channel_layouts=stereo[aout]".into());
        } else {
            filters.extend(close("mix", "aout"));
        }
    } else if target.for_concat {
        // Concat parts always carry a 48 kHz stereo audio stream so they join with `-c copy`.
        let silence_idx = 1 + texts.len();
        args.extend(["-f".into(), "lavfi".into(), "-t".into(), format!("{length:.3}"), "-i".into(), "anullsrc=r=48000:cl=stereo".into()]);
        filters.push(format!("[{silence_idx}:a]aformat=sample_fmts=fltp:channel_layouts=stereo[aout]"));
        has_audio = true;
    }

    if !filters.is_empty() {
        args.extend(["-filter_complex".into(), filters.join(";")]);
    }
    if copy_video {
        args.extend(["-map".into(), "0:v:0".into(), "-c:v".into(), "copy".into()]);
        if target.for_concat {
            args.extend(["-bsf:v".into(), "h264_mp4toannexb".into()]);
        }
    } else {
        args.extend(["-map".into(), "[v]".into()]);
    }
    if !has_audio {
        args.push("-an".into());
    } else {
        args.extend(["-map".into(), "[aout]".into()]);
        if separate {
            args.extend(ffmpeg::name_track(0, &crate::i18n::tr("Mix")));
            for (k, (i, _, _, _)) in enabled.iter().enumerate() {
                let name = names.get(*i).cloned().unwrap_or_else(|| format!("Track {}", i + 1));
                args.extend(["-map".into(), format!("[t{k}]")]);
                args.extend(ffmpeg::name_track(k + 1, &name));
            }
        }
        args.extend(ffmpeg::aac("a", audio_kbps));
    }
    if gif {
        args.extend(["-loop".into(), "0".into()]);
    } else if !copy_video {
        args.extend(crate::encoder::args(encoder, video_kbps));
        if encoder.codec == "libx264" {
            // The software encoder would otherwise take every core.
            args.extend(["-threads".into(), export_threads().to_string()]);
        }
    }
    if target.for_concat {
        args.extend(["-f".into(), "mpegts".into(), "-y".into(), ffmpeg::path_arg(out)]);
        return run(&args, length, out, on_progress, cancelled);
    }
    let mp4 = !gif && !separate;
    run_mp4_or_direct(&args, length, out, mp4, probed.as_ref(), enabled.len().max(1), &on_progress, cancelled)
}

/// Runs an export command. For MP4 outputs, reserves `moov` room at the front to avoid the
/// full-file rewrite of `-movflags +faststart`, falling back to `+faststart` only if the
/// reservation proved too small.
#[allow(clippy::too_many_arguments)]
fn run_mp4_or_direct(
    base_args: &[String],
    length: f64,
    out: &Path,
    mp4: bool,
    probed: Option<&ffmpeg::MediaInfo>,
    audio_tracks: usize,
    on_progress: &impl Fn(f64),
    cancelled: &dyn Fn() -> bool,
) -> Result<()> {
    if !mp4 {
        let mut args = base_args.to_vec();
        args.extend(["-y".into(), ffmpeg::path_arg(out)]);
        return run(&args, length, out, on_progress, cancelled);
    }
    let fps = probed.map(|i| i.fps.round() as u32).filter(|&f| f > 0).unwrap_or(60).max(60);
    let room = ffmpeg::moov_room(length, fps, audio_tracks);
    let mut args = base_args.to_vec();
    args.extend(["-moov_size".into(), room.to_string(), "-y".into(), ffmpeg::path_arg(out)]);
    match run(&args, length, out, on_progress, cancelled) {
        Ok(()) => Ok(()),
        Err(e) if e.to_string().contains("reserved_moov_size is too small") => {
            log::warn!("export reserved moov_size too small, retrying with +faststart");
            let mut retry = base_args.to_vec();
            retry.extend(["-movflags".into(), "+faststart".into(), "-y".into(), ffmpeg::path_arg(out)]);
            run(&retry, length, out, on_progress, cancelled)
        }
        Err(e) => Err(e),
    }
}

/// Runs an export's FFmpeg (its arguments include `-progress pipe:1` and the output `out`),
/// passing on how far it got as a share of `length` seconds. A cancelled, stuck or failed
/// run leaves no file behind.
pub(crate) fn run(args: &[String], length: f64, out: &Path, on_progress: impl Fn(f64), cancelled: &dyn Fn() -> bool) -> Result<()> {
    // Below normal priority, like the other helper jobs: an export can run while a game does.
    let mut cmd = std::process::Command::new(ffmpeg::exe());
    crate::platform::background(&mut cmd, true);
    let mut child = Reaped(cmd
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn_tied()
        .context("FFmpeg could not be started")?);
    let stderr = child.0.stderr.take().unwrap();
    let errors = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = std::io::Read::read_to_string(&mut BufReader::new(stderr), &mut text);
        text
    });
    // Progress is read on a thread of its own, so an FFmpeg that stops moving (a stuck
    // decoder, a drive that went away) is noticed and ended: exports run one at a time,
    // and a stalled one would hold up every export after it.
    let (progress, moved) = std::sync::mpsc::channel();
    if let Some(stdout) = child.0.stdout.take() {
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if let Some(us) = line.strip_prefix("out_time_us=").and_then(|v| v.parse::<f64>().ok()) {
                    let _ = progress.send(us);
                }
            }
        });
    }
    let watched = watch_export(child, &moved, Watch::new(length, std::time::Instant::now()), cancelled, |us| {
        on_progress((us / 1_000_000.0 / length).clamp(0.0, 1.0));
    });
    let status = match watched {
        Ok(status) => status,
        Err(e) => {
            let _ = std::fs::remove_file(out);
            return Err(e);
        }
    };
    let text = errors.join().unwrap_or_default();
    if !status.success() {
        let _ = std::fs::remove_file(out);
        bail!("{}", ffmpeg::last_lines(&text, 3));
    }
    on_progress(1.0);
    Ok(())
}

/// How long an export may go without its time moving forward before it counts as stuck.
const EXPORT_STALL: std::time::Duration = std::time::Duration::from_secs(180);
/// The same once all of it is encoded: moving the index to the front rewrites the whole
/// file, which moves no time forward and can take a while for a long export on a slow drive.
const EXPORT_FINISH: std::time::Duration = std::time::Duration::from_secs(20 * 60);

/// CPU time that counts as an export still working while its time stands still: a GIF's
/// palette is made from the whole selection before the first frame is written.
const EXPORT_WORKING: std::time::Duration = std::time::Duration::from_millis(250);

/// Tells a running export from a stuck one by how long it has neither moved its time
/// forward nor used the processor.
struct Watch {
    length: f64,
    furthest: f64,
    cpu: std::time::Duration,
    since: std::time::Instant,
    stall: std::time::Duration,
    finish: std::time::Duration,
}

impl Watch {
    fn new(length: f64, now: std::time::Instant) -> Self {
        Self { length, furthest: f64::MIN, cpu: std::time::Duration::ZERO, since: now, stall: EXPORT_STALL, finish: EXPORT_FINISH }
    }

    fn saw(&mut self, us: f64, now: std::time::Instant) {
        if us > self.furthest {
            self.furthest = us;
            self.since = now;
        }
    }

    /// The process's CPU time so far.
    fn worked(&mut self, cpu: std::time::Duration, now: std::time::Instant) {
        if cpu >= self.cpu + EXPORT_WORKING {
            self.cpu = cpu;
            self.since = now;
        }
    }

    fn stuck(&self, now: std::time::Instant) -> bool {
        let finishing = self.furthest / 1_000_000.0 >= self.length - 0.5;
        now.duration_since(self.since) > if finishing { self.finish } else { self.stall }
    }
}

/// The error of an export someone cancelled.
pub const CANCELLED: &str = "Export cancelled";

/// Waits for an export's FFmpeg to end, passing on its progress, and kills it once it is
/// stuck or cancelled, also after it closed its output, until the process itself is gone.
/// A busy process counts as working, so cancelling is the way out of one that never ends.
fn watch_export(
    mut child: Reaped,
    moved: &std::sync::mpsc::Receiver<f64>,
    mut watch: Watch,
    cancelled: &dyn Fn() -> bool,
    mut on_progress: impl FnMut(f64),
) -> Result<std::process::ExitStatus> {
    let mut open = true;
    loop {
        if let Some(status) = child.0.try_wait()? {
            for us in moved.try_iter() {
                on_progress(us);
            }
            return Ok(status);
        }
        if open {
            match moved.recv_timeout(std::time::Duration::from_millis(500)) {
                Ok(us) => {
                    watch.saw(us, std::time::Instant::now());
                    on_progress(us);
                }
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => open = false,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            }
        } else {
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        if let Some(cpu) = crate::platform::cpu_time(&child.0) {
            watch.worked(cpu, std::time::Instant::now());
        }
        if cancelled() {
            drop(child);
            bail!(CANCELLED);
        }
        // Checked on every pass: FFmpeg repeats its last time twice a second while stuck.
        if watch.stuck(std::time::Instant::now()) {
            drop(child);
            bail!(crate::i18n::tr("FFmpeg stopped making progress"));
        }
    }
}

/// Threads an export may use at each stage (decoding, filters, encoding): half the cores,
/// at least one. Together with the export's lower priority this leaves a game running
/// beside it more room; it is no hard reservation.
pub(crate) fn export_threads() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get() / 2).max(1)
}

pub fn save_frame(source: &Path, time: f64, out: &Path) -> Result<()> {
    let args: Vec<String> = vec![
        "-ss".into(),
        format!("{:.3}", time.max(0.0)),
        "-i".into(),
        ffmpeg::path_arg(source),
        "-frames:v".into(),
        "1".into(),
        "-update".into(),
        "1".into(),
        "-y".into(),
        ffmpeg::path_arg(out),
    ];
    ffmpeg::run(&args)
}

/// Bars across a track's lane in the editor.
pub const PEAKS: usize = 1200;

/// Kills and reaps FFmpeg on every way out, an early return or error included.
struct Reaped(std::process::Child);

impl Drop for Reaped {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A track's loudness over time, 0 to 1, made once and kept with its preview material.
/// FFmpeg streams the decoded track at 48 kHz, the rate Replix records at, with all of its
/// channels, and only the loudest sample of any channel per bar is kept: memory stays the
/// same for a one-hour session as for a short clip, and neither opposite channels nor high
/// notes are lost to mixing or resampling. The whole track is still decoded once, so it is made only
/// for the editor of `round`, in the shared media turn, and at a low priority. A reader
/// thread does the counting; this one watches it, so the round ending or a stuck decoder
/// ends the job even while no output arrives.
/// Reads the channel count cached by `prepare` in sibling `info.json`, avoiding an extra
/// `ffprobe` launch for every split track `a{n}.m4a`.
fn cached_channels(audio: &Path) -> Option<u32> {
    let idx: usize = audio.file_stem()?.to_str()?.strip_prefix('a')?.parse().ok()?;
    let info_path = audio.parent()?.join("info.json");
    let probed: Probed = serde_json::from_slice(&std::fs::read(info_path).ok()?).ok()?;
    probed.channels.get(idx).copied().filter(|&c| c > 0)
}

pub fn waveform(audio: &Path, duration: f64, round: u64) -> Result<Vec<f32>> {
    let cached = audio.with_extension("peaks");
    let read_cache = || {
        let bytes = std::fs::read(&cached).ok().filter(|b| b.len() == PEAKS * 4)?;
        Some(bytes.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect::<Vec<f32>>())
    };
    if let Some(peaks) = read_cache() {
        return Ok(peaks);
    }
    match media::run_needed_shared(&media::Demand::new(round.max(1)), |wanted| {
        // Made by another request while this one waited.
        if let Some(peaks) = read_cache() {
            return Ok(peaks);
        }
        // Every channel the track has is counted as it is, never mixed down first: in a
        // mix, opposite channels cancel and a loud passage would look quiet.
        let channels = match cached_channels(audio) {
            Some(c) => c,
            None => ffmpeg::probe_while(audio, wanted)?.audio_channels.first().copied().unwrap_or(2),
        };
        decode_peaks(audio, duration, channels.clamp(1, 16) as usize, wanted, &cached)
    }) {
        media::Outcome::Done(peaks) => Ok(peaks),
        media::Outcome::Stopped => Err(media::Stopped.into()),
        media::Outcome::Failed(e) => Err(e),
    }
}

fn decode_peaks(
    audio: &Path,
    duration: f64,
    channels: usize,
    wanted: &(dyn Fn() -> bool + Sync),
    cached: &Path,
) -> Result<Vec<f32>> {
    let mut child = Reaped(
        ffmpeg::command()
            .args(["-threads", "1", "-i"])
            .arg(ffmpeg::path_arg(audio))
            .args(["-vn", "-filter_threads", "1", "-ar", "48000", "-ac", &channels.to_string(), "-f", "s16le", "pipe:1"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn_tied()
            .context("FFmpeg could not be started")?,
    );
    let stdout = child.0.stdout.take().context("no output")?;
    let frames = (duration.max(0.1) * crate::audio::RATE as f64) as usize;
    let (done, result) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        crate::platform::lower_thread_priority();
        let _ = done.send(count_peaks(stdout, frames, channels));
    });
    // Decoding AAC runs far faster than real time; this only catches a stuck decoder.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs_f64(60.0 + duration.max(0.0) / 4.0);
    let peaks = loop {
        match result.recv_timeout(std::time::Duration::from_millis(100)) {
            Ok(peaks) => break peaks?,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                // Dropping `child` kills FFmpeg, which ends the reader too.
                if !wanted() {
                    return Err(media::Stopped.into());
                }
                if std::time::Instant::now() > deadline {
                    bail!("the audio decoder stopped responding");
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => bail!("could not read the track"),
        }
    };
    // The output ended, so FFmpeg is exiting; its status says whether the track was whole.
    let exited = loop {
        if let Some(status) = child.0.try_wait()? {
            break status;
        }
        if !wanted() {
            return Err(media::Stopped.into());
        }
        if std::time::Instant::now() > deadline {
            bail!("the audio decoder stopped responding");
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    if !exited.success() {
        bail!("could not read the track");
    }
    let loudest = peaks.iter().copied().max().filter(|&m| m > 0).unwrap_or(1) as f32;
    let peaks: Vec<f32> = peaks.into_iter().map(|v| (v as f32 / loudest).sqrt()).collect();
    let _ = std::fs::write(cached, peaks.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>());
    Ok(peaks)
}

/// First frame index `n` where `n * PEAKS / frames > bar`, matching the per-frame bucket
/// formula `(n * PEAKS / frames).min(PEAKS - 1)` without dividing on every frame.
#[inline]
fn next_bar_frame(bar: usize, frames: usize) -> usize {
    if bar + 1 >= PEAKS {
        return usize::MAX;
    }
    ((bar + 1) * frames).div_ceil(PEAKS)
}

/// Maximum absolute sample value across a slice of little-endian 16-bit samples.
#[inline]
fn max_abs_s16le(bytes: &[u8]) -> u16 {
    let mut peak = 0u16;
    for chunk in bytes.as_chunks::<2>().0 {
        let v = i16::from_le_bytes(*chunk).unsigned_abs();
        if v > peak {
            peak = v;
        }
    }
    peak
}

/// The loudest sample of any channel per bar, from interleaved 16-bit audio.
fn count_peaks(mut input: impl std::io::Read, frames: usize, channels: usize) -> std::io::Result<Vec<u16>> {
    let frames = frames.max(1);
    let frame_bytes = 2 * channels;
    let mut peaks = vec![0u16; PEAKS];
    let mut buf = vec![0u8; 256 * 1024];
    let (mut n, mut used) = (0usize, 0usize);
    let mut bar = 0usize;
    let mut next_bar = next_bar_frame(bar, frames);
    loop {
        let read = input.read(&mut buf[used..])?;
        if read == 0 {
            return Ok(peaks);
        }
        used += read;
        // A frame holds one sample per channel; a partial one waits for the next read.
        let whole_frames = used / frame_bytes;
        let whole = whole_frames * frame_bytes;
        let mut off = 0usize;
        let mut left = whole_frames;
        while left > 0 {
            while n >= next_bar && bar + 1 < PEAKS {
                bar += 1;
                next_bar = next_bar_frame(bar, frames);
            }
            let take = left.min(next_bar.saturating_sub(n));
            let bytes = take * frame_bytes;
            // All samples in `take` frames belong to `bar`, so the loudest sample across
            // every channel and frame is the bar's peak.
            let chunk_peak = max_abs_s16le(&buf[off..off + bytes]);
            if chunk_peak > peaks[bar] {
                peaks[bar] = chunk_peak;
            }
            off += bytes;
            n += take;
            left -= take;
        }
        buf.copy_within(whole..used, 0);
        used -= whole;
    }
}

/// Copies each audio track of a clip into a file of its own. They are written under other
/// names and renamed once all are whole: a track's own name is how a later open tells it
/// is there, so one cut short by a stop, a pause or Replix quitting must never carry it.
/// `duration` is the clip's length, to say how far it got.
fn split_tracks(path: &Path, audio: &[PathBuf], need: u64, duration: f64, report: &(dyn Fn(Preparing) + Sync)) -> Result<()> {
    let part = |out: &PathBuf| out.with_extension("part.m4a");
    let mut args: Vec<String> = vec!["-i".into(), ffmpeg::path_arg(path)];
    for (i, out) in audio.iter().enumerate() {
        args.extend(["-map".into(), format!("0:a:{i}"), "-c".into(), "copy".into(), "-y".into(), ffmpeg::path_arg(&part(out))]);
    }
    let total = duration.max(0.0);
    let step = |done: f64| report(Preparing::Splitting { done: done.clamp(0.0, total), total });
    report(Preparing::Waiting);
    let copy = |go: &(dyn Fn() -> bool + Sync)| {
        step(0.0);
        ffmpeg::run_with_progress(&args, go, &step)
    };
    let split = match media::run_needed(&media::Demand::new(need), copy) {
        media::Outcome::Done(()) => audio.iter().try_for_each(|out| std::fs::rename(part(out), out)).map_err(|e| Some(e.into())),
        media::Outcome::Stopped => Err(None),
        media::Outcome::Failed(e) => Err(Some(e)),
    };
    let Err(failure) = split else { return Ok(()) };
    for out in audio {
        let _ = std::fs::remove_file(part(out));
        let _ = std::fs::remove_file(out);
    }
    Err(match failure {
        Some(e) => e.context("could not split the audio tracks"),
        // Not a failure: the editor closed or the window was hidden. It asks again.
        None => media::Stopped.into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Material of clips that are gone, or long unopened, is removed; what is in use stays.
    #[test]
    fn editor_material_of_gone_and_unused_clips_is_removed() {
        let root = std::env::temp_dir().join(format!("replix-prune-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let week = std::time::Duration::from_secs(7 * 24 * 60 * 60);
        let make = |id: &str, age: std::time::Duration| {
            let dir = root.join(id);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("a0.m4a"), vec![0u8; 1000]).unwrap();
            let info = std::fs::File::create(dir.join("info.json")).unwrap();
            info.set_modified(std::time::SystemTime::now() - age).unwrap();
        };
        make("fresh", std::time::Duration::ZERO);
        make("gone", std::time::Duration::ZERO);
        make("old", 3 * week);
        make("opened-again", 3 * week);
        make("busy", std::time::Duration::ZERO);
        let ids: std::collections::HashSet<String> = ["fresh", "old", "opened-again"].map(String::from).into();
        // Opening a clip marks its material as used.
        mark_used(&root.join("opened-again"));
        let busy = lock_for("busy");
        let held = busy.lock();
        let freed = prune_older_than(&root, &ids, 2 * week);
        drop(held);
        let mut left: Vec<String> =
            std::fs::read_dir(&root).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        left.sort();
        assert_eq!(left, ["busy", "fresh", "opened-again"]);
        assert_eq!(freed, 2000);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The MKV for video editors has the mix first, then every track that is heard on its
    /// own with its name, each as long as the cut clip; a muted track is left out.
    #[test]
    fn separate_tracks_export_keeps_each_track() {
        if ffmpeg::missing_for_test() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("replix-tracks-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let clip = dir.join("clip.mp4");
        let made = std::process::Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i", "testsrc2=size=320x180:rate=30", "-f", "lavfi", "-i", "sine=f=440:r=48000"])
            .args(["-f", "lavfi", "-i", "sine=f=880:r=48000", "-f", "lavfi", "-i", "sine=f=220:r=48000", "-t", "4"])
            .args(["-map", "0:v", "-map", "1:a", "-map", "2:a", "-map", "3:a", "-c:v", "libx264", "-preset", "ultrafast", "-c:a", "aac", "-y"])
            .arg(&clip)
            .status()
            .unwrap();
        assert!(made.success());
        let track = |enabled| TrackEdit { enabled, volume: 1.0, start: None, end: None, removed: false, silent: Vec::new() };
        let request = ExportRequest {
            trim_start: 0.5,
            trim_end: 3.5,
            tracks: vec![track(true), track(false), track(true)],
            preset: Preset::Tracks,
            cuts: vec![[1.0, 2.0]],
            vertical: false,
            crop_x: 0.5,
            crop_y: 0.5,
            crop_scale: 1.0,
            master_volume: 1.0,
            speeds: Vec::new(),
            texts: Vec::new(),
        };
        let out = dir.join("out.mkv");
        let names = ["Game".to_string(), "Discord".to_string(), "Microphone".to_string()];
        export(&clip, &request, &names, crate::encoder::software(), &out, |_| {}, &|| false).unwrap();
        let info = ffmpeg::probe(&out).unwrap();
        assert_eq!(info.audio_titles, vec![Some("Mix".to_string()), Some("Game".to_string()), Some("Microphone".to_string())]);
        assert!((info.duration - 2.0).abs() < 0.2, "the cut is closed: {}", info.duration);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn plain(trim_end: f64) -> ExportRequest {
        ExportRequest {
            trim_start: 0.0,
            trim_end,
            tracks: vec![TrackEdit { enabled: true, volume: 1.0, start: None, end: None, removed: false, silent: Vec::new() }],
            preset: Preset::Original,
            cuts: Vec::new(),
            vertical: false,
            crop_x: 0.5,
            crop_y: 0.5,
            crop_scale: 1.0,
            master_volume: 1.0,
            speeds: Vec::new(),
            texts: Vec::new(),
        }
    }

    #[test]
    fn pieces_follow_cuts_and_slow_parts() {
        let request = ExportRequest {
            trim_start: 1.0,
            cuts: vec![[4.0, 5.0]],
            speeds: vec![Speed { start: 3.0, end: 6.0, factor: 0.5 }, Speed { start: 8.0, end: 20.0, factor: 0.1 }],
            ..plain(9.0)
        };
        // Kept: 1–4 and 5–9, as 0–3 and 3–7. Slow from 3 to 6 (2–3 and 3–4 once cut together)
        // and, at a quarter at the slowest, from 8 on (6–7).
        assert_eq!(pieces(&request), vec![(0.0, 2.0, 1.0), (2.0, 4.0, 0.5), (4.0, 6.0, 1.0), (6.0, 7.0, 0.25)]);
        assert_eq!(pieces(&plain(5.0)), vec![(0.0, 5.0, 1.0)]);
        assert_eq!(tempo(0.25), "atempo=0.5,atempo=0.5");
        assert_eq!(tempo(1.0), "anull");
    }

    fn sample_clip(dir: &Path) -> std::path::PathBuf {
        let clip = dir.join("clip.mp4");
        let made = std::process::Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i", "color=c=black:size=320x180:rate=30", "-f", "lavfi", "-i", "sine=f=440:r=48000"])
            .args(["-t", "4", "-c:v", "libx264", "-preset", "ultrafast", "-c:a", "aac", "-y"])
            .arg(&clip)
            .status()
            .unwrap();
        assert!(made.success());
        clip
    }

    /// A slow part makes the export longer by what it slows, picture and sound alike.
    #[test]
    fn slow_parts_lengthen_the_export() {
        if ffmpeg::missing_for_test() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("replix-slow-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let clip = sample_clip(&dir);
        let request = ExportRequest { speeds: vec![Speed { start: 1.0, end: 2.0, factor: 0.5 }], ..plain(4.0) };
        let out = dir.join("slow.mp4");
        export(&clip, &request, &["Game".into()], crate::encoder::software(), &out, |_| {}, &|| false).unwrap();
        let info = ffmpeg::probe(&out).unwrap();
        assert!((info.duration - 5.0).abs() < 0.25, "4 s with one of them at half speed: {}", info.duration);
        assert_eq!(info.audio_channels.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// How loud the export is between two moments, in dB (-91 for silence).
    fn loudness(file: &Path, from: f64, length: f64) -> f64 {
        let out = std::process::Command::new("ffmpeg")
            .args(["-hide_banner", "-ss", &format!("{from:.2}"), "-t", &format!("{length:.2}"), "-i"])
            .arg(file)
            .args(["-vn", "-af", "volumedetect", "-f", "null", "-"])
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stderr);
        let line = text.lines().find(|l| l.contains("max_volume:")).unwrap_or("max_volume: -91 dB");
        line.split("max_volume:").nth(1).and_then(|v| v.trim().trim_end_matches("dB").trim().parse().ok()).unwrap_or(-91.0)
    }

    /// A track silenced in one stretch is quiet there and plays on around it, while the
    /// clip keeps its length.
    #[test]
    fn a_track_is_silent_where_it_was_taken_out() {
        if ffmpeg::missing_for_test() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("replix-silent-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let clip = sample_clip(&dir);
        let mut request = plain(4.0);
        request.tracks[0].silent = vec![[1.0, 2.5]];
        let out = dir.join("silent.mp4");
        export(&clip, &request, &["Game".into()], crate::encoder::software(), &out, |_| {}, &|| false).unwrap();
        assert!((ffmpeg::probe(&out).unwrap().duration - 4.0).abs() < 0.2);
        assert!(loudness(&out, 1.3, 0.8) < -60.0, "silent inside: {}", loudness(&out, 1.3, 0.8));
        assert!(loudness(&out, 0.2, 0.6) > -30.0, "heard before");
        assert!(loudness(&out, 2.9, 0.6) > -30.0, "heard after");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The colour of one pixel of the export at a moment.
    fn pixel(file: &Path, at: f64, x: u32, y: u32) -> [u8; 3] {
        let out = std::process::Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-ss", &format!("{at:.2}"), "-i"])
            .arg(file)
            .args(["-frames:v", "1", "-vf", &format!("crop=1:1:{x}:{y},format=rgb24"), "-f", "rawvideo", "-"])
            .output()
            .unwrap();
        [out.stdout[0], out.stdout[1], out.stdout[2]]
    }

    /// Words are laid over the picture where and while the editor placed them, inside the
    /// 9:16 frame when that is the format.
    #[test]
    fn texts_are_laid_over_the_picture() {
        use base64::Engine;
        if ffmpeg::missing_for_test() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("replix-text-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let clip = sample_clip(&dir);
        // A white box stands in for the page's drawing of the words.
        let png = dir.join("white.png");
        let made = std::process::Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i", "color=c=white:size=40x20", "-frames:v", "1", "-y"])
            .arg(&png)
            .status()
            .unwrap();
        assert!(made.success());
        let url = format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(std::fs::read(&png).unwrap()));
        let text = TextOverlay { text: "GG".into(), x: 0.25, y: 0.5, size: 0.1, height: 0.2, start: 1.0, end: 2.0, png: url };

        let out = dir.join("text.mp4");
        let request = ExportRequest { texts: vec![text.clone()], ..plain(4.0) };
        export(&clip, &request, &["Game".into()], crate::encoder::software(), &out, |_| {}, &|| false).unwrap();
        // At a quarter across, half way down: white while shown, black before and after.
        assert!(pixel(&out, 1.5, 80, 90).iter().all(|c| *c > 200));
        assert!(pixel(&out, 0.5, 80, 90).iter().all(|c| *c < 50));
        assert!(pixel(&out, 2.8, 80, 90).iter().all(|c| *c < 50));

        // In 9:16 the frame is the crop: a quarter across it, in a picture 1080 wide.
        let out = dir.join("tall.mp4");
        let request = ExportRequest { vertical: true, texts: vec![text], ..plain(4.0) };
        export(&clip, &request, &["Game".into()], crate::encoder::software(), &out, |_| {}, &|| false).unwrap();
        assert!(pixel(&out, 1.5, 270, 960).iter().all(|c| *c > 200));
        assert!(pixel(&out, 1.5, 810, 960).iter().all(|c| *c < 50));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An export whose time stands still is stuck, however often that time is repeated or
    /// if nothing arrives at all; finishing up is given longer.
    #[test]
    fn an_export_is_stuck_when_its_time_stands_still() {
        let start = std::time::Instant::now();
        let at = |s: u64| start + std::time::Duration::from_secs(s);
        let watch = Watch::new(60.0, start);
        assert!(!watch.stuck(at(10)));
        assert!(watch.stuck(at(EXPORT_STALL.as_secs() + 1)), "silence");

        let mut watch = Watch::new(60.0, start);
        watch.saw(10e6, at(1));
        for s in 2..=EXPORT_STALL.as_secs() + 2 {
            watch.saw(10e6, at(s));
        }
        assert!(watch.stuck(at(EXPORT_STALL.as_secs() + 2)), "the same time over and over");

        let mut watch = Watch::new(60.0, start);
        watch.saw(30e6, at(1));
        watch.saw(31e6, at(EXPORT_STALL.as_secs()));
        assert!(!watch.stuck(at(EXPORT_STALL.as_secs() + 60)), "moving on, even slowly");

        let mut watch = Watch::new(60.0, start);
        watch.saw(59.8e6, at(1));
        assert!(!watch.stuck(at(EXPORT_STALL.as_secs() + 60)), "rewriting the index at the end");
        assert!(watch.stuck(at(EXPORT_FINISH.as_secs() + 2)));

        // A GIF's palette: no time moves forward, but the processor is busy.
        let mut watch = Watch::new(60.0, start);
        for s in 1..=EXPORT_STALL.as_secs() + 60 {
            watch.worked(std::time::Duration::from_secs(s), at(s));
        }
        assert!(!watch.stuck(at(EXPORT_STALL.as_secs() + 60)), "busy without output");
        assert!(watch.stuck(at(2 * EXPORT_STALL.as_secs() + 61)), "then idle");
    }

    /// A process that closes its output and then hangs is still killed once it is stuck,
    /// and one that ends on its own is waited for.
    #[test]
    fn a_stuck_export_is_ended_after_its_output_closes() {
        let start = |script: &str| {
            let mut shell = if cfg!(windows) {
                let mut c = std::process::Command::new("powershell");
                c.args(["-NoProfile", "-Command"]);
                c
            } else {
                let mut c = std::process::Command::new("sh");
                c.arg("-c");
                c
            };
            Reaped(
                shell
                    .arg(script)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .unwrap(),
            )
        };
        let quick = |now| Watch { stall: std::time::Duration::from_secs(2), ..Watch::new(60.0, now) };
        // Its progress already ended (the sender is gone), the process lives on, idle.
        let (_, moved) = std::sync::mpsc::channel::<f64>();
        let begun = std::time::Instant::now();
        let hung = watch_export(start(if cfg!(windows) { "Start-Sleep 60" } else { "sleep 60" }), &moved, quick(begun), &|| false, |_| {});
        assert!(hung.is_err());
        let took = begun.elapsed();
        assert!(took >= std::time::Duration::from_secs(2) && took < std::time::Duration::from_secs(20), "{took:?}");

        let (_, moved) = std::sync::mpsc::channel::<f64>();
        let done = watch_export(start("exit 3"), &moved, quick(std::time::Instant::now()), &|| false, |_| {}).unwrap();
        assert_eq!(done.code(), Some(3));

        // Cancelled: ended at once, even while busy.
        let (_, moved) = std::sync::mpsc::channel::<f64>();
        let begun = std::time::Instant::now();
        let busy = start(if cfg!(windows) { "while ($true) {}" } else { "while :; do :; done" });
        let stop = watch_export(busy, &moved, Watch::new(60.0, begun), &|| begun.elapsed() > std::time::Duration::from_secs(1), |_| {});
        assert_eq!(stop.unwrap_err().to_string(), CANCELLED);
        assert!(begun.elapsed() < std::time::Duration::from_secs(10));
    }

    /// Split tracks appear under their own names only once whole; a stopped split leaves
    /// nothing a later open could take for them.
    #[test]
    fn split_tracks_appear_only_when_whole() {
        if ffmpeg::missing_for_test() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("replix-split-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let clip = dir.join("clip.mp4");
        let status = std::process::Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i", "testsrc=s=64x64:d=1", "-f", "lavfi", "-i", "sine=d=1"])
            .args(["-f", "lavfi", "-i", "sine=f=880:d=1", "-map", "0:v", "-map", "1:a", "-map", "2:a", "-c:v", "libx264", "-c:a", "aac", "-y"])
            .arg(&clip)
            .status()
            .unwrap();
        assert!(status.success());
        let audio: Vec<PathBuf> = (0..2).map(|i| dir.join(format!("a{i}.m4a"))).collect();
        let names = || {
            let mut n: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
            n.sort();
            n
        };

        let (_rounds, round) = media::test_rounds();
        media::end_round(round);
        let stopped = split_tracks(&clip, &audio, round, 1.0, &|_| {}).unwrap_err();
        assert!(media::is_stopped(&stopped));
        assert_eq!(names(), ["clip.mp4"], "nothing left behind by a stopped split");

        // The page hears how far it got, in seconds of the clip, never past its end.
        let steps = Mutex::new(Vec::new());
        let next = round + 1;
        split_tracks(&clip, &audio, next, 1.0, &|s| steps.lock().push(s)).unwrap();
        assert_eq!(names(), ["a0.m4a", "a1.m4a", "clip.mp4"]);
        let steps = steps.into_inner();
        assert!(steps.contains(&Preparing::Splitting { done: 0.0, total: 1.0 }), "{steps:?}");
        assert!(steps.iter().all(|s| match s {
            Preparing::Splitting { done, total } => *done <= *total,
            _ => true,
        }));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn waveform_has_one_bar_per_peak_and_follows_loudness() {
        if ffmpeg::missing_for_test() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("replix-wave-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let audio = dir.join("a0.m4a");
        // One second of silence, then one second of tone.
        let status = std::process::Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i", "anullsrc=r=48000:cl=stereo:d=1", "-f", "lavfi", "-i", "sine=f=440:r=48000:d=1"])
            .args(["-filter_complex", "[0:a][1:a]concat=n=2:v=0:a=1", "-c:a", "aac", "-y"])
            .arg(&audio)
            .status()
            .unwrap();
        assert!(status.success());
        let (_rounds, round) = media::test_rounds();
        let peaks = waveform(&audio, 2.0, round).unwrap();
        assert_eq!(peaks.len(), PEAKS);
        let quiet = peaks[..PEAKS / 2 - 50].iter().copied().fold(0f32, f32::max);
        let loud = peaks[PEAKS / 2 + 50..].iter().copied().fold(1f32, f32::min);
        assert!(quiet < 0.1 && loud > 0.5, "quiet {quiet}, loud {loud}");
        // Opposite channels and a high tone still show as loud.
        let tricky = dir.join("a1.m4a");
        let status = std::process::Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i", "aevalsrc=0.5*sin(2*PI*440*t)|-0.5*sin(2*PI*440*t):s=48000:d=1"])
            .args(["-f", "lavfi", "-i", "aevalsrc=0.5*sin(2*PI*9000*t)|0.5*sin(2*PI*9000*t):s=48000:d=1"])
            .args(["-filter_complex", "[0:a][1:a]concat=n=2:v=0:a=1", "-c:a", "aac", "-b:a", "192k", "-y"])
            .arg(&tricky)
            .status()
            .unwrap();
        assert!(status.success());
        let both = waveform(&tricky, 2.0, round).unwrap();
        let first = both[50..PEAKS / 2 - 50].iter().copied().fold(1f32, f32::min);
        let second = both[PEAKS / 2 + 50..PEAKS - 50].iter().copied().fold(1f32, f32::min);
        assert!(first > 0.8 && second > 0.8, "opposite channels {first}, high tone {second}");
        // The second call reads what the first one kept.
        assert_eq!(waveform(&audio, 2.0, round).unwrap(), peaks);

        // A 5.1 track whose channels oppose each other still shows as loud.
        let surround = dir.join("a3.m4a");
        let status = std::process::Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-f", "lavfi"])
            .args(["-i", "aevalsrc=0.5*sin(2*PI*440*t)|-0.5*sin(2*PI*440*t)|0.5*sin(2*PI*440*t)|0|-0.5*sin(2*PI*440*t)|0.5*sin(2*PI*440*t):s=48000:d=2:c=5.1"])
            .args(["-c:a", "aac", "-b:a", "384k", "-y"])
            .arg(&surround)
            .status()
            .unwrap();
        assert!(status.success());
        let wide = waveform(&surround, 2.0, round).unwrap();
        let low = wide[50..PEAKS - 50].iter().copied().fold(1f32, f32::min);
        // Silence would be near 0; a mixed-down 5.1 here would cancel to nothing.
        assert!(low > 0.6, "5.1 {low}");

        // A request stopped before it started never starts FFmpeg.
        let fresh = dir.join("a2.m4a");
        std::fs::copy(&audio, &fresh).unwrap();
        media::end_round(round);
        assert!(waveform(&fresh, 2.0, round).is_err_and(|e| media::is_stopped(&e)));
        assert!(!fresh.with_extension("peaks").exists());

        // A decoder that hangs without output is stopped by a stop all the same. The decoder
        // itself is started here, on a pipe nobody ever writes to, so the watch over the
        // decoding is what has to end it, not the header check before it.
        let round = round + 1;
        let name = format!("replix-test-stall-{}", std::process::id());
        let pipe = crate::pipe::PipeServer::create(&name).unwrap();
        let stall = PathBuf::from(&pipe.path);
        let wanted = || media::Demand::new(round).wanted();
        let stopper = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(800));
            media::end_round(round);
        });
        let started = std::time::Instant::now();
        let stalled = decode_peaks(&stall, 600.0, 2, &wanted, &dir.join("stall.peaks"));
        let took = started.elapsed();
        assert!(stalled.is_err_and(|e| media::is_stopped(&e)), "a stop, not a failure");
        assert!(took >= std::time::Duration::from_millis(700), "the decoder ran until the stop: {took:?}");
        assert!(took < std::time::Duration::from_secs(5), "took {took:?}");
        stopper.join().unwrap();
        drop(pipe);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stream_copy_export_preserves_video_and_duration() {
        if ffmpeg::missing_for_test() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("replix-copy-export-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let clip = sample_clip(&dir);
        let out = dir.join("copied.mp4");
        export(&clip, &plain(3.0), &["Game".into()], crate::encoder::software(), &out, |_| {}, &|| false).unwrap();
        let info = ffmpeg::probe(&out).unwrap();
        assert_eq!((info.width, info.height), (320, 180));
        assert_eq!(info.video_codec.as_deref(), Some("h264"));
        assert!((info.duration - 3.0).abs() < 0.2, "duration {}", info.duration);
        assert_eq!(info.audio_channels.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
