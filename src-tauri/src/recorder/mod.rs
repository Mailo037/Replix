//! The replay buffer.
//!
//! FFmpeg captures the target continuously and cuts the stream into two-second
//! MPEG-TS segments with one audio stream per slot. Saving a clip joins the newest
//! segments without re-encoding; a session copies every segment from its start into a
//! file of its own as it goes (see `session`), so it survives a crash.

mod health;
mod mkv;
mod pipeline;
mod save;
mod session;

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, RecvTimeoutError, Sender};
use parking_lot::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::audio;
use crate::encoder::{self, Codec, Encoder};
use crate::ffmpeg;
use crate::i18n::tr;
use crate::library::{self, Kind, Meta};
use crate::settings::{CaptureSource, Settings};
use crate::sound::{self, Chime};
use crate::platform;
use health::Health;
use pipeline::{private_masks, segment_name, Pipeline, Segment, Session, Target, SEGMENT_SECONDS};
use save::{Footage, Placeholder, SaveJob};
use session::Live;

/// How often the library's picture of a running session is renewed while someone looks.
const PICTURE_EVERY: Duration = Duration::from_secs(30);
/// The same while the page shows the running session in its own view, to mark moments in.
const PICTURE_WATCHED: Duration = Duration::from_secs(5);

/// The page shows the running session in its own view.
static WATCHED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Says whether the page shows the running session in its own view, where a fresher
/// picture helps to find one's place.
pub fn watch_session(on: bool) {
    WATCHED.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Whether a file in the clips folder is a session still being recorded.
pub(crate) fn is_live_file(path: &std::path::Path) -> bool {
    session::is_live(path)
}

/// How often a running capture is looked after: its segments, the windows to keep out.
const TICK: Duration = Duration::from_millis(500);
/// The same while nothing records and Moki only looks for a game. A key press or a setting
/// still counts at once.
const IDLE_TICK: Duration = Duration::from_secs(1);

/// A locked screen or a sleeping graphics adapter can make every encoder test fail.
const ENCODER_RETRY: Duration = Duration::from_secs(60);
/// One full segment plus time for the encoder and drive to catch up.
const CLIP_WAIT: f64 = SEGMENT_SECONDS + 4.0;

type EncoderResult = (Vec<&'static Encoder>, bool);
type EncoderProbe = std::thread::JoinHandle<EncoderResult>;

/// Slow graphics tests never hold up a pause or a change of source.
fn finish_encoder_probe(probe: &mut Option<EncoderProbe>) -> Option<EncoderResult> {
    let probe = probe.take_if(|probe| probe.is_finished())?;
    Some(probe.join().unwrap_or_else(|_| {
        log::error!("encoder test thread failed");
        (Vec::new(), false)
    }))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum RecState {
    Starting,
    Off,
    Waiting,
    Recording,
    Error,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub state: RecState,
    pub target: Option<String>,
    pub session_since: Option<u64>,
    pub encoder: Option<String>,
    pub error: Option<String>,
    /// Clip length for what is being recorded; a game's own setting can differ from the general one.
    pub clip_seconds: Option<u32>,
}

/// Waiting means there is no target, not that the recorder cannot encode it.
fn idle_status(
    enabled: bool,
    has_encoder: bool,
    retry_error: Option<String>,
) -> (RecState, Option<String>) {
    if !enabled {
        (RecState::Off, None)
    } else if !has_encoder {
        (
            RecState::Error,
            Some(tr("No video encoder works on this PC.")),
        )
    } else if let Some(error) = retry_error {
        (RecState::Error, Some(error))
    } else {
        (RecState::Waiting, None)
    }
}

pub enum Command {
    SaveClip,
    ToggleSession,
    Screenshot,
    Marker,
    /// A marker set, named or taken away on the page while a session records.
    LiveMark(LiveMark),
    Apply(Box<Settings>),
}

/// A change the page makes to the markers of the session being recorded. Times are seconds
/// since the session was started, as `LiveMarks` gives them.
pub enum LiveMark {
    /// Marks the moment `ago` seconds before now: a moment is often noticed after it.
    Add { ago: f64, name: String, icon: String },
    /// Names the marker at `at` or changes its icon.
    Edit { at: f64, name: String, icon: String },
    Remove { at: f64 },
}

/// The markers of the session being recorded, for the page, which can add to them while it
/// runs. Times are seconds since the session was started.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveMarks {
    /// When the session was started, epoch milliseconds, as the status has it.
    pub since: u64,
    pub markers: Vec<library::Marker>,
}

/// The longest a page may reach back when marking a moment it noticed late, in seconds.
const LONGEST_AGO: f64 = 300.0;
/// How close, in seconds, a page's time has to be to a marker's to name it.
const SAME_MARKER: f64 = 0.01;

/// The interval requested at the key press. It stays put even if the encoder
/// falls behind or the clip length changes while the save waits.
struct ClipWindow {
    end: f64,
    seconds: u32,
}

impl ClipWindow {
    fn start(&self) -> f64 {
        self.end - f64::from(self.seconds)
    }

    fn segments<'a>(&self, done: &'a VecDeque<Segment>) -> impl Iterator<Item = &'a Segment> {
        let (start, end) = (self.start(), self.end);
        done.iter().filter(move |s| s.end > start && s.start < end && s.start < s.end)
    }

    /// Reserve the next index if nothing has closed yet, including between files.
    fn first<'a>(&self, done: &'a VecDeque<Segment>) -> (u64, Option<&'a Segment>) {
        let completed = self.segments(done).next();
        (completed.map_or_else(|| pipeline::next_segment(done), |s| s.index), completed)
    }
}

struct PendingClip {
    window: ClipWindow,
    pressed: u64,
    deadline: Instant,
    pin: Arc<u64>,
    placeholder: Placeholder,
}

pub struct Recorder {
    tx: Sender<Command>,
    pub status: Arc<Mutex<Status>>,
    pub encoders: Arc<Mutex<Vec<&'static Encoder>>>,
    /// The running session's markers; none while no session records.
    pub live_marks: Arc<Mutex<Option<LiveMarks>>>,
}

