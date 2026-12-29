//! Moki's windows and tray: the corner toast, the main window coming and going, and
//! what work may run while it is away.
//!
//! A window costs a browser engine: more memory than the rest of Moki together. So each is
//! made when it is first needed and goes again once it has not been needed for a while.
//! Started at login, Moki has no window at all until it has something to show.

use std::sync::atomic::Ordering;
use std::time::Duration;

use serde::Serialize;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, WebviewUrl, WebviewWindowBuilder, Wry};

use crate::i18n::tr;
use crate::recorder::Command;
use crate::settings::ToastPosition;
use crate::{media, platform, AppState};

#[derive(Clone, Serialize)]
struct Toast {
    title: String,
    detail: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ToastShown {
    title: String,
    detail: String,
    position: ToastPosition,
    accent: String,
    /// Background colours, as in the main window.
    theme: String,
    scale: f64,
}

/// The toast window at medium size, in logical pixels.
const TOAST_SIZE: (f64, f64) = (340.0, 76.0);

/// How long the toast window stays after its last note. Notes tend to come in groups
/// ("Saving clip…", "Clip saved"), which one window shows.
const TOAST_KEPT: Duration = Duration::from_secs(30);

/// The toast window's life, as far as notes for it are concerned.
struct ToastWindow {
    /// It is there or being made.
    made: bool,
    /// Its page listens. Until then the newest note waits here for the page to fetch it.
    ready: bool,
    waiting: Option<ToastShown>,
    /// Counts notes and closings, so a window about to go sees that it is needed again.
    used: u64,
}

static TOAST: parking_lot::Mutex<ToastWindow> =
    parking_lot::const_mutex(ToastWindow { made: false, ready: false, waiting: None, used: 0 });

impl ToastWindow {
    /// Takes a note. Returns it when the page can show it now, and says whether the window
    /// has to be made first.
    fn take(&mut self, note: ToastShown) -> (Option<ToastShown>, bool) {
        self.used += 1;
        if self.ready {
            return (Some(note), false);
        }
        self.waiting = Some(note);
        (None, !std::mem::replace(&mut self.made, true))
    }

    /// The page listens from now on; the note that waited for it, if any.
    fn loaded(&mut self) -> Option<ToastShown> {
        self.ready = true;
        self.waiting.take()
    }

