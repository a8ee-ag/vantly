// The playbook editor in the page; see `script.rs`. Fixed text: the id is
// prepended as JSON, everything else arrives as JSON messages.
let el = null;
while (!(el = document.getElementById("playbook-editor-" + id))) {
  await new Promise(r => requestAnimationFrame(r));
}
dioxus.send({ type: "loaded" });
const init = await dioxus.recv();
const TASK_LISTS = new Set(["tasks", "pre_tasks", "post_tasks", "handlers", "block", "rescue", "always"]);
let modules = [];
let known = new Set();
const params = new Map();
const waiting = new Map();
let dirty = false;

const keyIndent = (text) => {
  const m = text.match(/^(\s*)(- )?/);
  return m[1].length + (m[2] ? 2 : 0);
};
const keyOf = (text) => (text.match(/^\s*(?:- )?([\w.]+):/) || [])[1] || null;
// The key of the nearest line above with less indent: what `indent` is inside.
const parentKey = (line, indent) => {
  for (let l = line - 1; l >= 0; l--) {
    const text = cm.getLine(l);
    const trimmed = text.trim();
    if (!trimmed || trimmed.startsWith("#") || trimmed === "---") continue;
    if (keyIndent(text) < indent) return keyOf(text);
  }
  return null;
};
const moduleName = (key) => {
  if (!key) return null;
  if (known.has(key)) return key;
  if (known.has("ansible.builtin." + key)) return "ansible.builtin." + key;
  return null;
};
const item = (name, note, text, required) => ({
  text,
  displayText: name,
  className: required ? "hint-required" : "",
  render: (node, _self, data) => {
    node.append(data.displayText);
    if (note) {
      const span = document.createElement("span");
      span.className = "hint-note";
      span.textContent = note;
      node.append(span);
    }
  },
});
const pick = (list, word) => {
  const w = word.toLowerCase();
  const starts = [], inside = [];
  for (const entry of list) {
    const name = entry.displayText.toLowerCase();
    const short = name.slice(name.lastIndexOf(".") + 1);
    if (name.startsWith(w) || short.startsWith(w)) starts.push(entry);
    else if (w && name.includes(w)) inside.push(entry);
    if (starts.length >= 80) break;
  }
  return starts.concat(inside).slice(0, 80);
};
const withParams = (module, done) => {
  if (params.has(module)) return done(params.get(module));
  if (!waiting.has(module)) {
    waiting.set(module, []);
    dioxus.send({ type: "params", module });
  }
  waiting.get(module).push(() => done(params.get(module)));
};

function hint(cm, callback) {
  const cur = cm.getCursor();
  const before = cm.getLine(cur.line).slice(0, cur.ch);
  const value = before.match(/^(\s*)(- )?([\w.]+):\s+([\w.\-\/]*)$/);
  if (value) {
    const indent = value[1].length + (value[2] ? 2 : 0);
    const module = moduleName(parentKey(cur.line, indent));
    if (!module) return callback(null);
    return withParams(module, (list) => {
      const p = (list || []).find(p => p.n === value[3]);
      if (!p || !p.c.length) return callback(null);
      const word = value[4];
      const choices = p.c.filter(c => c.toLowerCase().startsWith(word.toLowerCase())).map(c => item(c, "", c, false));
      callback({ list: choices, from: CodeMirror.Pos(cur.line, cur.ch - word.length), to: cur });
    });
  }
  const key = before.match(/^(\s*)(- )?([\w.]*)$/);
  if (!key) return callback(null);
  const indent = key[1].length + (key[2] ? 2 : 0);
  const word = key[3];
  const from = CodeMirror.Pos(cur.line, cur.ch - word.length);
  const parent = parentKey(cur.line, indent);
  const done = (list) => callback(list.length ? { list, from, to: cur } : null);
  const module = moduleName(parent);
  if (module) {
    return withParams(module, (list) => done(pick((list || []).map(p => item(p.n, p.d, p.n + ": ", p.r)), word)));
  }
  if (parent === null) {
    return done(pick(init.play.map(k => item(k, "", k + ": ", false)), word));
  }
  if (TASK_LISTS.has(parent)) {
    const words = init.task.map(k => item(k, "", k + ": ", false));
    const mods = modules.map(([name, note]) => item(name, note, name + ":", false));
    return done(pick(words.concat(mods), word));
  }
  return callback(null);
}
hint.async = true;

const cm = CodeMirror(el, {
  value: init.text,
  mode: "yaml",
  lineNumbers: true,
  indentUnit: 2,
  tabSize: 2,
  indentWithTabs: false,
  phrases: init.phrases,
  extraKeys: {
    "Tab": c => c.somethingSelected() ? c.indentSelection("add") : c.replaceSelection("  ", "end"),
    "Shift-Tab": c => c.indentSelection("subtract"),
    "Ctrl-Space": c => c.showHint(),
    "Cmd-S": c => dioxus.send({ type: "text", text: c.getValue(), save: true }),
    "Cmd-F": "findPersistent",
  },
  hintOptions: { hint, completeSingle: false },
});
cm.on("change", () => {
  if (!dirty) {
    dirty = true;
    dioxus.send({ type: "changed" });
  }
});
cm.on("inputRead", (c, change) => {
  if (/^[A-Za-z_]$/.test(change.text[0] || "")) c.showHint();
});
cm.focus();

let marked = null;
const STOP = {};
let stop;
const stopped = new Promise(r => (stop = () => r(STOP)));
((window.vantlyEditorStops ??= {})[id] ??= new Set()).add(stop);
while (true) {
  const m = await Promise.race([dioxus.recv(), stopped]);
  if (m === STOP) break;
  if (m.type === "modules") {
    modules = m.list;
    known = new Set(m.list.map(x => x[0]));
  } else if (m.type === "params") {
    params.set(m.module, m.list);
    for (const done of waiting.get(m.module) || []) done();
    waiting.delete(m.module);
  } else if (m.type === "get") {
    dioxus.send({ type: "text", text: cm.getValue(), save: true });
  } else if (m.type === "saved") {
    dirty = false;
  } else if (m.type === "mark") {
    if (marked !== null) cm.removeLineClass(marked, "background", "cm-error-line");
    marked = null;
    if (m.line > 0 && m.line <= cm.lineCount()) {
      marked = m.line - 1;
      cm.addLineClass(marked, "background", "cm-error-line");
      cm.scrollIntoView({ line: marked, ch: 0 }, 80);
    }
  }
}
el.replaceChildren();
window.vantlyEditorStops[id]?.delete(stop);