impl Recorder {
    pub fn start(app: AppHandle, settings: Settings) -> Self {
        let (tx, rx) = crossbeam_channel::unbounded();
        let status = Arc::new(Mutex::new(Status {
            state: RecState::Starting,
            target: None,
            session_since: None,
            encoder: None,
            error: None,
            clip_seconds: None,
        }));
        let encoders = Arc::new(Mutex::new(Vec::new()));
        let live_marks = Arc::new(Mutex::new(None));
        let excluded_exes = settings.excluded_exes();
        let worker = Worker {
            app,
            settings,
            excluded_exes,
            status: status.clone(),
            encoders: encoders.clone(),
            live_marks: live_marks.clone(),
            encoders_cached: false,
            encoder_probe: None,
            pipeline: None,
            retry_at: None,
            health: Health::default(),
        };
        std::thread::Builder::new().name("recorder".into()).spawn(move || worker.run(rx)).expect("thread");
        Self { tx, status, encoders, live_marks }
    }

    pub fn send(&self, command: Command) {
        let _ = self.tx.send(command);
    }
}

struct Worker {
    app: AppHandle,
    settings: Settings,
    /// Cached lower-case excluded executable names, rebuilt only when settings change.
    excluded_exes: Vec<String>,
    status: Arc<Mutex<Status>>,
    encoders: Arc<Mutex<Vec<&'static Encoder>>>,
    live_marks: Arc<Mutex<Option<LiveMarks>>>,
    /// The encoder list came from an earlier test and may be out of date.
    encoders_cached: bool,
    encoder_probe: Option<EncoderProbe>,
    pipeline: Option<Pipeline>,
    retry_at: Option<Instant>,
    health: Health,
}

impl Worker {
    fn run(mut self, rx: Receiver<Command>) {
        audio::init_thread();
        // Nothing records before FFmpeg is on the PC; on first start it is still downloading.
        crate::install::wait_ready();
        let (found, cached) = encoder::detect_cached(&self.encoder_cache());
        *self.encoders.lock() = found;
        self.encoders_cached = cached;
        if self.encoders.lock().is_empty() {
            self.retry_at = Some(Instant::now() + ENCODER_RETRY);
            self.set_status(RecState::Error, None, Some(tr("No video encoder works on this PC.")));
        }
        let buffer_root = self.buffer_root();
        let _ = std::fs::remove_dir_all(&buffer_root);
        session::clear_pictures(&previews_dir(&self.app));
        self.recover_sessions();
        loop {
            let tick = if self.pipeline.is_some() { TICK } else { IDLE_TICK };
            match rx.recv_timeout(tick) {
                Ok(command) => self.handle(command),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            // Tests can finish between commands; apply all settings already handed over
            // before a recovered encoder starts recording again.
            for command in rx.try_iter() {
                self.handle(command);
            }
            self.tick();
            // A session starts and ends in many ways (the key, a new target, a full drive);
            // the page's live view hears of each.
            self.publish_marks();
        }
        if let Some(mut p) = self.pipeline.take() {
            p.stop();
            Self::finish_saves(&self.app, &self.settings, &mut p);
        }
    }

    fn encoder_cache(&self) -> PathBuf {
        let dir = self.app.path().app_cache_dir().unwrap_or_else(|_| std::env::temp_dir());
        let _ = std::fs::create_dir_all(&dir);
        dir.join("encoders.json")
    }

    fn buffer_root(&self) -> PathBuf {
        self.app.path().app_local_data_dir().unwrap_or_else(|_| std::env::temp_dir()).join("buffer")
    }

    /// Sessions that broke off (a crash, a power cut, Moki quit in the middle) are still
    /// in the clips folder as they were recorded; each becomes a session in the library.
    /// They are listed before anything records, so a session started now is never taken
    /// for one, and saved one after another beside the recording.
    fn recover_sessions(&self) {
        let found = session::leftovers(&self.settings.clips_dir);
        if found.is_empty() {
            return;
        }
        let (app, settings) = (self.app.clone(), self.settings.clone());
        let encoder = self.encoder().unwrap_or_else(encoder::software);
        let work = move || {
            for left in found {
                log::info!("recovering the session in {}", left.file.display());
                // Its header is finished first; then the file knows how long it is.
                if let Err(e) = mkv::seal(&left.file) {
                    log::warn!("could not finish the header of {}: {e}", left.file.display());
                }
                let (origin, private) = left.journal.masks_from_start();
                let journal = left.journal;
                let measured = ffmpeg::probe(&left.file).map(|i| i.duration).ok().filter(|d| *d > 0.0);
                let seconds = measured.unwrap_or(left.ended.saturating_sub(journal.since) as f64 / 1000.0);
                let tracks = if journal.tracks.is_empty() { session::tracks_in(&left.file) } else { journal.tracks };
                let placeholder = Placeholder::announce(&app, Kind::Session, &journal.game, seconds, None);
                let job = SaveJob {
                    app: app.clone(),
                    footage: Footage::Live { file: left.file, _picture: None },
                    tracks,
                    kind: Kind::Session,
                    name: journal.game,
                    trim_to: None,
                    duration: seconds,
                    missing_end: false,
                    fps: if journal.fps > 0 { journal.fps } else { settings.fps },
                    clips_dir: settings.clips_dir.clone(),
                    limit_gb: settings.storage_limit_gb,
                    origin,
                    markers: journal.markers,
                    private,
                    encoder,
                    kbps: if journal.kbps > 0 { journal.kbps } else { settings.quality.video_kbps() },
                    format: journal.format,
                    recorded: Some(left.ended),
                    placeholder,
                };
                job.run();
            }
        };
        if let Err(e) = std::thread::Builder::new().name("recovery".into()).spawn(work) {
            log::error!("sessions left behind could not be recovered now: {e}");
        }
    }

    /// The chosen encoder, or the best one; one that keeps failing at start is passed over
    /// for the next that works, so a broken driver costs a few seconds, not the recording.
    ///
    /// The settings name the graphics card (or "auto") and the format apart: HEVC is
    /// recorded on the chosen card's HEVC encoder, else on the best one there is, and where
    /// none works the recording stays H.264.
    fn encoder(&self) -> Option<&'static Encoder> {
        let found = self.encoders.lock();
        let usable = |e: &&&'static Encoder| self.health.usable(e.id);
        let wanted = self.settings.encoder.as_str();
        let pick = |format: Codec| {
            let mut fitting = found.iter().filter(usable).filter(|e| e.format == format);
            if wanted == "auto" {
                return fitting.next().copied();
            }
            let all: Vec<_> = fitting.collect();
            all.iter().find(|e| e.base() == wanted || e.codec == wanted).or(all.first()).map(|e| **e)
        };
        let chosen = if self.settings.codec == Codec::H264 { None } else { pick(self.settings.codec) };
        chosen.or_else(|| pick(Codec::H264)).or(found.first().copied())
    }

