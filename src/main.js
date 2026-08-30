/* Ares frontend controller: tabs, panes, IPC, input, file tree, status bar. */

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

// ---- Routing state --------------------------------------------------------
// sessionId -> { term, paneEl, kind }
const sessions = new Map();
// tab strip: { id (primary session), title, agentId | null }
let tabs = [];
let activeIndex = -1;

const $ = (sel) => document.querySelector(sel);
const panesEl = $("#panes");
const tabsEl = $("#tabs");

// ---- base64 ---------------------------------------------------------------
function b64ToBytes(b64) {
  const bin = atob(b64);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out;
}

// ---- Cell metrics (for cols/rows fitting) ---------------------------------
let cellW = 8.4, cellH = 16.8;
function measureCell() {
  const probe = document.createElement("span");
  probe.className = "term";
  probe.style.position = "absolute";
  probe.style.visibility = "hidden";
  probe.style.whiteSpace = "pre";
  probe.textContent = "X".repeat(100);
  document.body.appendChild(probe);
  const rect = probe.getBoundingClientRect();
  cellW = rect.width / 100;
  const lineProbe = document.createElement("span");
  lineProbe.className = "term";
  lineProbe.textContent = "X";
  probe.textContent = "";
  probe.appendChild(lineProbe);
  cellH = lineProbe.getBoundingClientRect().height || cellH;
  document.body.removeChild(probe);
  if (!cellW || cellW < 3) cellW = 8.4;
  if (!cellH || cellH < 6) cellH = 16.8;
}

function fitSession(id) {
  const s = sessions.get(id);
  if (!s) return;
  const rect = s.paneEl.getBoundingClientRect();
  const cols = Math.max(20, Math.floor((rect.width - 16) / cellW));
  const rows = Math.max(5, Math.floor((rect.height - 12) / cellH));
  if (cols !== s.term.cols || rows !== s.term.rows) {
    s.term.resize(cols, rows);
    invoke("resize_terminal", { tabId: id, cols, rows }).catch(() => {});
  }
}

// ---- Panes ----------------------------------------------------------------
function makePane(id, kind) {
  const pane = document.createElement("div");
  pane.className = "pane";
  pane.dataset.session = id;
  const term = document.createElement("div");
  term.className = "term";
  term.tabIndex = 0;
  pane.appendChild(term);
  attachInput(term, id);
  const t = new Terminal(80, 24);
  sessions.set(id, { term: t, paneEl: pane, el: term, kind });
  return pane;
}

function renderPanes() {
  panesEl.innerHTML = "";
  if (activeIndex < 0) return;
  const tab = tabs[activeIndex];
  const primary = sessions.get(tab.id);
  if (primary) panesEl.appendChild(primary.paneEl);
  if (tab.agentId) {
    const agent = sessions.get(tab.agentId);
    if (agent) panesEl.appendChild(agent.paneEl);
  }
  // Fit after layout settles.
  requestAnimationFrame(() => {
    fitSession(tab.id);
    if (tab.agentId) fitSession(tab.agentId);
    const p = sessions.get(tab.id);
    if (p) p.el.focus();
  });
}

// ---- Tabs -----------------------------------------------------------------
function renderTabs() {
  tabsEl.innerHTML = "";
  tabs.forEach((tab, i) => {
    const el = document.createElement("div");
    el.className = "tab" + (i === activeIndex ? " active" : "");
    el.innerHTML = `<span class="title">${escapeHtml(tab.title)}</span><span class="close">✕</span>`;
    el.querySelector(".title").onclick = () => activateTab(i);
    el.querySelector(".close").onclick = (e) => { e.stopPropagation(); closeTab(i); };
    tabsEl.appendChild(el);
  });
}

function activateTab(i) {
  if (i < 0 || i >= tabs.length) return;
  activeIndex = i;
  renderTabs();
  renderPanes();
  updateStatusForActive();
}

async function newTab(shell) {
  try {
    const id = await invoke("create_tab", { shell: shell || null });
    makePane(id, "shell");
    tabs.push({ id, title: shellLabel(shell), agentId: null });
    activateTab(tabs.length - 1);
    invoke("get_cwd", { tabId: id }).catch(() => {});
  } catch (e) {
    console.error("create_tab failed", e);
  }
}

async function closeTab(i) {
  const tab = tabs[i];
  if (!tab) return;
  await invoke("close_tab", { tabId: tab.id }).catch(() => {});
  sessions.delete(tab.id);
  if (tab.agentId) { await invoke("close_tab", { tabId: tab.agentId }).catch(() => {}); sessions.delete(tab.agentId); }
  tabs.splice(i, 1);
  if (tabs.length === 0) { activeIndex = -1; panesEl.innerHTML = ""; renderTabs(); newTab(); return; }
  activateTab(Math.min(i, tabs.length - 1));
}

