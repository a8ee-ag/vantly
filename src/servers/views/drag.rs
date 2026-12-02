//! Reordering the list by dragging a row's grip: the page script moves the
//! row and reports the new order on release.

/// Drags row `id` with the mouse: the row follows the cursor, the others
/// slide aside. On release it settles, sends the new order of ids (or null if
/// unchanged), and clears its transforms only once the list is re-rendered,
/// so nothing jumps. Fixed text plus a hex id and a number only.
pub(super) fn drag_script(id: &str, start_y: f64) -> String {
    let id = serde_json::to_string(id).unwrap_or_default();
    format!(
        r#"
const id = {id};
const startY = {start_y};
const list = document.querySelector(".server-list");
const rows = [...list.children].filter(el => el.dataset.id);
const from = rows.findIndex(r => r.dataset.id === id);
if (from < 0) return null;
const dragged = rows[from];
const boxes = rows.map(r => r.getBoundingClientRect());
const gap = rows.length > 1 ? boxes[1].top - boxes[0].bottom : 0;
const step = boxes[from].height + gap;
const mids = boxes.map(b => b.top + b.height / 2);
list.classList.add("sorting");
dragged.classList.add("dragging");
rows.forEach(r => {{ if (r !== dragged) r.style.transition = "transform 160ms ease"; }});
let to = from;
const move = (e) => {{
  const dy = Math.max(boxes[0].top - boxes[from].top, Math.min(e.clientY - startY, boxes[rows.length - 1].bottom - boxes[from].bottom));
  dragged.style.transform = `translateY(${{dy}}px)`;
  const center = mids[from] + dy;
  to = from;
  for (let i = 0; i < rows.length; i++) {{
    if (i < from && center < mids[i]) {{ to = i; break; }}
  }}
  for (let i = rows.length - 1; i > from; i--) {{
    if (center > mids[i]) {{ to = i; break; }}
  }}
  rows.forEach((r, i) => {{
    if (r === dragged) return;
    let shift = 0;
    if (from < to && i > from && i <= to) shift = -step;
    if (to < from && i >= to && i < from) shift = step;
    r.style.transform = shift ? `translateY(${{shift}}px)` : "";
  }});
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
let settle = 0;
if (from < to) for (let i = from + 1; i <= to; i++) settle += boxes[i].height + gap;
if (to < from) for (let i = to; i < from; i++) settle -= boxes[i].height + gap;
dragged.style.transition = "transform 160ms ease";
dragged.style.transform = `translateY(${{settle}}px)`;
await new Promise(r => setTimeout(r, 170));
const reset = () => {{
  rows.forEach(r => {{ r.style.transition = "none"; r.style.transform = ""; }});
  list.classList.remove("sorting");
  dragged.classList.remove("dragging");
  requestAnimationFrame(() => rows.forEach(r => {{ r.style.transition = ""; }}));
}};
if (to === from) {{ reset(); return null; }}
const order = rows.map(r => r.dataset.id);
order.splice(to, 0, order.splice(from, 1)[0]);
const observer = new MutationObserver(() => {{ observer.disconnect(); reset(); }});
observer.observe(list, {{ childList: true }});
setTimeout(() => {{ observer.disconnect(); reset(); }}, 400);
return order;
"#
    )
}
