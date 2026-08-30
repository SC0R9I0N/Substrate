# Ares

A GPU-accelerated terminal emulator for Windows, written in Rust with a Tauri 2
UI shell. Ares prefers WSL, streams PTY output to a tabbed UI, tracks the working
directory, browses the filesystem in a sidebar, and can split off an AI agent
pane (Claude or Copilot) next to your shell.

> Built in a single session against the spec in `CLAUDE.md`. See `NOTES.md` for
> the decisions, dependency issues, and known limitations.

## Quick start

```powershell
# 1. Prerequisites (one-time)
rustup update stable                       # needs rustc >= 1.88 (Tauri 2 deps)
cargo install tauri-cli --version "^2.0"   # the `cargo tauri` subcommand
#   + WebView2 runtime (preinstalled on Windows 11) and, ideally, WSL.

# 2. Run in development (opens the window with hot reload)
./dev.ps1            # == cargo tauri dev

# 3. Run the core terminal-engine tests
./test-core.ps1      # == cargo test -p ares-core

# 4. Produce release installers into dist/
./build.ps1          # == cargo tauri build + copy bundles to dist/
```

You can also run the already-built debug binary directly:
`./target/debug/ares.exe`.

## Workspace layout

```
ares/
├── Cargo.toml              # workspace + shared dependency versions
├── crates/
│   ├── ares-core/          # PTY sessions, VT parsing, terminal grid, shell launch
│   ├── ares-render/        # wgpu renderer: glyph atlas, mesh, WGSL shaders
│   ├── ares-config/        # config.toml + themes, notify-based hot reload
│   └── ares-app/           # Tauri commands, app state, usage + watcher tasks
├── src-tauri/              # Tauri binary entry point (tauri.conf.json, icons)
├── src/                    # Frontend shell (index.html, styles.css, main.js,
│                           #   terminal.js — the canvas VT renderer)
├── themes/                 # dark.toml, light.toml
├── assets/                 # bundled JetBrains Mono (OFL) + icon source
├── build.ps1 / dev.ps1 / test-core.ps1
└── NOTES.md / README.md
```

## What is implemented

- **Terminal engine (`ares-core`)** — `PtySession` (portable-pty + dedicated
  reader thread → Tokio channel), `SessionManager` (multi-tab routing),
  `VtParser` (vte: print/execute/CSI/SGR/erase + OSC 0/2 title and OSC 7 CWD),
  `TerminalGrid` (cells, attributes, deferred-wrap, 10k-line scrollback, erase),
  and `ShellLauncher` (WSL distro detection with UTF-16 parsing, PowerShell
  fallback when WSL is absent). 26 unit tests.
- **Renderer (`ares-render`)** — `GlyphAtlas` (fontdue → R8 atlas, cached by
  glyph/bold/italic), `mesh` (per-cell quads, palette incl. 256-color/truecolor),
  `TerminalRenderer` (wgpu pipeline, alpha blending, growable vertex buffer),
  `WgpuContext` (device + HWND surface). 6 unit tests.
- **App layer (`ares-app`)** — all eleven Tauri commands from the spec
  (`create_tab`, `close_tab`, `send_input`, `resize_terminal`,
  `get_available_shells`, `get_cwd`, `list_directory`, `get_window_info`,
  `resize_window`, `launch_agent`, `get_usage_stats`) plus `get_config`; events
  `terminal-output`, `cwd-changed`, `title-changed`, `agent-started`,
  `usage-updated`, `config-changed`; usage poller; Win32 window geometry; file
  listing. 8 unit tests.
- **Config (`ares-config`)** — typed `config.toml` (created with defaults under
  `%APPDATA%\Ares`), theme loading, and a `notify` watcher for hot reload. 5
  unit tests.
- **Frontend** — tab bar (+ / close), 240px file tree, terminal area with split
  agent pane, status bar (shell · cwd · Claude · Copilot), agent dropdown with
  inline SVG logos, dark theme, and keyboard shortcuts (Ctrl+T / Ctrl+W /
  Ctrl+Shift+A). A self-contained VT emulator (`terminal.js`) renders the PTY
  stream.

**45 unit tests pass** (`cargo test --workspace`). The app compiles end-to-end
and the window launches cleanly.

## What is stubbed / limited

See `NOTES.md` for the full list. Headlines: on-screen rendering uses the
documented canvas fallback rather than the GPU surface (the WebView covers the
HWND); alt-screen TUIs are partially supported; scrollback isn't scrollable in
the UI yet; live theme re-skinning is not wired. Stubs are marked with `TODO`
where relevant rather than left broken.

## Configuration

`%APPDATA%\Ares\config.toml` is created on first run:

```toml
[general]
default_shell = "wsl"
font_family = "JetBrains Mono"
font_size = 14.0
scrollback_lines = 10000

[window]
opacity = 1.0
blur = false

[theme]
active = "dark"

[keybindings]
new_tab = "Ctrl+T"
close_tab = "Ctrl+W"
split_agent = "Ctrl+Shift+A"
```

Editing it triggers a `config-changed` event (hot reload). Set
`ANTHROPIC_API_KEY` / `GITHUB_TOKEN` to populate the usage indicators; without
them the status bar shows "not configured".

## License

Code is MIT. The bundled JetBrains Mono font is licensed under the SIL Open Font
License 1.1.
