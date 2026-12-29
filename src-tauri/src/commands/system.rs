//! Recording controls, devices and what Moki knows about the PC.

use std::sync::atomic::Ordering;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::encoder::Codec;
use crate::recorder::{Command, LiveMark, LiveMarks, Status};
use crate::{audio, install, media, own_thread, platform, AppState, FOCUSED};

#[tauri::command]
pub fn ffmpeg_setup() -> install::Setup {
    install::state()
}

#[tauri::command]
pub fn retry_ffmpeg(app: AppHandle) {
    install::start(&app);
}

#[tauri::command]
pub fn get_status(state: State<AppState>) -> Status {
    state.recorder.status.lock().clone()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EncoderOption {
    id: String,
    label: String,
}

/// The graphics cards (and the processor) that can record, as H.264 encoders; the format
/// is chosen apart from them (`get_codecs`).
#[tauri::command]
pub fn get_encoders(state: State<AppState>) -> Vec<EncoderOption> {
    state
        .recorder
        .encoders
        .lock()
        .iter()
        .filter(|e| e.format == Codec::H264)
        .map(|e| EncoderOption { id: e.id.into(), label: e.label.into() })
        .collect()
}

/// The formats recordings can be written in on this PC: H.264 always, HEVC where a
/// graphics card encodes it. The page offers HEVC only if it can also play it.
#[tauri::command]
pub fn get_codecs(state: State<AppState>) -> Vec<Codec> {
    let found = state.recorder.encoders.lock();
    let mut codecs = vec![Codec::H264];
    if found.iter().any(|e| e.format == Codec::Hevc) {
        codecs.push(Codec::Hevc);
    }
    codecs
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppWindow {
    exe: String,
    /// The full path, for the program's icon.
    path: String,
    name: String,
    title: String,
}

/// Reads every program's version resource for its name, so it stays off the main thread.
#[tauri::command]
pub async fn list_apps() -> Vec<AppWindow> {
    tauri::async_runtime::spawn_blocking(|| {
        let mut seen = std::collections::HashSet::new();
        platform::list_windows()
            .into_iter()
            .filter(|w| seen.insert(w.exe.to_lowercase()))
            .map(|w| AppWindow { name: platform::app_name(&w.exe_path), exe: w.exe, path: w.exe_path, title: w.title })
            .collect()
    })
    .await
    .unwrap_or_default()
}

#[tauri::command]
pub fn list_monitors() -> Vec<platform::MonitorInfo> {
    platform::monitors()
}

/// A small picture of what a display shows now, for the menu that picks one.
#[tauri::command]
pub async fn monitor_preview(app: AppHandle, index: u32) -> Option<String> {
    let excluded = app.state::<AppState>().settings.lock().excluded_exes();
    own_thread(move || Ok(crate::recorder::display_picture(&app, index, &excluded))).await.ok().flatten()
}

#[tauri::command]
pub fn report_focus(focused: bool) {
    FOCUSED.store(focused, Ordering::Relaxed);
    media::wake();
}

/// Whether the page is in the middle of something and its window has to stay when hidden.
#[tauri::command]
pub fn keep_page(keep: bool) {
    crate::shell::keep_page(keep);
}

#[tauri::command]
pub fn save_clip_now(state: State<AppState>) {
    state.recorder.send(Command::SaveClip);
}

#[tauri::command]
pub fn take_screenshot(state: State<AppState>) {
    state.recorder.send(Command::Screenshot);
}

/// The toast page shows the window once the note is ready and hides it before clearing it.
#[tauri::command]
pub fn set_toast_visible(window: tauri::WebviewWindow, visible: bool) -> tauri::Result<()> {
    if window.label() == "toast" {
        if visible {
            platform::show_passive(&window);
        } else {
            platform::hide_passive(&window)?;
            crate::shell::toast_put_away(window.app_handle());
        }
    }
    Ok(())
}

/// The toast page listens for notes now; the one it was made for is sent to it.
#[tauri::command]
pub fn toast_loaded(app: AppHandle) {
    crate::shell::toast_loaded(&app);
}

/// Shows a sample in the chosen corner, without the note inside the app.
#[tauri::command]
pub fn preview_toast(app: AppHandle) {
    crate::shell::corner_toast(&app, &crate::i18n::tr("Notifications show up here"), &crate::i18n::tr("Hover to keep one on screen"));
}

/// Plays the sound a saved clip makes, as the settings turn it on.
#[tauri::command]
pub fn preview_sound(app: AppHandle) {
    crate::sound::play(&app, crate::sound::Chime::Done);
}

#[tauri::command]
pub fn toggle_session(state: State<AppState>) {
    state.recorder.send(Command::ToggleSession);
}

#[derive(Clone, Serialize)]
pub struct AppIcon {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

/// A program's icon, for the editor's track heads; cached per executable path.
#[tauri::command]
pub async fn app_icon(path: String) -> Option<AppIcon> {
    static CACHE: std::sync::OnceLock<parking_lot::Mutex<std::collections::HashMap<String, Option<AppIcon>>>> =
        std::sync::OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    if let Some(cached) = cache.lock().get(&path) {
        return cached.clone();
    }
    let key = path.clone();
    let icon = tauri::async_runtime::spawn_blocking(move || {
        platform::icon_rgba(&path, 48).map(|(width, height, rgba)| AppIcon { width, height, rgba })
    })
    .await
    .ok()
    .flatten();
    cache.lock().insert(key, icon.clone());
    icon
}

#[tauri::command]
pub async fn list_mics() -> Vec<audio::InputDevice> {
    own_thread(|| Ok(audio::input_devices())).await.unwrap_or_default()
}

/// Streams the microphone's level as "mic-level" events until `stop_mic_test`.
#[tauri::command]
pub fn start_mic_test(app: AppHandle, state: State<AppState>, device: Option<String>) {
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    if let Some(old) = state.mic_test.lock().replace(stop.clone()) {
        old.store(true, Ordering::Relaxed);
    }
    audio::meter(device, stop, move |level| {
        let _ = app.emit("mic-level", level);
    });
}

#[tauri::command]
pub fn stop_mic_test(state: State<AppState>) {
    if let Some(stop) = state.mic_test.lock().take() {
        stop.store(true, Ordering::Relaxed);
    }
}

#[tauri::command]
pub fn add_marker(state: State<AppState>) {
    state.recorder.send(Command::Marker);
}

/// The markers of the session being recorded; none while no session records. Changes come
/// as "session-marks" events.
#[tauri::command]
pub fn session_marks(state: State<AppState>) -> Option<LiveMarks> {
    state.recorder.live_marks.lock().clone()
}

/// Marks the moment `ago` seconds before now in the running session, with a name and icon.
#[tauri::command]
pub fn mark_session(state: State<AppState>, ago: f64, name: String, icon: String) {
    state.recorder.send(Command::LiveMark(LiveMark::Add { ago, name, icon }));
}

/// Names a marker of the running session, or changes its icon; `at` as "session-marks" gives it.
#[tauri::command]
pub fn edit_session_marker(state: State<AppState>, at: f64, name: String, icon: String) {
    state.recorder.send(Command::LiveMark(LiveMark::Edit { at, name, icon }));
}

#[tauri::command]
pub fn remove_session_marker(state: State<AppState>, at: f64) {
    state.recorder.send(Command::LiveMark(LiveMark::Remove { at }));
}

/// The page shows the running session in its own view, or no longer does.
#[tauri::command]
pub fn watch_session(on: bool) {
    crate::recorder::watch_session(on);
}

/// The language the page should use: the chosen one, or the one the system is set to.
#[tauri::command]
pub fn ui_language() -> &'static str {
    crate::i18n::current()
}