function shellLabel(shell) {
  if (!shell || shell === "wsl") return "WSL";
  if (shell.startsWith("wsl:")) return shell.slice(4);
  return shell;
}

// ---- Input ----------------------------------------------------------------
function attachInput(el, id) {
  el.addEventListener("focus", () => { const s = sessions.get(id); if (s) s.term.focused = true; });
  el.addEventListener("blur", () => { const s = sessions.get(id); if (s) s.term.focused = false; });
  el.addEventListener("keydown", (e) => {
    // Let global shortcuts through.
    if (e.ctrlKey && ["t", "w"].includes(e.key.toLowerCase()) && !e.shiftKey) return;
    if (e.ctrlKey && e.shiftKey && e.key.toLowerCase() === "a") return;
    const bytes = keyToBytes(e);
    if (bytes !== null) {
      e.preventDefault();
      invoke("send_input", { tabId: id, data: bytes }).catch(() => {});
    }
  });
  el.addEventListener("paste", (e) => {
    e.preventDefault();
    const text = (e.clipboardData || window.clipboardData).getData("text");
    if (text) invoke("send_input", { tabId: id, data: text }).catch(() => {});
  });
}

function keyToBytes(e) {
  const k = e.key;
  if (k.length === 1 && !e.ctrlKey && !e.altKey && !e.metaKey) return k;
  if (e.ctrlKey && k.length === 1) {
    const c = k.toLowerCase().charCodeAt(0);
    if (c >= 97 && c <= 122) return String.fromCharCode(c - 96); // Ctrl-A..Z
  }
  switch (k) {
    case "Enter": return "\r";
    case "Backspace": return "\x7f";
    case "Tab": return "\t";
    case "Escape": return "\x1b";
    case "ArrowUp": return "\x1b[A";
    case "ArrowDown": return "\x1b[B";
    case "ArrowRight": return "\x1b[C";
    case "ArrowLeft": return "\x1b[D";
    case "Home": return "\x1b[H";
    case "End": return "\x1b[F";
    case "PageUp": return "\x1b[5~";
    case "PageDown": return "\x1b[6~";
    case "Delete": return "\x1b[3~";
    default: return null;
  }
}

// ---- Render loop ----------------------------------------------------------
function renderLoop() {
  if (activeIndex >= 0) {
    const tab = tabs[activeIndex];
    for (const id of [tab.id, tab.agentId]) {
      if (!id) continue;
      const s = sessions.get(id);
      if (s && s.term._dirty) { s.term.render(s.el); s.term._dirty = false; }
    }
  }
  requestAnimationFrame(renderLoop);
}

setInterval(() => {
  // Cursor blink at 500ms.
  for (const s of sessions.values()) { s.term.blink = !s.term.blink; s.term._dirty = true; }
}, 500);

// ---- File tree ------------------------------------------------------------
const treeEl = $("#file-tree");
let currentRoot = null;

async function loadTree(path) {
  currentRoot = path;
  treeEl.innerHTML = "";
  const container = document.createElement("div");
  treeEl.appendChild(container);
  await renderChildren(container, path);
}

async function renderChildren(container, path) {
  let entries = [];
  try { entries = await invoke("list_directory", { path }); }
  catch (e) { return; }
  for (const entry of entries) {
    const row = document.createElement("div");
    row.className = "tree-row";
    const twisty = entry.is_dir ? "▸" : "";
    row.innerHTML = `<span class="twisty">${twisty}</span><span>${entry.is_dir ? "📁" : "📄"}</span><span>${escapeHtml(entry.name)}</span>`;
    const childWrap = document.createElement("div");
    childWrap.className = "tree-children";
    let expanded = false;
    row.onclick = async () => {
      document.querySelectorAll(".tree-row.selected").forEach((r) => r.classList.remove("selected"));
      row.classList.add("selected");
      if (entry.is_dir) {
        expanded = !expanded;
        row.querySelector(".twisty").textContent = expanded ? "▾" : "▸";
        childWrap.style.display = expanded ? "block" : "none";
        if (expanded && childWrap.childElementCount === 0) await renderChildren(childWrap, entry.path);
      } else {
        try { await navigator.clipboard.writeText(entry.path); } catch (_) {}
      }
    };
    container.appendChild(row);
    childWrap.style.display = "none";
    container.appendChild(childWrap);
  }
}

