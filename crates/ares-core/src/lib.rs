//! `ares-core` — the terminal engine for Ares.
//!
//! This crate is GUI-agnostic: it manages PTY-backed shell processes, parses
//! their VT/ANSI output into a [`TerminalGrid`], and exposes a
//! [`SessionManager`] for the application layer to drive over IPC.

pub mod grid;
pub mod parser;
pub mod pty;
pub mod session;
pub mod shell;

pub use grid::{Attributes, Cell, Color, Cursor, TerminalGrid};
pub use parser::{TermEvent, VtParser};
pub use pty::PtySession;
pub use session::SessionManager;
pub use shell::{LaunchSpec, ShellInfo, ShellLauncher, parse_wsl_list};

/// Default terminal dimensions used before the frontend reports its size.
pub const DEFAULT_COLS: u16 = 80;
pub const DEFAULT_ROWS: u16 = 24;