    fn handle(&mut self, command: Command) {
        match command {
            Command::Apply(settings) => {
                let restart = match &self.pipeline {
                    Some(p) => settings.for_exe(p.target.exe()).capture_differs(&p.settings),
                    None => settings.capture_differs(&self.settings),
                };
                self.settings = *settings;
                self.excluded_exes = self.settings.excluded_exes();
                if restart {
                    if let Some(mut p) = self.pipeline.take() {
                        p.stop();
                        Self::finish_saves(&self.app, &self.settings, &mut p);
                    }
                    self.retry_at = None;
                } else if let Some(p) = self.pipeline.as_mut() {
                    // Clip length and the like apply to the running capture as they are.
                    p.settings = self.settings.for_exe(p.target.exe());
                }
            }
            Command::SaveClip => self.save_clip(),
            Command::ToggleSession => self.toggle_session(),
            Command::Screenshot => self.screenshot(),
            Command::Marker => self.add_marker(),
            Command::LiveMark(change) => self.change_live_mark(change),
        }
        self.publish_marks();
    }

    fn desired_target(&self) -> Option<Target> {
        if !self.settings.enabled {
            return None;
        }
        let current = self.pipeline.as_ref().map(|p| &p.target);
        match self.settings.source {
            CaptureSource::Screen => {
                // A display that was unplugged falls back to the main one.
                let index = self.settings.monitor;
                let index = if index == 0 || (index as usize) < platform::monitors().len() { index } else { 0 };
                Some(Target::Monitor { index })
            }
            CaptureSource::Game => {
                let ignored = |exe: &str| self.settings.profile(exe).is_some_and(|p| p.ignore) || self.settings.is_excluded(exe);
                if let Some(t @ Target::Window { hwnd, exe, .. }) = current {
                    if platform::is_window(*hwnd) && !ignored(exe) {
                        return Some(t.clone());
                    }
                }
                let w = platform::foreground()?;
                if self.settings.is_excluded(&w.exe) {
                    return None;
                }
                // A program with its own settings counts as a game, even one Moki would not spot.
                let wanted = match self.settings.profile(&w.exe) {
                    Some(p) => !p.ignore,
                    None => platform::looks_like_game(&w),
                };
                if !wanted {
                    return None;
                }
                Some(Target::Window { hwnd: w.hwnd, pid: w.pid, name: platform::game_name(&w), exe: w.exe })
            }
            CaptureSource::App => {
                let exe = self.settings.app_exe.as_ref()?.to_lowercase();
                if self.settings.is_excluded(&exe) {
                    return None;
                }
                if let Some(t @ Target::Window { hwnd, exe: e, .. }) = current {
                    if platform::is_window(*hwnd) && e.to_lowercase() == exe {
                        return Some(t.clone());
                    }
                }
                let w = platform::list_windows().into_iter().find(|w| w.exe.to_lowercase() == exe)?;
                Some(Target::Window { hwnd: w.hwnd, pid: w.pid, name: platform::app_name(&w.exe_path), exe: w.exe })
            }
        }
    }

    fn refresh_encoders(&mut self) {
        if let Some((found, cached)) = finish_encoder_probe(&mut self.encoder_probe) {
            let empty = found.is_empty();
            *self.encoders.lock() = found;
            self.encoders_cached = cached;
            self.retry_at = empty.then(|| Instant::now() + ENCODER_RETRY);
        }
        if self.settings.enabled && self.encoders.lock().is_empty()
            && self.encoder_probe.is_none() && self.retry_at.is_none_or(|t| Instant::now() >= t)
        {
            let cache = self.encoder_cache();
            self.encoder_probe = Some(std::thread::spawn(move || encoder::detect_cached(&cache)));
        }
    }