// ---- Status bar -----------------------------------------------------------
const cwdByTab = new Map();
const shellByTab = new Map();

function updateStatusForActive() {
  if (activeIndex < 0) return;
  const id = tabs[activeIndex].id;
  $("#status-cwd").textContent = "cwd: " + (cwdByTab.get(id) || "—");
  $("#status-shell").textContent = "shell: " + (shellByTab.get(id) || tabs[activeIndex].title);
}

function setUsage(stats) {
  const claude = $("#status-claude");
  const copilot = $("#status-copilot");
  claude.textContent = "Claude: " + stats.claude.display;
  claude.className = stats.claude.configured ? "" : "not-configured";
  copilot.textContent = "Copilot: " + stats.copilot.display;
  copilot.className = stats.copilot.configured ? "" : "not-configured";
}

// ---- Agent menu -----------------------------------------------------------
const agentBtn = $("#agent-btn");
const agentMenu = $("#agent-menu");
agentBtn.onclick = (e) => { e.stopPropagation(); agentMenu.classList.toggle("hidden"); };
document.addEventListener("click", () => agentMenu.classList.add("hidden"));
agentMenu.querySelectorAll(".menu-item").forEach((item) => {
  item.onclick = () => { agentMenu.classList.add("hidden"); launchAgent(item.dataset.agent); };
});

async function launchAgent(agent) {
  if (activeIndex < 0) return;
  const tab = tabs[activeIndex];
  try { await invoke("launch_agent", { tabId: tab.id, agent }); }
  catch (e) { console.error("launch_agent failed", e); }
}

// ---- Event wiring ---------------------------------------------------------
function wireEvents() {
  listen("terminal-output", (ev) => {
    const { tab_id, data } = ev.payload;
    const s = sessions.get(tab_id);
    if (s) s.term.write(b64ToBytes(data));
  });
  listen("cwd-changed", (ev) => {
    const { tab_id, path } = ev.payload;
    cwdByTab.set(tab_id, path);
    if (activeIndex >= 0 && tabs[activeIndex].id === tab_id) {
      updateStatusForActive();
      loadTree(path);
    }
  });
  listen("title-changed", (ev) => {
    const { tab_id, title } = ev.payload;
    const idx = tabs.findIndex((t) => t.id === tab_id);
    if (idx >= 0 && title) { tabs[idx].title = title; renderTabs(); }
  });
  listen("agent-started", (ev) => {
    const { tab_id, agent_session_id, agent } = ev.payload;
    const idx = tabs.findIndex((t) => t.id === tab_id);
    if (idx < 0) return;
    makePane(agent_session_id, "agent");
    tabs[idx].agentId = agent_session_id;
    if (idx === activeIndex) renderPanes();
  });
  listen("usage-updated", (ev) => setUsage(ev.payload));
  listen("config-changed", () => { /* could re-apply theme/font here */ });
}

// ---- Keyboard shortcuts ---------------------------------------------------
document.addEventListener("keydown", (e) => {
  const key = e.key.toLowerCase();
  if (e.ctrlKey && !e.shiftKey && key === "t") { e.preventDefault(); newTab(); }
  else if (e.ctrlKey && !e.shiftKey && key === "w") { e.preventDefault(); if (activeIndex >= 0) closeTab(activeIndex); }
  else if (e.ctrlKey && e.shiftKey && key === "a") { e.preventDefault(); launchAgent("claude"); }
});

$("#new-tab").onclick = () => newTab();
$("#refresh-files").onclick = () => { if (currentRoot) loadTree(currentRoot); };
window.addEventListener("resize", () => { if (activeIndex >= 0) { fitSession(tabs[activeIndex].id); if (tabs[activeIndex].agentId) fitSession(tabs[activeIndex].agentId); } });

function escapeHtml(s) {
  return String(s).replace(/[&<>]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;" }[c]));
}

// ---- Bootstrap ------------------------------------------------------------
async function init() {
  measureCell();
  wireEvents();
  renderLoop();

  // Populate shells (for status + default).
  try {
    const shells = await invoke("get_available_shells");
    const def = shells.find((s) => s.is_default);
    if (def) $("#status-shell").textContent = "shell: " + def.label;
  } catch (_) {}

  // Initial usage snapshot.
  invoke("get_usage_stats").then(setUsage).catch(() => {});

  // Initial file tree at home/cwd.
  loadTree(".").catch(() => {});

  await newTab();
}

window.addEventListener("DOMContentLoaded", init);
