//! Moving in from Replix, as Moki was called up to 0.7.1: its folders for settings, pictures,
//! FFmpeg and what the page keeps carried the old identifier. The first start under the new one
//! takes them over, so nobody begins again from nothing.

use std::path::{Path, PathBuf};
use std::time::Duration;

use tauri::{AppHandle, Manager};

const IDENTIFIER: &str = "app.moki";
const OLD_IDENTIFIER: &str = "app.replix";
/// Moki writes its log before anything else, so this folder is there already.
const LOGS: &str = "logs";

/// Before the settings are read and the first window is made.
pub(crate) fn take_over_data(app: &AppHandle) {
    let paths = app.path();
    let identifier = app.config().identifier.clone();
    // A build under a name of its own, to try something out, leaves the real data alone.
    if identifier != IDENTIFIER {
        return;
    }
    let mut folders: Vec<PathBuf> = [
        paths.app_config_dir().ok(),
        paths.app_data_dir().ok(),
        paths.app_local_data_dir().ok(),
        paths.app_cache_dir().ok(),
        paths.app_log_dir().ok(),
        crate::platform::page_data_dir(&identifier),
    ]
    .into_iter()
    .flatten()
    .filter(|p| p.ends_with(&identifier))
    .collect();
    folders.sort();
    folders.dedup();
    for new in folders {
        let old = new.with_file_name(OLD_IDENTIFIER);
        if old.is_dir() {
            let left = take_over(&old, &new);
            log::info!("took over {}{}", old.display(), if left == 0 { String::new() } else { format!(", {left} left there") });
        }
    }
}

/// Moves everything in `old` to `new`, except what `new` has already, and takes the empty
/// folder away. Says how much stayed behind; a later start tries that again.
fn take_over(old: &Path, new: &Path) -> usize {
    if !new.exists() && moved(old, new) {
        return 0;
    }
    let _ = std::fs::create_dir_all(new);
    let Ok(entries) = std::fs::read_dir(old) else { return 1 };
    let mut left = 0;
    for entry in entries.flatten() {
        let (from, to) = (entry.path(), new.join(entry.file_name()));
        if to.exists() {
            // Whole folders are never mixed (the page's store would not survive it); logs may be.
            left += if entry.file_name() == LOGS && from.is_dir() { take_over(&from, &to) } else { 1 };
        } else if !moved(&from, &to) {
            left += 1;
        }
    }
    let _ = std::fs::remove_dir(old);
    left
}

/// Right after an update the old program may hold a file for a moment longer.
fn moved(from: &Path, to: &Path) -> bool {
    (0..10).any(|attempt| {
        if attempt > 0 {
            std::thread::sleep(Duration::from_millis(100));
        }
        std::fs::rename(from, to).is_ok()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("moki-moved-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let old = dir.join(OLD_IDENTIFIER);
        std::fs::create_dir_all(old.join("thumbs")).unwrap();
        std::fs::write(old.join("settings.json"), "old").unwrap();
        std::fs::write(old.join("thumbs").join("a.jpg"), "a").unwrap();
        (old, dir.join(IDENTIFIER))
    }

    #[test]
    fn everything_moves_to_the_new_folder() {
        let (old, new) = temp("all");
        assert_eq!(take_over(&old, &new), 0);
        assert!(!old.exists());
        assert_eq!(std::fs::read_to_string(new.join("settings.json")).unwrap(), "old");
        assert!(new.join("thumbs").join("a.jpg").exists());
        let _ = std::fs::remove_dir_all(new.parent().unwrap());
    }

    /// The log is begun before the move, and what Moki has of its own is never overwritten.
    #[test]
    fn what_is_there_already_stays() {
        let (old, new) = temp("some");
        for dir in [&old, &new] {
            std::fs::create_dir_all(dir.join(LOGS)).unwrap();
            std::fs::create_dir_all(dir.join("store")).unwrap();
        }
        std::fs::write(old.join(LOGS).join("Replix.log"), "").unwrap();
        std::fs::write(new.join(LOGS).join("Moki.log"), "").unwrap();
        std::fs::write(old.join("store").join("one"), "").unwrap();
        std::fs::write(new.join("settings.json"), "new").unwrap();
        assert_eq!(take_over(&old, &new), 2);
        assert_eq!(std::fs::read_to_string(new.join("settings.json")).unwrap(), "new");
        assert_eq!(std::fs::read_to_string(old.join("settings.json")).unwrap(), "old");
        assert!(new.join(LOGS).join("Replix.log").exists() && new.join(LOGS).join("Moki.log").exists());
        assert!(old.join("store").join("one").exists() && !new.join("store").join("one").exists());
        assert!(new.join("thumbs").join("a.jpg").exists());
        let _ = std::fs::remove_dir_all(new.parent().unwrap());
    }
}
