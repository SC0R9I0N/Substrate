//! Manages the set of live PTY sessions, keyed by tab id.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use tokio::sync::mpsc;

use crate::pty::PtySession;
use crate::shell::LaunchSpec;

/// Holds every active [`PtySession`] indexed by tab id, and routes I/O to them.
#[derive(Default)]
pub struct SessionManager {
    sessions: Mutex<HashMap<String, Arc<PtySession>>>,
    counter: AtomicU64,
}

impl SessionManager {
    pub fn new() -> Self {
        Self::default()
    }

    /// Generate a unique tab id (e.g. "tab-1").
    pub fn next_tab_id(&self) -> String {
        let n = self.counter.fetch_add(1, Ordering::Relaxed) + 1;
        format!("tab-{n}")
    }

    /// Spawn a new session for `tab_id`, store it, and return the output
    /// receiver for the caller to forward to the UI.
    pub fn create(
        &self,
        tab_id: &str,
        spec: &LaunchSpec,
        cols: u16,
        rows: u16,
    ) -> anyhow::Result<mpsc::UnboundedReceiver<Vec<u8>>> {
        let (session, rx) = PtySession::spawn(tab_id.to_string(), spec, cols, rows)?;
        self.sessions
            .lock()
            .expect("sessions poisoned")
            .insert(tab_id.to_string(), session);
        Ok(rx)
    }

    /// Look up a session by tab id.
    pub fn get(&self, tab_id: &str) -> Option<Arc<PtySession>> {
        self.sessions
            .lock()
            .expect("sessions poisoned")
            .get(tab_id)
            .cloned()
    }

    /// Forward input bytes to a session.
    pub fn write(&self, tab_id: &str, data: &[u8]) -> anyhow::Result<()> {
        let session = self
            .get(tab_id)
            .ok_or_else(|| anyhow::anyhow!("no session for tab {tab_id}"))?;
        session.write(data)
    }

    /// Resize a session's PTY.
    pub fn resize(&self, tab_id: &str, cols: u16, rows: u16) -> anyhow::Result<()> {
        let session = self
            .get(tab_id)
            .ok_or_else(|| anyhow::anyhow!("no session for tab {tab_id}"))?;
        session.resize(cols, rows)
    }

    /// Close and drop a session (killing its child via `Drop`).
    pub fn close(&self, tab_id: &str) -> bool {
        let removed = self
            .sessions
            .lock()
            .expect("sessions poisoned")
            .remove(tab_id);
        if let Some(session) = removed {
            session.kill();
            true
        } else {
            false
        }
    }

    /// Number of live sessions.
    pub fn len(&self) -> usize {
        self.sessions.lock().expect("sessions poisoned").len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// All active tab ids.
    pub fn tab_ids(&self) -> Vec<String> {
        self.sessions
            .lock()
            .expect("sessions poisoned")
            .keys()
            .cloned()
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_ids_are_unique_and_incrementing() {
        let mgr = SessionManager::new();
        let a = mgr.next_tab_id();
        let b = mgr.next_tab_id();
        assert_ne!(a, b);
        assert_eq!(a, "tab-1");
        assert_eq!(b, "tab-2");
    }

    #[test]
    fn missing_session_errors() {
        let mgr = SessionManager::new();
        assert!(mgr.write("nope", b"x").is_err());
        assert!(!mgr.close("nope"));
        assert!(mgr.is_empty());
    }
}
