/* A compact VT/ANSI terminal emulator that renders raw PTY bytes to the DOM.
 *
 * This is the canvas-fallback renderer described in CLAUDE.md / NOTES.md: the
 * GPU path (ares-render) cannot composite under the WebView, so the frontend
 * interprets the byte stream itself. It supports printable UTF-8 text, the
 * common C0 controls, CSI cursor/erase/SGR sequences, and consumes OSC. */

const NAMED = {
  black: "#45475a", red: "#f38ba8", green: "#a6e3a1", yellow: "#f9e2af",
  blue: "#89b4fa", magenta: "#f5c2e7", cyan: "#94e2d5", white: "#bac2de",
  brblack: "#585b70", brred: "#f38ba8", brgreen: "#a6e3a1", bryellow: "#f9e2af",
  brblue: "#89b4fa", brmagenta: "#f5c2e7", brcyan: "#94e2d5", brwhite: "#a6adc8",
};
const ANSI16 = [
  NAMED.black, NAMED.red, NAMED.green, NAMED.yellow, NAMED.blue, NAMED.magenta,
  NAMED.cyan, NAMED.white, NAMED.brblack, NAMED.brred, NAMED.brgreen,
  NAMED.bryellow, NAMED.brblue, NAMED.brmagenta, NAMED.brcyan, NAMED.brwhite,
];

function xterm256(i) {
  if (i < 16) return ANSI16[i];
  if (i >= 232) { const v = 8 + (i - 232) * 10; return rgb(v, v, v); }
  i -= 16;
  const conv = (v) => (v === 0 ? 0 : 55 + v * 40);
  return rgb(conv(Math.floor(i / 36)), conv(Math.floor((i % 36) / 6)), conv(i % 6));
}
function rgb(r, g, b) { return `rgb(${r},${g},${b})`; }

function defaultStyle() {
  return { fg: null, bg: null, bold: false, italic: false, underline: false, inverse: false, dim: false };
}

class Terminal {
  constructor(cols = 80, rows = 24) {
    this.cols = cols;
    this.rows = rows;
    this.style = defaultStyle();
    this.cursor = { x: 0, y: 0 };
    this.saved = null;
    this.cursorVisible = true;
    this.blink = true;
    this.focused = false;
    this.state = "ground";
    this.csi = "";
    this.decoder = new TextDecoder("utf-8", { fatal: false });
    this._dirty = false;
    this.reset();
  }

  reset() {
    this.cells = [];
    for (let y = 0; y < this.rows; y++) this.cells.push(this.blankRow());
    this.cursor = { x: 0, y: 0 };
  }
  blankRow() {
    const r = [];
    for (let x = 0; x < this.cols; x++) r.push({ ch: " ", style: defaultStyle() });
    return r;
  }

  /* Feed raw bytes (Uint8Array). */
  write(bytes) {
    const str = this.decoder.decode(bytes, { stream: true });
    for (const ch of str) this.feedChar(ch);
    this._dirty = true;
  }

  feedChar(ch) {
    const code = ch.codePointAt(0);
    switch (this.state) {
      case "ground": return this.ground(ch, code);
      case "esc": return this.esc(ch);
      case "csi": return this.csiCollect(ch, code);
      case "osc": return this.oscCollect(ch);
      case "charset": this.state = "ground"; return;
    }
  }

  ground(ch, code) {
    if (code === 0x1b) { this.state = "esc"; this.csi = ""; return; }
    if (ch === "\r") { this.cursor.x = 0; return; }
    if (ch === "\n" || code === 0x0b || code === 0x0c) { this.lineFeed(); return; }
    if (code === 0x08) { this.cursor.x = Math.max(0, this.cursor.x - 1); return; }
    if (ch === "\t") { this.cursor.x = Math.min(this.cols - 1, (Math.floor(this.cursor.x / 8) + 1) * 8); return; }
    if (code === 0x07) return; // bell
    if (code < 0x20) return;   // other controls ignored
    this.putChar(ch);
  }

  esc(ch) {
    switch (ch) {
      case "[": this.state = "csi"; this.csi = ""; return;
      case "]": this.state = "osc"; this.csi = ""; return;
      case "(": case ")": case "*": case "+": this.state = "charset"; return;
      case "M": this.reverseLineFeed(); this.state = "ground"; return;
      case "7": this.saved = { x: this.cursor.x, y: this.cursor.y, style: { ...this.style } }; this.state = "ground"; return;
      case "8": if (this.saved) { this.cursor.x = this.saved.x; this.cursor.y = this.saved.y; this.style = { ...this.saved.style }; } this.state = "ground"; return;
      default: this.state = "ground"; return;
    }
  }