    /// Whether the window can go: nothing happened since `used`. It counts as gone then.
    fn retire(&mut self, used: u64) -> bool {
        let quiet = self.ready && self.used == used;
        if quiet {
            self.made = false;
            self.ready = false;
        }
        quiet
    }
}

/// A small note in the corner of the screen that does not take focus from the game.
/// The toast window hides itself once its timer runs out.
pub fn toast(app: &AppHandle, title: &str, detail: &str) {
    let _ = app.emit("notice", Toast { title: title.into(), detail: detail.into() });
    corner_toast(app, title, detail);
}

pub(crate) fn corner_toast(app: &AppHandle, title: &str, detail: &str) {
    let state = app.state::<AppState>();
    let (show, position, accent, theme, scale) = {
        let s = state.settings.lock();
        (s.show_toast, s.toast_position, s.accent.clone(), s.theme.clone(), s.toast_size.scale())
    };
    if !show {
        return;
    }
    let note = ToastShown { title: title.into(), detail: detail.into(), position, accent, theme, scale };
    let (now, make) = TOAST.lock().take(note);
    if make {
        make_toast(app.clone());
    }
    if let Some(note) = now {
        show_note(app, note);
    }
}

/// Places the toast window for a note and hands the note to its page.
fn show_note(app: &AppHandle, note: ToastShown) {
    let Some(window) = app.get_webview_window("toast") else { return };
    place_toast(&window, note.position, note.scale);
    let _ = window.emit_to("toast", "toast", note);
}

/// Waits for a window that is just closing: until it has gone it still holds the name.
fn wait_until_gone(app: &AppHandle, label: &str) {
    for _ in 0..100 {
        if app.get_webview_window(label).is_none() {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Makes the toast window, hidden. On a thread of its own: Windows would wait for ever for a
/// window made while the main thread is busy with an event.
fn make_toast(app: AppHandle) {
    std::thread::spawn(move || {
        wait_until_gone(&app, "toast");
        let window = WebviewWindowBuilder::new(&app, "toast", WebviewUrl::App("index.html#toast".into()))
            .title(crate::settings::NAME)
            .inner_size(TOAST_SIZE.0, TOAST_SIZE.1)
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .resizable(false)
            .focused(false)
            .visible(false);
        if let Err(e) = platform::passive(window).build() {
            log::warn!("no window for notes: {e}");
            let mut toast = TOAST.lock();
            toast.made = false;
            toast.waiting = None;
        }
    });
}

/// The toast page listens now: shows the note that waited for it.
pub(crate) fn toast_loaded(app: &AppHandle) {
    let note = TOAST.lock().loaded();
    if let Some(note) = note {
        show_note(app, note);
    }
}

/// The last note was put away: the window goes too, unless another note comes soon.
pub(crate) fn toast_put_away(app: &AppHandle) {
    let used = {
        let mut toast = TOAST.lock();
        toast.used += 1;
        toast.used
    };
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(TOAST_KEPT);
        if TOAST.lock().retire(used) {
            if let Some(window) = app.get_webview_window("toast") {
                let _ = window.destroy();
            }
        }
    });
}

fn place_toast(window: &tauri::WebviewWindow, position: ToastPosition, scale: f64) {
    let _ = window.set_size(tauri::LogicalSize::new(TOAST_SIZE.0 * scale, TOAST_SIZE.1 * scale));
    if let Some((x, y, w, h)) = platform::foreground_work_area().or_else(|| work_area_under_cursor(window)) {
        let dpi = window.scale_factor().unwrap_or(1.0);
        let size = ((TOAST_SIZE.0 * scale * dpi) as i32, (TOAST_SIZE.1 * scale * dpi) as i32);
        let left = match position {
            ToastPosition::TopLeft | ToastPosition::BottomLeft => x + 24,
            ToastPosition::TopRight | ToastPosition::BottomRight => x + w - size.0 - 24,
        };
        let top = match position {
            ToastPosition::TopLeft | ToastPosition::TopRight => y + 24,
            ToastPosition::BottomLeft | ToastPosition::BottomRight => y + h - size.1 - 24,
        };
        let _ = window.set_position(PhysicalPosition::new(left, top));
    }
}

/// The work area of the monitor the mouse is on, which is where the game is played.
fn work_area_under_cursor(window: &tauri::WebviewWindow) -> Option<(i32, i32, i32, i32)> {
    let cursor = window.cursor_position().ok();
    let monitor = cursor
        .and_then(|c| window.monitor_from_point(c.x, c.y).ok().flatten())
        .or_else(|| window.primary_monitor().ok().flatten())?;
    let area = monitor.work_area();
    Some((area.position.x, area.position.y, area.size.width as i32, area.size.height as i32))
}

/// Whether the main window is on screen. Work done ahead of time stops when it is not:
/// then a game is likely running.
pub fn page_visible() -> bool {
    PAGE_VISIBLE.load(Ordering::Relaxed)
}

/// Whether Moki's window has the keyboard focus. Visible alone is not enough to do work
/// ahead of time: Moki may sit on a second monitor next to a running game. The page says
/// so (`report_focus`), so the page and Moki go by the same answer: the window's own
/// focus events and the page's can disagree, the WebView being a window of its own.
pub(crate) static FOCUSED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn app_focused() -> bool {
    FOCUSED.load(Ordering::Relaxed)
}


/// False until the main window is there; tests start with it on screen.
pub(crate) static PAGE_VISIBLE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(cfg!(test));

/// A hidden or minimised window's page keeps rendering and running its animations unless
/// the webview itself is hidden too, which would cost the game frames while Moki sits in
/// the tray. Hidden, WebView2 stops painting and throttles the page's timers.
pub(crate) fn set_page_visible(window: &tauri::WebviewWindow, visible: bool) {
    // Resizing reports many sizes in a row; only a change is passed on.
    if PAGE_VISIBLE.load(Ordering::Relaxed) == visible {
        return;
    }
    let webview: &tauri::Webview = window.as_ref();
    // Kept as it was when the WebView did not follow, so the next event tries again.
    if let Err(e) = if visible { webview.show() } else { webview.hide() } {
        log::warn!("could not {} the page: {e}", if visible { "show" } else { "hide" });
        return;
    }
    PAGE_VISIBLE.store(visible, Ordering::Relaxed);
    platform::set_page_awake(webview, visible);
    media::wake();
}

/// How long the main window stays after it was closed to the tray. Closed by mistake or
/// needed once more, it is back at once; after that it takes about a second.
const MAIN_KEPT: Duration = Duration::from_secs(120);

/// The main window's life in the tray.
struct MainWindow {
    /// The page is in the middle of something. It says when it is not; while it loads it stays.
    keep: bool,
    /// Counts openings and closings, so a window about to go sees that it is needed again.
    used: u64,
    /// It was told to go and may still be there for a moment.
    going: bool,
    /// Where the last one was, for the next one.
    place: Option<Place>,
}

#[derive(Clone, Copy)]
struct Place {
    position: PhysicalPosition<i32>,
    size: tauri::PhysicalSize<u32>,
    maximized: bool,
}

static MAIN: parking_lot::Mutex<MainWindow> =
    parking_lot::const_mutex(MainWindow { keep: true, used: 0, going: false, place: None });

impl MainWindow {
    /// The window is asked for. Says whether the one that is there can be shown.
    fn wanted(&mut self) -> bool {
        self.used += 1;
        !self.going
    }

    /// Whether the window goes now: `None` when it was used since `used`, and `Some(false)`
    /// when it has to stay for now and may go later.
    fn retire(&mut self, used: u64) -> Option<bool> {
        if self.used != used {
            return None;
        }
        self.going = !self.keep;
        Some(self.going)
    }
}

/// See `MainWindow::keep`.
pub(crate) fn keep_page(keep: bool) {
    MAIN.lock().keep = keep;
}

/// The main window was closed to the tray: it goes for good after a while, unless it is
/// opened again. A hidden page still holds most of its memory, however quiet it is.
pub(crate) fn main_put_away(app: &AppHandle) {
    let used = {
        let mut main = MAIN.lock();
        main.used += 1;
        main.used
    };
    let app = app.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(MAIN_KEPT);
        let Some(window) = app.get_webview_window("main") else { return };
        // Asked before the lock: the answers come from the main thread, which may want it.
        let place = place_of(&window);
        let gone = {
            let mut main = MAIN.lock();
            let gone = main.retire(used);
            if gone == Some(true) {
                main.place = place;
            }
            gone
        };
        match gone {
            None => return,
            Some(false) => continue,
            Some(true) => {
                FOCUSED.store(false, Ordering::Relaxed);
                crate::recorder::watch_session(false);
                let _ = window.destroy();
                return;
            }
        }
    });
}

