# Ares — Implementation Notes

This file records the decisions made while building Ares in one session, the
dependency issues encountered, and the known limitations. Per the project brief,
choices were made autonomously and documented here rather than pausing to ask.

## Environment / toolchain

- **Rust upgraded 1.85 → 1.96.** The repo started on rustc 1.85, but Tauri 2's
  transitive dependencies (`darling` 0.23, `icu_*` 2.2, `time` 0.3.47,
  `serde_with` 3.21, `plist` 1.9) now require rustc ≥ 1.86/1.88. `rustup update
  stable` was run to move to 1.96.0. Nothing in our own code requires nightly.
- **Tauri CLI** installed with `cargo install tauri-cli --version "^2.0" --locked`.
- Verified present on this machine: Node 24 / npm 11 (not required at runtime —
  the frontend has no build step), WSL with `Ubuntu` + `docker-desktop`, and
  WebView2 runtime.

## Architecture decisions

### GPU renderer vs. canvas fallback
`ares-render` is a complete, compiling, unit-tested wgpu pipeline: `WgpuContext`
(instance/adapter/device/queue + window-surface creation from a raw HWND),
`GlyphAtlas` (fontdue rasterization packed into an R8 texture), `mesh`
(per-frame vertex building + palette resolution), and WGSL shaders.

However, a Tauri window's WebView2 control fills the entire client area, so a
wgpu surface created on the same HWND cannot be composited *beneath* the HTML UI
without a separate child window. Rather than ship a renderer that fights the
webview, the **actual on-screen terminal rendering uses the canvas/DOM fallback**
that Phase 3 explicitly calls for ("fall back gracefully to a canvas-based
renderer in the frontend"). That fallback is implemented as a compact VT
emulator in `src/terminal.js`. `ares-render` remains a first-class, independently
buildable/testable crate (`cargo test -p ares-render`) ready to drive a dedicated
child HWND if true GPU compositing is wired up later.

### Frontend with no bundler
To keep `cargo tauri dev` working offline with zero JS toolchain, the frontend is
plain HTML/CSS/JS served statically from `src/` (`frontendDist: "../src"`), and
`withGlobalTauri: true` exposes `window.__TAURI__`. Instead of vendoring xterm.js,
`src/terminal.js` is a self-contained ~400-line VT/ANSI emulator handling UTF-8
text, C0 controls, CSI cursor/erase/SGR (incl. 256-color + truecolor), and OSC
consumption.

### Backend parser still runs
Even though the frontend interprets bytes for display, the backend runs
`ares_core::VtParser` per session purely to surface out-of-band events
(`title-changed`, `cwd-changed` via OSC 7, bell). Raw bytes are still forwarded
to the frontend base64-encoded over the `terminal-output` event.

### Async runtime
Background tasks use `tauri::async_runtime::spawn`, **not** `tokio::spawn`. The
Tauri `setup` hook runs in a synchronous context with no ambient Tokio runtime;
`tokio::spawn` there panics with "there is no reactor running" (hit and fixed
during bring-up). Tauri's async runtime is Tokio-backed, so `tokio::time`,
`reqwest`, and `tokio::sync::mpsc` all work inside the spawned futures.

### Crate graph
`ares-render` is intentionally **not** a dependency of `ares-app`/`src-tauri`.
Because rendering is done in the webview, pulling wgpu into the app build would
add a large compile cost for no runtime benefit. `ares-render` builds and tests
as a standalone workspace member.

### Clipboard
"Click a file → copy path" uses the webview's `navigator.clipboard`, avoiding the
need for the Tauri clipboard plugin and its ACL permission.

## Dependency notes

- `vte` 0.13 — `Parser::advance(perform, byte)` is fed one byte at a time;
  `Params` flattened to the first sub-parameter of each group for SGR/CSI.
- `portable-pty` 0.8 — reader runs on a dedicated OS thread (`std::thread`),
  forwarding chunks through a `tokio::sync::mpsc::UnboundedReceiver`, so the
  async runtime is never blocked.
- `wgpu` 22 — `ImageCopyTexture`/`ImageDataLayout` names (renamed in 23+),
  `DeviceDescriptor.memory_hints` field present.
- Font: **JetBrains Mono Regular** (SIL OFL 1.1) downloaded to
  `assets/JetBrainsMono-Regular.ttf` and embedded via `include_bytes!`.

## Usage monitoring
`ANTHROPIC_API_KEY` / `GITHUB_TOKEN` are read from the environment. Missing keys
show "not configured" (no crash). The Anthropic and GitHub usage endpoints are
called best-effort with leniently-parsed JSON (response shapes are approximated);
non-200 responses surface "unavailable (HTTP n)".

## Known limitations / stubs
- **No GPU on-screen rendering** — see the canvas decision above.
- **Alt-screen / full-TUI apps** (vim, htop) render in the main buffer; the
  alternate-screen buffer swap (`?1049h/l`) is consumed but not separately
  buffered, so such apps may leave artifacts.
- **Scrollback isn't viewable in the UI.** The backend grid keeps up to 10k
  lines (`ares-core`), but the frontend only shows the visible viewport.
- **Agent split is a fixed 50/50** with no draggable divider, and only one agent
  pane per tab.
- **Tabs** can't be reordered/dragged.
- **Window resize for the agent split** uses Win32 `SetWindowPos`; the
  `split_target_width` heuristic only grows the window when it is narrower than
  half the screen (unit-tested).
- **Theme hot-reload** reloads `config.toml` and emits `config-changed`; the
  frontend currently logs it but does not yet re-skin live (CSS variables are
  static). Theme files in `themes/` are loaded by `ares-config` but the active
  palette in the canvas renderer is hard-coded to the dark theme.