  csiCollect(ch, code) {
    if (code >= 0x40 && code <= 0x7e) { this.dispatchCsi(ch); this.state = "ground"; return; }
    this.csi += ch;
  }

  oscCollect(ch) {
    const code = ch.codePointAt(0);
    if (code === 0x07) { this.state = "ground"; return; }           // BEL
    if (code === 0x1b) { this.state = "osc_st"; return; }            // maybe ST
    if (this.state === "osc_st") { this.state = "ground"; return; }
  }

  dispatchCsi(final) {
    let buf = this.csi;
    const priv = buf.startsWith("?");
    if (priv) buf = buf.slice(1);
    const params = buf.split(";").map((p) => (p === "" ? 0 : parseInt(p, 10)));
    const p0 = params[0] || 0;
    const n = (d) => (params[0] ? params[0] : d);

    switch (final) {
      case "A": this.cursor.y = Math.max(0, this.cursor.y - n(1)); break;
      case "B": this.cursor.y = Math.min(this.rows - 1, this.cursor.y + n(1)); break;
      case "C": this.cursor.x = Math.min(this.cols - 1, this.cursor.x + n(1)); break;
      case "D": this.cursor.x = Math.max(0, this.cursor.x - n(1)); break;
      case "E": this.cursor.x = 0; this.cursor.y = Math.min(this.rows - 1, this.cursor.y + n(1)); break;
      case "F": this.cursor.x = 0; this.cursor.y = Math.max(0, this.cursor.y - n(1)); break;
      case "G": case "`": this.cursor.x = Math.min(this.cols - 1, Math.max(0, n(1) - 1)); break;
      case "d": this.cursor.y = Math.min(this.rows - 1, Math.max(0, n(1) - 1)); break;
      case "H": case "f": {
        this.cursor.y = Math.min(this.rows - 1, Math.max(0, (params[0] || 1) - 1));
        this.cursor.x = Math.min(this.cols - 1, Math.max(0, (params[1] || 1) - 1));
        break;
      }
      case "J": this.eraseDisplay(p0); break;
      case "K": this.eraseLine(p0); break;
      case "m": this.sgr(params); break;
      case "P": this.deleteChars(n(1)); break;
      case "@": this.insertBlanks(n(1)); break;
      case "L": this.insertLines(n(1)); break;
      case "M": this.deleteLines(n(1)); break;
      case "h": if (priv && p0 === 25) this.cursorVisible = true; break;
      case "l": if (priv && p0 === 25) this.cursorVisible = false; break;
      case "s": this.saved = { x: this.cursor.x, y: this.cursor.y, style: { ...this.style } }; break;
      case "u": if (this.saved) { this.cursor.x = this.saved.x; this.cursor.y = this.saved.y; } break;
      default: break;
    }
  }

  sgr(params) {
    if (params.length === 0) params = [0];
    for (let i = 0; i < params.length; i++) {
      const p = params[i];
      if (p === 0) this.style = defaultStyle();
      else if (p === 1) this.style.bold = true;
      else if (p === 2) this.style.dim = true;
      else if (p === 3) this.style.italic = true;
      else if (p === 4) this.style.underline = true;
      else if (p === 7) this.style.inverse = true;
      else if (p === 22) { this.style.bold = false; this.style.dim = false; }
      else if (p === 23) this.style.italic = false;
      else if (p === 24) this.style.underline = false;
      else if (p === 27) this.style.inverse = false;
      else if (p >= 30 && p <= 37) this.style.fg = ANSI16[p - 30];
      else if (p === 39) this.style.fg = null;
      else if (p >= 40 && p <= 47) this.style.bg = ANSI16[p - 40];
      else if (p === 49) this.style.bg = null;
      else if (p >= 90 && p <= 97) this.style.fg = ANSI16[p - 90 + 8];
      else if (p >= 100 && p <= 107) this.style.bg = ANSI16[p - 100 + 8];
      else if (p === 38 || p === 48) {
        const isFg = p === 38;
        const mode = params[i + 1];
        if (mode === 5) { const c = xterm256(params[i + 2] || 0); isFg ? (this.style.fg = c) : (this.style.bg = c); i += 2; }
        else if (mode === 2) { const c = rgb(params[i + 2] || 0, params[i + 3] || 0, params[i + 4] || 0); isFg ? (this.style.fg = c) : (this.style.bg = c); i += 4; }
      }
    }
  }

  putChar(ch) {
    if (this.cursor.x >= this.cols) { this.cursor.x = 0; this.lineFeed(); }
    this.cells[this.cursor.y][this.cursor.x] = { ch, style: { ...this.style } };
    this.cursor.x++;
  }