fn place_of(window: &tauri::WebviewWindow) -> Option<Place> {
    Some(Place {
        position: window.outer_position().ok()?,
        size: window.inner_size().ok()?,
        maximized: window.is_maximized().unwrap_or(false),
    })
}

/// Puts a new main window where the last one was, if that is still on a screen.
fn put_back(window: &tauri::WebviewWindow, place: Place) {
    let middle = (
        f64::from(place.position.x) + f64::from(place.size.width) / 2.0,
        f64::from(place.position.y) + f64::from(place.size.height) / 2.0,
    );
    if !matches!(window.monitor_from_point(middle.0, middle.1), Ok(Some(_))) {
        return;
    }
    let _ = window.set_position(place.position);
    if place.maximized {
        let _ = window.maximize();
    } else {
        let _ = window.set_size(place.size);
    }
}

/// Shows the main window, and makes it first if there is none.
pub(crate) fn show_main(app: &AppHandle) {
    let there = MAIN.lock().wanted();
    let Some(window) = app.get_webview_window("main").filter(|_| there) else {
        let app = app.clone();
        // On a thread of its own, see `make_toast`.
        std::thread::spawn(move || {
            if let Err(e) = make_main(&app) {
                log::error!("the window could not be opened: {e}");
            }
        });
        return;
    };
    bring_up(&window);
}

fn bring_up(window: &tauri::WebviewWindow) {
    set_page_visible(window, true);
    // Showing is only requested of the WebView, and a failure there is not reported
    // back; asking again on every restore keeps one from leaving the page hidden.
    let webview: &tauri::Webview = window.as_ref();
    let _ = webview.show();
    let _ = window.show();
    let _ = window.unminimize();
    let _ = window.set_focus();
}