    fn tick(&mut self) {
        // Nothing can be recorded at all here, e.g. a Linux session without X11.
        if self.settings.enabled {
            if let Some(problem) = platform::capture_unavailable(matches!(self.settings.source, CaptureSource::Screen)) {
                if let Some(mut p) = self.pipeline.take() {
                    p.stop();
                    Self::finish_saves(&self.app, &self.settings, &mut p);
                }
                self.set_status(RecState::Error, None, Some(problem));
                return;
            }
        }
        self.refresh_encoders();
        if self.settings.enabled && self.encoder_probe.is_some() {
            self.set_status(RecState::Starting, None, None);
            return;
        }
        let desired = self.desired_target();
        let running = self.pipeline.as_ref().map(|p| p.target.clone());
        if desired != running {
            if let Some(mut p) = self.pipeline.take() {
                // A session in progress is saved rather than lost.
                p.stop();
                Self::finish_saves(&self.app, &self.settings, &mut p);
            }
            if let Some(target) = desired.clone() {
                if self.retry_at.is_none_or(|t| Instant::now() >= t) {
                    self.launch(target);
                }
            }
        }

        let excluded = &self.excluded_exes;
        let mut failed = None;
        if let Some(p) = self.pipeline.as_mut() {
            if !p.alive() {
                failed = Some(p.last_error());
            } else {
                p.refresh_segments();
                if p.stalled() {
                    log::warn!("no new pictures after {} segments; FFmpeg said: {}", p.segments.len(), p.last_error());
                    failed = Some(tr("The capture stopped delivering pictures."));
                }
            }
            if failed.is_none() {
                Self::finish_clips(&self.app, &self.settings, p, false);
                if !p.feed_session() {
                    // The session's file takes no more: a full or lost drive. What is in
                    // it is saved as it is, and the rest of the session stays in the
                    // buffer until it ends.
                    let rest = p.session.as_ref().map(|s| (s.since, s.stream_since, s.live.as_ref().map_or(s.first, Live::written)));
                    Self::finish_session(&self.app, &self.settings, p);
                    if let Some((since, stream_since, first)) = rest {
                        p.session = Some(Session { first, since, stream_since, live: None, pictured: None, pictures: 0 });
                        p.router.hold = true;
                    }
                }
                Self::picture_session(&self.app, p);
                p.trim(p.settings.buffer_seconds);
                p.watch_privacy(excluded);
                if p.last_poll.elapsed() > Duration::from_secs(2) {
                    for kind in p.router.poll(excluded) {
                        let title = match kind {
                            audio::TrackKind::Mic => tr("Microphone"),
                            audio::TrackKind::Desktop => tr("Desktop"),
                            _ => p.target.label(),
                        };
                        crate::toast(&self.app, &title, &tr("Audio capture failed. Retrying automatically."));
                    }
                    p.last_poll = Instant::now();
                }
                if p.started.elapsed() > health::HEALTHY {
                    self.health.ran_well(p.encoder.id);
                }
            }
        }
        if let Some(error) = failed {
            log::warn!("capture stopped: {error}");
            let mut early = false;
            if let Some(mut p) = self.pipeline.take() {
                let ran = p.started.elapsed();
                early = ran < health::EARLY;
                p.stop();
                Self::finish_saves(&self.app, &self.settings, &mut p);
                if self.health.failed(p.encoder.id, ran, p.target.exists()) {
                    log::warn!("{} keeps failing at start; trying another encoder", p.encoder.id);
                }
            }
            // The remembered encoder may no longer work, e.g. after a driver change Windows hid.
            // One that ran a while does work; testing them all again would only keep the
            // recording waiting.
            if early && self.encoders_cached {
                self.encoders_cached = false;
                let _ = std::fs::remove_file(self.encoder_cache());
                self.encoders.lock().clear();
            }
            self.retry_at = Some(Instant::now() + self.health.wait());
            let message = if error.is_empty() { tr("The capture stopped unexpectedly.") } else { error };
            self.set_status(RecState::Error, desired.map(|t| t.label()), Some(message));
            return;
        }

        match &self.pipeline {
            Some(p) => {
                let since = p.session.as_ref().map(|s| s.since);
                let label = p.target.label();
                self.set_status_full(RecState::Recording, Some(label), since, None);
            }
            None => {
                let current = self.status.lock().clone();
                let retry_error = self
                    .retry_at
                    .filter(|t| Instant::now() < *t)
                    .and(current.error);
                let (state, error) =
                    idle_status(self.settings.enabled, self.encoder().is_some(), retry_error);
                let target = if state == RecState::Error {
                    current.target
                } else {
                    None
                };
                self.set_status(state, target, error);
            }
        }
    }

    fn launch(&mut self, target: Target) {
        let Some(encoder) = self.encoder() else { return };
        let dir = self.buffer_root().join(audio::now_ms().to_string());
        let settings = self.settings.for_exe(target.exe());
        match Pipeline::start(dir, target.clone(), &settings, encoder) {
            Ok(p) => {
                self.pipeline = Some(p);
                self.retry_at = None;
            }
            Err(e) => {
                log::error!("capture failed to start: {e:#}");
                self.health.failed(encoder.id, Duration::ZERO, target.exists());
                self.retry_at = Some(Instant::now() + self.health.wait());
                self.set_status(RecState::Error, Some(target.label()), Some(format!("{e:#}")));
            }
        }
    }

    fn set_status(&self, state: RecState, target: Option<String>, error: Option<String>) {
        self.set_status_full(state, target, None, error);
    }

    fn set_status_full(&self, state: RecState, target: Option<String>, session_since: Option<u64>, error: Option<String>) {
        let encoder = self.pipeline.as_ref().map(|p| p.encoder).or_else(|| self.encoder()).map(|e| e.label.to_string());
        let clip_seconds = self.pipeline.as_ref().map(|p| p.settings.buffer_seconds);
        let next = Status { state, target, session_since, encoder, error, clip_seconds };
        let mut current = self.status.lock();
        if *current != next {
            *current = next.clone();
            drop(current);
            let _ = self.app.emit("status", next);
        }
    }

    fn save_clip(&mut self) {
        let Some(p) = self.pipeline.as_mut() else {
            // Someone wants to clip now, so a capture waiting to be tried again is tried now.
            self.retry_at = None;
            crate::toast(&self.app, &tr("Nothing to save"), &tr("Moki is not recording right now."));
            sound::play(&self.app, Chime::Refused);
            return;
        };
        // The last second or so before the key press is still in the encoder, and the segment
        // holding it is not complete yet. The clip waits for it rather than ending early.
        // Stream time starts a little after launch, so this end lands just after the press.
        let window = ClipWindow { end: p.now(), seconds: p.settings.buffer_seconds };
        let pressed = audio::now_ms();
        p.refresh_segments();
        // Pin even the first segment before FFmpeg has opened it. Only a finished,
        // unmasked segment can supply a preview.
        let (first, completed) = window.first(&p.segments);
        let preview = completed
            .filter(|s| !p.private_near(s.start, s.end.max(window.end)))
            .map(|s| p.dir.0.join(segment_name(s.index)));
        let placeholder = Placeholder::announce(&self.app, Kind::Clip, &p.target.label(), f64::from(window.seconds), preview);
        let pending = PendingClip {
            window,
            pressed,
            deadline: Instant::now() + Duration::from_secs_f64(CLIP_WAIT),
            pin: p.pin(first),
            placeholder,
        };
        p.pending.push(pending);
        crate::toast(&self.app, &tr("Saving clip…"), &p.target.label());
        sound::play(&self.app, Chime::Done);
    }