  lineFeed() {
    if (this.cursor.y < this.rows - 1) this.cursor.y++;
    else { this.cells.shift(); this.cells.push(this.blankRow()); }
  }
  reverseLineFeed() {
    if (this.cursor.y > 0) this.cursor.y--;
    else { this.cells.pop(); this.cells.unshift(this.blankRow()); }
  }

  eraseLine(mode) {
    const row = this.cells[this.cursor.y];
    const blank = () => ({ ch: " ", style: defaultStyle() });
    if (mode === 0) for (let x = this.cursor.x; x < this.cols; x++) row[x] = blank();
    else if (mode === 1) for (let x = 0; x <= this.cursor.x; x++) row[x] = blank();
    else for (let x = 0; x < this.cols; x++) row[x] = blank();
  }
  eraseDisplay(mode) {
    if (mode === 0) { this.eraseLine(0); for (let y = this.cursor.y + 1; y < this.rows; y++) this.cells[y] = this.blankRow(); }
    else if (mode === 1) { this.eraseLine(1); for (let y = 0; y < this.cursor.y; y++) this.cells[y] = this.blankRow(); }
    else { for (let y = 0; y < this.rows; y++) this.cells[y] = this.blankRow(); this.cursor = { x: 0, y: 0 }; }
  }

  deleteChars(n) {
    const row = this.cells[this.cursor.y];
    for (let k = 0; k < n; k++) { row.splice(this.cursor.x, 1); row.push({ ch: " ", style: defaultStyle() }); }
  }
  insertBlanks(n) {
    const row = this.cells[this.cursor.y];
    for (let k = 0; k < n; k++) { row.splice(this.cursor.x, 0, { ch: " ", style: defaultStyle() }); row.pop(); }
  }
  insertLines(n) {
    for (let k = 0; k < n; k++) { this.cells.splice(this.cursor.y, 0, this.blankRow()); this.cells.splice(this.rows, 1); }
  }
  deleteLines(n) {
    for (let k = 0; k < n; k++) { this.cells.splice(this.cursor.y, 1); this.cells.splice(this.rows - 1, 0, this.blankRow()); }
  }

  resize(cols, rows) {
    cols = Math.max(1, cols); rows = Math.max(1, rows);
    const old = this.cells;
    const newCells = [];
    for (let y = 0; y < rows; y++) {
      const r = [];
      const src = old[y];
      for (let x = 0; x < cols; x++) {
        r.push(src && src[x] ? src[x] : { ch: " ", style: defaultStyle() });
      }
      newCells.push(r);
    }
    this.cols = cols; this.rows = rows;
    this.cells = newCells;
    this.cursor.x = Math.min(this.cursor.x, cols - 1);
    this.cursor.y = Math.min(this.cursor.y, rows - 1);
    this._dirty = true;
  }

  styleToCss(s) {
    let fg = s.fg, bg = s.bg;
    if (s.inverse) { const t = fg || "var(--bg)"; fg = bg || "var(--fg)"; bg = t; }
    let css = "";
    if (fg) css += `color:${fg};`;
    if (bg) css += `background:${bg};`;
    if (s.bold) css += "font-weight:700;";
    if (s.italic) css += "font-style:italic;";
    if (s.underline) css += "text-decoration:underline;";
    if (s.dim) css += "opacity:0.7;";
    return css;
  }

  /* Render into a DOM element as rows of styled spans. */
  render(el) {
    const showCursor = this.cursorVisible && this.blink;
    const cx = this.cursor.x, cy = this.cursor.y;
    let html = "";
    for (let y = 0; y < this.rows; y++) {
      const row = this.cells[y];
      html += '<span class="row">';
      let run = "", runStyle = "", runIsCursor = false;
      const flush = () => {
        if (run === "") return;
        const cls = runIsCursor ? (this.focused ? "cursor" : "cursor hollow") : "";
        html += `<span class="${cls}" style="${runStyle}">${escapeHtml(run)}</span>`;
        run = "";
      };
      for (let x = 0; x < this.cols; x++) {
        const cell = row[x];
        const isCursor = showCursor && y === cy && x === cx;
        const st = this.styleToCss(cell.style);
        if (st !== runStyle || isCursor || runIsCursor) { flush(); runStyle = st; runIsCursor = isCursor; }
        run += cell.ch;
      }
      flush();
      html += "</span>";
    }
    el.innerHTML = html;
  }
}

function escapeHtml(s) {
  return s.replace(/[&<>]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;" }[c]));
}

window.Terminal = Terminal;