/// Makes the main window as `tauri.conf.json` describes it.
pub(crate) fn make_main(app: &AppHandle) -> tauri::Result<()> {
    static MAKING: parking_lot::Mutex<()> = parking_lot::const_mutex(());
    let _one = MAKING.lock();
    if MAIN.lock().going {
        wait_until_gone(app, "main");
    }
    let place = {
        let mut main = MAIN.lock();
        main.going = false;
        main.place.take()
    };
    if app.get_webview_window("main").is_some() {
        return Ok(());
    }
    let config = app.config().app.windows.iter().find(|w| w.label == "main").cloned().unwrap_or_default();
    MAIN.lock().keep = true;
    // Before the page loads: it asks for things that wait for a visible page.
    PAGE_VISIBLE.store(true, Ordering::Relaxed);
    // One that is moved into place first is shown after that.
    let made = WebviewWindowBuilder::from_config(app, &config).and_then(|w| w.visible(place.is_none()).build());
    match (&made, place) {
        (Ok(window), Some(place)) => {
            put_back(window, place);
            bring_up(window);
        }
        (Err(_), _) => PAGE_VISIBLE.store(false, Ordering::Relaxed),
        _ => {}
    }
    made.map(|_| ())
}

/// The tray menu, in the current language.
fn tray_menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let open = MenuItem::with_id(app, "open", tr("Open Moki"), true, None::<&str>)?;
    let clip = MenuItem::with_id(app, "clip", tr("Save clip"), true, None::<&str>)?;
    let shot = MenuItem::with_id(app, "screenshot", tr("Take screenshot"), true, None::<&str>)?;
    let session = MenuItem::with_id(app, "session", tr("Start or stop session"), true, None::<&str>)?;
    let marker = MenuItem::with_id(app, "marker", tr("Add marker"), true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", tr("Quit Moki"), true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let separator2 = PredefinedMenuItem::separator(app)?;
    Menu::with_items(app, &[&open, &separator, &clip, &shot, &session, &marker, &separator2, &quit])
}

/// The tray menu again, after the language changed.
pub(crate) fn refresh_tray(app: &AppHandle) {
    if let (Some(tray), Ok(menu)) = (app.tray_by_id("main"), tray_menu(app)) {
        let _ = tray.set_menu(Some(menu));
    }
}

pub(crate) fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    TrayIconBuilder::with_id("main")
        .icon(app.default_window_icon().cloned().expect("icon"))
        .tooltip("Moki")
        .menu(&tray_menu(app)?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            let state = app.state::<AppState>();
            match event.id.as_ref() {
                "open" => show_main(app),
                "clip" => state.recorder.send(Command::SaveClip),
                "screenshot" => state.recorder.send(Command::Screenshot),
                "session" => state.recorder.send(Command::ToggleSession),
                "marker" => state.recorder.send(Command::Marker),
                "quit" => crate::settings_sync::quit_after_settings(app),
                _ => {}
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                show_main(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(title: &str) -> ToastShown {
        ToastShown { title: title.into(), detail: String::new(), position: ToastPosition::default(), accent: String::new(), theme: String::new(), scale: 1.0 }
    }

    fn fresh() -> ToastWindow {
        ToastWindow { made: false, ready: false, waiting: None, used: 0 }
    }

    /// The first note makes the window and waits for its page; a newer one takes its place.
    #[test]
    fn a_note_waits_for_the_window_it_needs() {
        let mut toast = fresh();
        let (now, make) = toast.take(note("Saving clip…"));
        assert!(now.is_none() && make);
        let (now, make) = toast.take(note("Clip saved"));
        assert!(now.is_none() && !make, "one window is enough");
        assert_eq!(toast.loaded().unwrap().title, "Clip saved");
        let (now, make) = toast.take(note("Marker set"));
        assert!(now.is_some() && !make);
    }

    #[test]
    fn the_closed_window_goes_unless_it_is_needed() {
        let mut main = MainWindow { keep: true, used: 0, going: false, place: None };
        assert_eq!(main.retire(0), Some(false), "the page is busy");
        main.keep = false;
        assert!(main.wanted());
        assert_eq!(main.retire(0), None, "opened again");
        assert_eq!(main.retire(main.used), Some(true));
        assert!(!main.wanted(), "a new one has to be made");
    }

    #[test]
    fn a_quiet_window_goes_and_a_needed_one_stays() {
        let mut toast = fresh();
        toast.take(note("Clip saved"));
        toast.loaded();
        let used = toast.used;
        toast.take(note("Marker set"));
        assert!(!toast.retire(used), "another note came");
        assert!(toast.retire(toast.used));
        let (now, make) = toast.take(note("Clip saved"));
        assert!(now.is_none() && make, "made again");
        assert!(!toast.retire(toast.used), "still loading");
    }
}