    /// Saves the clips whose end has been written, or all of them once the capture stopped.
    fn finish_clips(app: &AppHandle, settings: &Settings, p: &mut Pipeline, all: bool) {
        if p.pending.is_empty() {
            return;
        }
        let written = p.segments.back().map_or(0.0, |s| s.end);
        let now = Instant::now();
        let stream_now = p.now();
        let (ready, waiting) = std::mem::take(&mut p.pending)
            .into_iter()
            .partition::<Vec<_>, _>(|c| all || written >= c.window.end || now >= c.deadline);
        p.pending = waiting;
        for clip in ready {
            // Without the segment holding the press, the clip ends with what was written.
            let start = clip.window.start();
            let mut picked = clip.window.segments(&p.segments).filter(|s| s.index >= *clip.pin);
            let Some(first) = picked.next() else {
                let (title, detail) = if p.segments.is_empty() && stream_now < CLIP_WAIT {
                    save::nothing_yet()
                } else {
                    log::warn!("no video in requested interval {start:.2}..{:.2}, written through {written:.2}", clip.window.end);
                    (tr("Nothing to save"), tr("The capture stopped delivering pictures."))
                };
                crate::toast(app, &title, &detail);
                sound::play(app, Chime::Refused);
                clip.placeholder.finish(None);
                continue;
            };
            let mut until = first.end;
            let mut segments = vec![first.index];
            for segment in picked {
                until = segment.end;
                segments.push(segment.index);
            }
            let end = clip.window.end.min(until);
            let skip = (start - first.start).max(0.0);
            let length = end - first.start - skip;
            let trim = skip > 0.1 || until - end > 0.1;
            let origin = first.start;
            let job = SaveJob {
                app: app.clone(),
                footage: Footage::Buffer { dir: p.dir.clone(), segments, _pin: clip.pin },
                tracks: p.router.tracks_between(clip.pressed.saturating_sub((u64::from(clip.window.seconds) + 2) * 1000), clip.pressed),
                kind: Kind::Clip,
                name: p.target.label(),
                trim_to: trim.then_some((skip, length)),
                duration: until - origin,
                missing_end: clip.window.end - end > SEGMENT_SECONDS,
                fps: p.settings.fps,
                clips_dir: settings.clips_dir.clone(),
                limit_gb: settings.storage_limit_gb,
                origin,
                markers: p.markers.iter().filter(|m| m.at >= origin && m.at <= until).cloned().collect(),
                private: private_masks(&p.private, origin, until, stream_now),
                encoder: p.encoder,
                kbps: p.kbps,
                format: p.encoder.format,
                recorded: None,
                placeholder: clip.placeholder,
            };
            job.start();
        }
    }

    /// Saves what a capture that just stopped still owes.
    fn finish_saves(app: &AppHandle, settings: &Settings, p: &mut Pipeline) {
        p.refresh_segments();
        Self::finish_clips(app, settings, p, true);
        Self::finish_session(app, settings, p);
    }

    fn toggle_session(&mut self) {
        let Some(p) = self.pipeline.as_mut() else {
            crate::toast(&self.app, &tr("Can't start a session"), &tr("Moki is not recording right now."));
            sound::play(&self.app, Chime::Refused);
            return;
        };
        sound::play(&self.app, Chime::Done);
        p.refresh_segments();
        if p.session.is_some() {
            Self::finish_session(&self.app, &self.settings, p);
        } else {
            let first = pipeline::next_segment(&p.segments);
            // Written straight into the clips folder while it runs. If that cannot start,
            // the session is kept in the buffer and saved when it ends.
            let file = library::new_path(&self.settings.clips_dir, &p.target.label(), session::LIVE_EXT, Some("Session"));
            let live = Live::start(p.dir.clone(), file, first)
                .inspect_err(|e| log::warn!("the session is kept in the buffer; its own file could not be started: {e:#}"))
                .ok();
            p.session = Some(Session { first, since: audio::now_ms(), stream_since: p.now(), live, pictured: None, pictures: 0 });
            p.router.hold = true;
            p.feed_session();
            crate::toast(&self.app, &tr("Session started"), &tr("Press the session key again to stop."));
        }
    }

    /// A picture of the running session for its tile in the library, renewed now and then,
    /// and only while someone has Moki in front of them.
    fn picture_session(app: &AppHandle, p: &mut Pipeline) {
        if !(crate::page_visible() && crate::app_focused()) {
            return;
        }
        let Some(session) = p.session.as_ref() else { return };
        let every = if WATCHED.load(std::sync::atomic::Ordering::Relaxed) { PICTURE_WATCHED } else { PICTURE_EVERY };
        if session.pictured.is_some_and(|at| at.elapsed() < every) {
            return;
        }
        let (since, first, n) = (session.since, session.first, session.pictures);
        let Some(segment) = p.segments.back().filter(|s| s.index >= first).cloned() else { return };
        // Never from a stretch that may show a program kept out of recordings.
        let private = p.private_near(segment.start, segment.end);
        if let Some(session) = p.session.as_mut() {
            session.pictured = Some(Instant::now());
            session.pictures += u32::from(!private);
        }
        if private {
            return;
        }
        let (dir, pin) = (p.dir.clone(), p.pin(segment.index));
        let previews = previews_dir(app);
        let app = app.clone();
        std::thread::spawn(move || {
            let out = previews.join(session::picture_name(since, n));
            let go = || crate::page_visible();
            if library::make_thumb(&dir.0.join(segment_name(*pin)), Kind::Clip, 0.0, &out, &go).is_ok() {
                let _ = app.emit("session-picture", (since, out.to_string_lossy().into_owned()));
                // The page has moved on to this one.
                if let Some(before) = n.checked_sub(1) {
                    let _ = std::fs::remove_file(previews.join(session::picture_name(since, before)));
                }
            }
        });
    }

