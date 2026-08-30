//! File-watching for config hot-reload using the `notify` crate.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};

use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};

/// What changed on disk.
#[derive(Debug, Clone)]
pub enum WatchEvent {
    /// The config file (or a watched theme) was modified.
    Changed(PathBuf),
}

/// Watches the config directory for changes and forwards reload events.
///
/// The underlying [`RecommendedWatcher`] is kept alive for as long as this
/// struct lives; dropping it stops watching.
pub struct ConfigWatcher {
    _watcher: RecommendedWatcher,
    rx: Receiver<WatchEvent>,
}

impl ConfigWatcher {
    /// Begin watching `path` (a file or directory) for modifications.
    pub fn watch(path: PathBuf) -> anyhow::Result<Self> {
        let (tx, rx) = channel();

        let mut watcher = notify::recommended_watcher(move |res: notify::Result<Event>| {
            if let Ok(event) = res {
                if matches!(
                    event.kind,
                    EventKind::Modify(_) | EventKind::Create(_) | EventKind::Remove(_)
                ) {
                    for p in event.paths {
                        let _ = tx.send(WatchEvent::Changed(p));
                    }
                }
            }
        })?;

        let mode = if path.is_dir() {
            RecursiveMode::Recursive
        } else {
            RecursiveMode::NonRecursive
        };
        // Watch the parent directory for files so editors that replace the file
        // (rename + create) still trigger events.
        let watch_target = if path.is_file() {
            path.parent().map(|p| p.to_path_buf()).unwrap_or(path)
        } else {
            path
        };
        watcher.watch(&watch_target, mode)?;

        Ok(Self {
            _watcher: watcher,
            rx,
        })
    }

    /// Non-blocking receiver of watch events.
    pub fn receiver(&self) -> &Receiver<WatchEvent> {
        &self.rx
    }

    /// Try to receive the next pending event without blocking.
    pub fn try_recv(&self) -> Option<WatchEvent> {
        self.rx.try_recv().ok()
    }
}
