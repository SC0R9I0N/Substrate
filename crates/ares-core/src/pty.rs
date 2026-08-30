//! A single PTY-backed shell process.

use std::io::{Read, Write};
use std::sync::{Arc, Mutex};

use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};
use tokio::sync::mpsc;

use crate::shell::LaunchSpec;

/// Owns one pseudo-terminal and its child process. Output is streamed out of a
/// dedicated reader thread through an unbounded channel; writes and resizes go
/// in through the master.
pub struct PtySession {
    pub tab_id: String,
    master: Mutex<Box<dyn MasterPty + Send>>,
    writer: Mutex<Box<dyn Write + Send>>,
    child: Mutex<Box<dyn Child + Send + Sync>>,
}

impl PtySession {
    /// Spawn a shell described by `spec`, returning the session and a receiver
    /// of raw output chunks. The reader runs on its own OS thread so it never
    /// blocks the async runtime.
    pub fn spawn(
        tab_id: impl Into<String>,
        spec: &LaunchSpec,
        cols: u16,
        rows: u16,
    ) -> anyhow::Result<(Arc<PtySession>, mpsc::UnboundedReceiver<Vec<u8>>)> {
        let tab_id = tab_id.into();
        let pty_system = native_pty_system();
        let pair = pty_system.openpty(PtySize {
            rows: rows.max(1),
            cols: cols.max(1),
            pixel_width: 0,
            pixel_height: 0,
        })?;

        let mut cmd = CommandBuilder::new(&spec.program);
        for arg in &spec.args {
            cmd.arg(arg);
        }

        let child = pair.slave.spawn_command(cmd)?;
        // The slave handle is no longer needed once the child has it.
        drop(pair.slave);

        let mut reader = pair.master.try_clone_reader()?;
        let writer = pair.master.take_writer()?;

        let (tx, rx) = mpsc::unbounded_channel::<Vec<u8>>();
        std::thread::Builder::new()
            .name(format!("pty-read-{tab_id}"))
            .spawn(move || {
                let mut buf = [0u8; 8192];
                loop {
                    match reader.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => {
                            if tx.send(buf[..n].to_vec()).is_err() {
                                break; // receiver dropped
                            }
                        }
                        Err(_) => break,
                    }
                }
            })?;

        let session = Arc::new(PtySession {
            tab_id,
            master: Mutex::new(pair.master),
            writer: Mutex::new(writer),
            child: Mutex::new(child),
        });
        Ok((session, rx))
    }

    /// Write input bytes to the shell.
    pub fn write(&self, data: &[u8]) -> anyhow::Result<()> {
        let mut w = self.writer.lock().expect("writer poisoned");
        w.write_all(data)?;
        w.flush()?;
        Ok(())
    }

    /// Resize the PTY window.
    pub fn resize(&self, cols: u16, rows: u16) -> anyhow::Result<()> {
        self.master.lock().expect("master poisoned").resize(PtySize {
            rows: rows.max(1),
            cols: cols.max(1),
            pixel_width: 0,
            pixel_height: 0,
        })?;
        Ok(())
    }

    /// Kill the child process.
    pub fn kill(&self) {
        if let Ok(mut child) = self.child.lock() {
            let _ = child.kill();
        }
    }
}

impl Drop for PtySession {
    fn drop(&mut self) {
        self.kill();
    }
}