    fn finish_session(app: &AppHandle, settings: &Settings, p: &mut Pipeline) {
        let Some(Session { first, since, live, pictures, .. }) = p.session.take() else { return };
        p.router.hold = false;
        let previews = previews_dir(app);
        for n in pictures.saturating_sub(2)..pictures {
            let _ = std::fs::remove_file(previews.join(session::picture_name(since, n)));
        }
        if let Some(live) = live {
            Self::finish_live(app, settings, p, since, live);
            return;
        }
        let stream_now = p.now();
        let segments: Vec<Segment> = p.segments.iter().filter(|s| s.index >= first).cloned().collect();
        let duration = segments.iter().map(Segment::duration).sum();
        let (Some(head), Some(tail)) = (segments.first(), segments.last()) else {
            crate::toast(app, &tr("Nothing to save yet"), &tr("The session has no completed recording segments."));
            return;
        };
        let (origin, until, first) = (head.start, tail.end, head.index);
        let tracks = p.router.tracks_between(since, audio::now_ms());
        let name = p.target.label();
        let private = private_masks(&p.private, origin, until, stream_now);
        let preview = private.is_empty().then(|| p.dir.0.join(segment_name(first)));
        let placeholder = Placeholder::announce(app, Kind::Session, &name, duration, preview);
        let job = SaveJob {
            app: app.clone(),
            footage: Footage::Buffer { dir: p.dir.clone(), segments: segments.iter().map(|s| s.index).collect(), _pin: p.pin(first) },
            tracks,
            kind: Kind::Session,
            name,
            trim_to: None,
            duration,
            missing_end: false,
            fps: p.settings.fps,
            clips_dir: settings.clips_dir.clone(),
            limit_gb: settings.storage_limit_gb,
            origin,
            markers: p.markers.iter().filter(|m| m.at >= origin && m.at <= until + SEGMENT_SECONDS).cloned().collect(),
            private,
            encoder: p.encoder,
            kbps: p.kbps,
            format: p.encoder.format,
            recorded: None,
            placeholder,
        };
        crate::toast(app, &tr("Saving session…"), &job.name);
        job.start();
    }

    /// Ends a session that wrote its own file: the last segments go in, the file is closed,
    /// and it becomes an MP4 in the library.
    fn finish_live(app: &AppHandle, settings: &Settings, p: &mut Pipeline, since: u64, mut live: Live) {
        let stream_now = p.now();
        if !live.failed() {
            live.feed(&p.segments);
        }
        // What is handed over but not yet written stays in the buffer until it is.
        let waiting = p.pin(live.written());
        let Some((origin, until)) = live.span() else {
            crate::toast(app, &tr("Nothing to save yet"), &tr("The session has no completed recording segments."));
            let file = live.file.clone();
            live.finish(move |_| {
                drop(waiting);
                session::discard(&file);
            });
            return;
        };
        let name = p.target.label();
        let private = private_masks(&p.private, origin, until, stream_now);
        // The library's picture of the save comes from the buffer, never from a stretch
        // that may show a program kept out of recordings.
        let picture = live.newest.filter(|_| private.is_empty()).map(|index| (p.dir.clone(), p.pin(index)));
        let preview = picture.as_ref().map(|(dir, pin)| dir.0.join(segment_name(**pin)));
        let placeholder = Placeholder::announce(app, Kind::Session, &name, live.seconds(), preview);
        let job = SaveJob {
            app: app.clone(),
            footage: Footage::Live { file: live.file.clone(), _picture: picture },
            tracks: p.router.tracks_between(since, audio::now_ms()),
            kind: Kind::Session,
            name,
            trim_to: None,
            duration: live.seconds(),
            missing_end: false,
            fps: p.settings.fps,
            clips_dir: settings.clips_dir.clone(),
            limit_gb: settings.storage_limit_gb,
            origin,
            markers: p.markers.iter().filter(|m| m.at >= origin && m.at <= until + SEGMENT_SECONDS).cloned().collect(),
            private,
            encoder: p.encoder,
            kbps: p.kbps,
            format: p.encoder.format,
            recorded: None,
            placeholder,
        };
        crate::toast(app, &tr("Saving session…"), &job.name);
        live.finish(move |_| {
            drop(waiting);
            job.run();
        });
    }

    /// Marks this moment; the editor shows it on the timeline of every clip or session that
    /// covers it.
    fn add_marker(&mut self) {
        let Some(p) = self.pipeline.as_mut() else {
            crate::toast(&self.app, &tr("Can't set a marker"), &tr("Moki is not recording right now."));
            sound::play(&self.app, Chime::Refused);
            return;
        };
        let now = p.now();
        p.markers.push(library::Marker::at(now));
        let detail = match &p.session {
            Some(s) => save::into_session(audio::now_ms().saturating_sub(s.since) as f64 / 1000.0),
            None => p.target.label(),
        };
        crate::toast(&self.app, &tr("Marker set"), &detail);
        sound::play(&self.app, Chime::Done);
    }

    /// Changes the running session's markers as the page asks. Nothing happens without a
    /// session: the page only offers this while one records.
    fn change_live_mark(&mut self, change: LiveMark) {
        let Some(p) = self.pipeline.as_mut() else { return };
        let Some(start) = p.session.as_ref().map(|s| s.stream_since) else { return };
        let now = p.now();
        change_marks(&mut p.markers, start, now, change);
    }

