//! Scripts run in the page: the xterm.js loop, the panel resizer, focus and
//! disposal. Fixed text; values come in only as JSON or known constants.

use dioxus::prelude::*;

/// Opens xterm.js in `#term-<id>`, reports its size and keystrokes, and
/// writes whatever Rust sends. `window.vantlyTerms` lets tabs focus it;
/// `window.vantlyStops` ends it: the loop stops waiting, the observer goes,
/// and the terminal with its scrollback is disposed, so nothing a session
/// printed (`cat .env`) stays in the page after a tab closes or the app locks.
/// The script is fixed text plus a JSON-encoded id; terminal data never
/// becomes code, it only travels through `send`/`recv` as JSON.
pub(super) fn script(id: &str) -> String {
    let id = serde_json::to_string(id).unwrap_or_default();
    format!(
        r##"
const id = {id};
let el = null;
while (!(el = document.getElementById("term-" + id))) {{
  await new Promise(r => requestAnimationFrame(r));
}}
const term = new Terminal({{
  cursorBlink: true,
  fontFamily: 'ui-monospace, "SF Mono", Menlo, monospace',
  fontSize: 13,
  scrollback: 5000,
  macOptionIsMeta: true,
  // OSC 8 links: the default confirm() + window.open() does nothing in the
  // app's web view. Rust checks the link and answers with "open".
  linkHandler: {{
    allowNonHttpProtocols: false,
    activate: (_event, url) => {{ if (/^https?:\/\//i.test(url)) dioxus.send({{ type: "link", url }}); }},
  }},
  theme: {{ background: "#14161a", foreground: "#e7e9ee", cursor: "#e7e9ee", selectionBackground: "#3a4150" }},
}});
const fit = new FitAddon.FitAddon();
term.loadAddon(fit);
term.open(el);
(window.vantlyTerms ??= {{}})[id] = term;
try {{ fit.fit(); }} catch (_) {{}}
dioxus.send({{ type: "size", cols: term.cols, rows: term.rows }});
term.onData(data => dioxus.send({{ type: "input", data }}));
// One character per byte (0-255); sent as numbers so no byte is re-encoded.
term.onBinary(data => dioxus.send({{ type: "binary", data: Array.from(data, c => c.charCodeAt(0) & 255) }}));
term.onResize(({{ cols, rows }}) => dioxus.send({{ type: "size", cols, rows }}));
const observer = new ResizeObserver(() => {{ try {{ fit.fit(); }} catch (_) {{}} }});
observer.observe(el);
const STOP = {{}};
let stop;
const stopped = new Promise(r => (stop = () => r(STOP)));
((window.vantlyStops ??= {{}})[id] ??= new Set()).add(stop);
term.focus();
while (true) {{
  const m = await Promise.race([dioxus.recv(), stopped]);
  if (m === STOP) break;
  if (m.type === "out") term.write(m.data, () => dioxus.send({{ type: "ack" }}));
  else if (m.type === "note") term.write(m.data);
  else if (m.type === "clear") term.write("", () => term.clear());
  else if (m.type === "open" && /^https?:\/\//i.test(m.url)) window.location.assign(m.url);
}}
observer.disconnect();
term.clear();
term.dispose();
// Only this instance's entries: a reopened tab may already have new ones.
if (window.vantlyTerms[id] === term) delete window.vantlyTerms[id];
window.vantlyStops[id]?.delete(stop);
"##
    )
}

/// Follows the mouse until release, resizing the panel live, then reports
/// the final size in pixels. Fixed text plus a known mode only.
pub(super) fn resize_script(vertical: bool) -> String {
    let mode = if vertical { "bottom" } else { "right" };
    format!(
        r#"
const mode = "{mode}";
const panel = document.querySelector(".terminal-panel");
const stage = panel.parentElement;
const cursor = mode === "bottom" ? "resizing-row" : "resizing-col";
document.body.classList.add(cursor);
let size = mode === "bottom" ? panel.offsetHeight : panel.offsetWidth;
const move = (e) => {{
  const r = stage.getBoundingClientRect();
  const wanted = mode === "bottom" ? r.bottom - e.clientY : r.right - e.clientX;
  const limit = (mode === "bottom" ? r.height : r.width) - 120;
  size = Math.round(Math.max(120, Math.min(wanted, limit)));
  panel.style[mode === "bottom" ? "height" : "width"] = size + "px";
}};
await new Promise(resolve => {{
  const up = () => {{
    document.removeEventListener("mousemove", move);
    document.removeEventListener("mouseup", up);
    resolve();
  }};
  document.addEventListener("mousemove", move);
  document.addEventListener("mouseup", up);
}});
document.body.classList.remove(cursor);
dioxus.send(size);
"#
    )
}

pub(super) fn focus(id: &str) {
    let id = serde_json::to_string(id).unwrap_or_default();
    document::eval(&format!("window.vantlyTerms?.[{id}]?.focus();"));
}

/// Ends one terminal's script (see `script`).
pub(super) fn dispose(id: &str) {
    let id = serde_json::to_string(id).unwrap_or_default();
    document::eval(&format!(
        "for (const stop of window.vantlyStops?.[{id}] ?? []) stop(); window.vantlyStops?.[{id}]?.clear();"
    ));
}

/// Ends every terminal: the root runs it on lock, in case any view missed
/// its own `use_drop`.
pub const DISPOSE_ALL: &str = "for (const set of Object.values(window.vantlyStops ?? {})) { for (const stop of set) stop(); set.clear(); }";