    /// Tells the page the running session's markers, when they changed or the session
    /// started or ended.
    fn publish_marks(&self) {
        let marks = self.pipeline.as_ref().and_then(|p| {
            let s = p.session.as_ref()?;
            Some(LiveMarks { since: s.since, markers: session_marks(&p.markers, s.stream_since) })
        });
        let mut shown = self.live_marks.lock();
        if *shown != marks {
            shown.clone_from(&marks);
            drop(shown);
            let _ = self.app.emit("session-marks", marks);
        }
    }

    fn screenshot(&self) {
        let target = self.pipeline.as_ref().map(|p| p.target.clone()).or_else(|| {
            let w = platform::foreground()?;
            (!self.settings.is_excluded(&w.exe)).then(|| Target::Window { hwnd: w.hwnd, pid: w.pid, name: platform::game_name(&w), exe: w.exe })
        });
        let Some(target) = target else { return };
        // On a picture of the whole screen, windows of programs kept out of recordings are black.
        let hide: String = match target.screen() {
            Some(index) => {
                platform::excluded_areas(index, &self.settings.excluded_exes(), &mut platform::WindowMemo::default()).iter().map(|(_, a)| format!(",{}", save::black_box(a))).collect()
            }
            None => String::new(),
        };
        let app = self.app.clone();
        let clips_dir = self.settings.clips_dir.clone();
        let cursor = self.settings.capture_cursor;
        std::thread::spawn(move || {
            let name = target.label();
            let path = library::new_path(&clips_dir, &name, "png", None);
            let capture = target.capture(30, cursor, &format!("{}{hide}", platform::DOWNLOAD));
            let mut args: Vec<String> = capture.input;
            if let Some(filter) = capture.filter {
                args.extend(["-filter:v".into(), filter]);
            }
            args.extend([
                "-frames:v".into(),
                "1".into(),
                "-update".into(),
                "1".into(),
                "-y".into(),
                ffmpeg::path_arg(&path),
            ]);
            match ffmpeg::run_with_timeout(&args, Duration::from_secs(10)) {
                Ok(()) => {
                    let info = ffmpeg::probe(&path).unwrap_or_default();
                    let meta = Meta {
                        kind: Kind::Screenshot,
                        title: "Screenshot".into(),
                        game: name.clone(),
                        created: audio::now_ms(),
                        width: info.width,
                        height: info.height,
                        ..Default::default()
                    };
                    let _ = library::write_meta(&path, &meta);
                    let _ = app.emit("library-changed", ());
                    crate::toast(&app, &tr("Screenshot saved"), &name);
                    sound::play(&app, Chime::Done);
                }
                Err(e) => {
                    log::warn!("screenshot failed: {e}");
                    crate::toast(&app, &tr("Screenshot failed"), &tr("The picture could not be taken."));
                    sound::play(&app, Chime::Refused);
                }
            }
        });
    }
}

/// A small picture of what a display shows right now, so the menu can tell displays apart:
/// a JPEG data URL, or `None` where none could be taken (the menu then shows its outline).
/// Windows of programs kept out of recordings are black, as on a screenshot.
pub fn display_picture(app: &AppHandle, index: u32, excluded: &[String]) -> Option<String> {
    use base64::Engine;
    let hide: String = platform::excluded_areas(index, excluded, &mut platform::WindowMemo::default())
        .iter()
        .map(|(_, a)| format!(",{}", save::black_box(a)))
        .collect();
    let dir = previews_dir(app);
    std::fs::create_dir_all(&dir).ok()?;
    let path = dir.join(format!("display-{index}-{}.jpg", audio::now_ms()));
    // About twice the size the menu shows it at, so it stays sharp on screens with scaling.
    let capture = platform::capture(platform::Grab::Monitor(index), 30, false, &format!("{}{hide},scale=320:-2", platform::DOWNLOAD));
    let mut args = capture.input;
    if let Some(filter) = capture.filter {
        args.extend(["-filter:v".into(), filter]);
    }
    args.extend(["-frames:v", "1", "-q:v", "5", "-update", "1", "-y"].map(String::from));
    args.push(ffmpeg::path_arg(&path));
    let taken = ffmpeg::run_with_timeout(&args, Duration::from_secs(5));
    let bytes = std::fs::read(&path);
    let _ = std::fs::remove_file(&path);
    if let Err(e) = taken {
        log::info!("no picture of display {index}: {e:#}");
        return None;
    }
    Some(format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes.ok()?)))
}

/// Where pictures of saves in progress and of a running session are made.
fn previews_dir(app: &AppHandle) -> PathBuf {
    app.path().app_cache_dir().unwrap_or_else(|_| std::env::temp_dir()).join("previews")
}

/// The markers from a session's start on, in seconds since `start` (stream time).
fn session_marks(markers: &[library::Marker], start: f64) -> Vec<library::Marker> {
    markers.iter().filter(|m| m.at >= start).map(|m| library::Marker { at: m.at - start, ..m.clone() }).collect()
}

/// Applies a page's change to the markers (in stream time) of the session that started at
/// `start`; `now` is the stream time now. A new marker lands within the session and never
/// on top of one already there, which it names instead.
fn change_marks(markers: &mut Vec<library::Marker>, start: f64, now: f64, change: LiveMark) {
    let find = |markers: &[library::Marker], at: f64| markers.iter().position(|m| (m.at - (start + at)).abs() < SAME_MARKER);
    match change {
        LiveMark::Add { ago, name, icon } => {
            let at = (now - ago.clamp(0.0, LONGEST_AGO)).max(start);
            let mut mark = library::Marker { at, name, icon };
            library::tidy_marker(&mut mark);
            match markers.iter_mut().find(|m| (m.at - at).abs() < library::MARKER_GAP) {
                Some(near) if !mark.name.is_empty() || !mark.icon.is_empty() => {
                    near.name = mark.name;
                    near.icon = mark.icon;
                }
                Some(_) => {}
                None => {
                    markers.push(mark);
                    markers.sort_by(|a, b| a.at.total_cmp(&b.at));
                }
            }
        }
        LiveMark::Edit { at, name, icon } => {
            if let Some(i) = find(markers, at) {
                let m = &mut markers[i];
                m.name = name;
                m.icon = icon;
                library::tidy_marker(m);
            }
        }
        LiveMark::Remove { at } => {
            if let Some(i) = find(markers, at) {
                markers.remove(i);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_save_before_the_first_file_opens_waits_for_that_file() {
        let clip = ClipWindow { end: 0.8, seconds: 30 };
        let mut done = VecDeque::new();
        let (pin, preview) = clip.first(&done);
        assert_eq!(pin, 0);
        assert!(preview.is_none());
        done.push_back(Segment { index: 0, start: 0.0, end: 2.0 });
        assert_eq!(clip.segments(&done).next().unwrap().index, pin);
    }

    #[test]
    fn successive_saves_keep_their_own_intervals_across_a_segment_boundary() {
        let mut done: VecDeque<_> = (0..5)
            .map(|index| Segment { index, start: index as f64 * 2.0, end: index as f64 * 2.0 + 2.0 })
            .collect();
        let first = ClipWindow { end: 10.0, seconds: 6 };
        let second = ClipWindow { end: 12.0, seconds: 4 };
        assert_eq!(first.first(&done).0, 2);
        assert_eq!(second.first(&done).0, 4);
        done.push_back(Segment { index: 5, start: 10.0, end: 12.0 });
        let indices = |c: &ClipWindow| c.segments(&done).map(|s| s.index).collect::<Vec<_>>();
        assert_eq!(indices(&first), [2, 3, 4]);
        assert_eq!(indices(&second), [4, 5]);
    }

    #[test]
    fn a_stalled_capture_never_substitutes_an_older_interval() {
        let mut done = VecDeque::from([Segment { index: 109, start: 218.0, end: 220.0 }]);
        let clip = ClipWindow { end: 250.0, seconds: 30 };
        assert_eq!(clip.first(&done).0, 110);
        assert!(clip.segments(&done).next().is_none());
        done.push_back(Segment { index: 110, start: 220.0, end: 222.0 });
        assert_eq!(clip.segments(&done).count(), 1);
        assert_eq!(clip.first(&done).0, 110);
    }

    /// The page marks a moment late, names it, and takes one away; times on the page count
    /// from the session's start, in the recorder from the stream's.
    #[test]
    fn the_page_changes_a_running_sessions_markers() {
        let start = 100.0;
        let mut markers = vec![library::Marker::at(40.0), library::Marker::at(130.0)];
        let add = |ago: f64, name: &str| LiveMark::Add { ago, name: name.into(), icon: String::new() };
        change_marks(&mut markers, start, 160.0, add(10.0, "  Ace   round "));
        assert_eq!(session_marks(&markers, start).iter().map(|m| (m.at, m.name.as_str())).collect::<Vec<_>>(), [(30.0, ""), (50.0, "Ace round")]);
        // Reaching back past the start lands on it; marking where one is names that one.
        change_marks(&mut markers, start, 160.0, add(500.0, ""));
        assert_eq!(session_marks(&markers, start)[0].at, 0.0);
        change_marks(&mut markers, start, 160.0, add(10.1, "Clutch"));
        assert_eq!(session_marks(&markers, start).len(), 3);
        assert_eq!(session_marks(&markers, start)[2].name, "Clutch");
        change_marks(&mut markers, start, 160.0, LiveMark::Edit { at: 30.0, name: "Wipe".into(), icon: "skull".into() });
        assert_eq!(session_marks(&markers, start)[1], library::Marker { at: 30.0, name: "Wipe".into(), icon: "skull".into() });
        change_marks(&mut markers, start, 160.0, LiveMark::Remove { at: 0.0 });
        assert_eq!(session_marks(&markers, start).iter().map(|m| m.at).collect::<Vec<_>>(), [30.0, 50.0]);
        assert_eq!(markers[0].at, 40.0, "a marker from before the session stays for the clips that hold it");
    }

    #[test]
    fn an_unfinished_encoder_probe_leaves_the_recorder_free() {
        let (done, wait) = std::sync::mpsc::channel();
        let mut probe = Some(std::thread::spawn(move || {
            wait.recv().unwrap();
            (vec![encoder::software()], false)
        }));
        let result = finish_encoder_probe(&mut probe);
        // Release the test thread even if a later assertion fails.
        done.send(()).unwrap();
        assert!(result.is_none());
        assert!(probe.is_some(), "a running test stays available for the next tick");
        probe.take().unwrap().join().unwrap();
    }

    #[test]
    fn a_finished_encoder_probe_is_collected_once() {
        let mut probe = Some(std::thread::spawn(|| (vec![encoder::software()], false)));
        let deadline = Instant::now() + Duration::from_secs(2);
        while !probe.as_ref().unwrap().is_finished() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(1));
        }
        let (found, cached) = finish_encoder_probe(&mut probe).expect("test completed");
        assert_eq!(found, vec![encoder::software()]);
        assert!(!cached);
        assert!(probe.is_none());
        assert!(finish_encoder_probe(&mut probe).is_none());
    }

    #[test]
    fn missing_encoders_are_never_reported_as_waiting_for_a_target() {
        for retry_error in [None, Some("capture failed".to_string())] {
            let (state, error) = idle_status(true, false, retry_error);
            assert_eq!(state, RecState::Error);
            assert!(error.is_some_and(|e| !e.is_empty()));
        }
    }

    #[test]
    fn pausing_clears_encoder_and_capture_errors() {
        for has_encoder in [false, true] {
            assert_eq!(
                idle_status(false, has_encoder, Some("capture failed".into())),
                (RecState::Off, None)
            );
        }
    }

    #[test]
    fn capture_errors_stay_visible_until_the_next_attempt() {
        let error = "capture failed".to_string();
        assert_eq!(
            idle_status(true, true, Some(error.clone())),
            (RecState::Error, Some(error))
        );
    }

    #[test]
    fn working_encoders_without_a_target_wait_normally() {
        assert_eq!(idle_status(true, true, None), (RecState::Waiting, None));
    }
}
