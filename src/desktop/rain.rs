//! Falling symbols ("the Matrix"): a short burst while the language changes
//! and an endless rain behind the lock screen. One page script for both;
//! Rust passes only numbers and flags, never text, into it.

use crate::settings::LockSettings;

/// Drops per column for the language burst.
const BURST_PER_COLUMN: u32 = 3;

/// The language burst: about 2.8 s, sends "mid" at 1.3 s while the app is
/// completely covered; that is when the language switches. `eggs`: the
/// easter-egg words setting.
pub fn burst(eggs: bool) -> String {
    script("burst", 1.0, BURST_PER_COLUMN, eggs)
}

/// The lock screen rain, drawn into `#lock-rain` until it leaves the page.
pub fn lock(settings: LockSettings) -> String {
    script(
        "loop",
        settings.speed.factor(),
        settings.density.per_column(),
        settings.easter_eggs,
    )
}

/// Stops a running lock screen rain.
pub const STOP: &str = "window.vantlyRain = null;";

fn script(mode: &str, speed: f32, per_column: u32, eggs: bool) -> String {
    format!(
        "const options = {{ mode: \"{mode}\", speed: {speed}, perColumn: {per_column}, eggs: {eggs} }};\n{ENGINE}"
    )
}

const ENGINE: &str = r##"
const words = ["sudo", "rm -rf /", "42", "wake up", "follow the white rabbit", "there is no spoon"];
const burst = options.mode === "burst";
const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
const host = burst ? document.body : document.getElementById("lock-rain");
if (still || !host) { if (burst) dioxus.send("mid"); return; }
const token = {};
if (!burst) { window.vantlyRain = token; host.replaceChildren(); }
const css = getComputedStyle(document.documentElement);
const accent = css.getPropertyValue("--accent").trim() || "#2f6fde";
const bg = css.getPropertyValue("--bg").trim() || "#17191d";
const text = css.getPropertyValue("--text").trim() || "#e7e9ee";
const glyphs = "アイウエオカキクケコサシスセソタチツテトナニヌネノハヒフヘホマミムメモヤユヨラリルレロワン0123456789ABCDEFXYZабвгдежзиклмнопрстуфхцчшэюя";
const pick = () => Math.floor(Math.random() * glyphs.length);
const size = 14, trail = 22, dpr = devicePixelRatio || 1;
const font = `${size}px ui-monospace, Menlo, monospace`;
// Every glyph is drawn once, in the head colour and in the trail colour; a
// frame only copies cells from here. Thousands of fillText calls a frame
// were the battery cost of a lock screen left on for hours.
const cell = size + 4, atlasCols = 32, atlasRows = Math.ceil(glyphs.length / atlasCols);
const atlas = document.createElement("canvas");
atlas.width = atlasCols * cell * dpr;
atlas.height = atlasRows * 2 * cell * dpr;
const paint = atlas.getContext("2d");
paint.setTransform(dpr, 0, 0, dpr, 0, 0);
paint.font = font;
paint.textBaseline = "top";
for (let i = 0; i < glyphs.length; i++) {
  const x = (i % atlasCols) * cell, y = Math.floor(i / atlasCols) * cell;
  paint.fillStyle = text;
  paint.fillText(glyphs[i], x, y);
  paint.fillStyle = accent;
  paint.fillText(glyphs[i], x, y + atlasRows * cell);
}
const canvas = document.createElement("canvas");
Object.assign(canvas.style, burst
  ? { position: "fixed", inset: "0", pointerEvents: "none", zIndex: "9999" }
  : { position: "absolute", inset: "0", pointerEvents: "none" });
host.appendChild(canvas);
const ctx = canvas.getContext("2d");
const stamp = (glyph, head, x, y) => {
  const row = Math.floor(glyph / atlasCols) + (head ? 0 : atlasRows);
  ctx.drawImage(atlas, (glyph % atlasCols) * cell * dpr, row * cell * dpr, cell * dpr, cell * dpr, x, y, cell, cell);
};
let w = 0, h = 0, cols = 0, drops = [];
// Most drops fall from above the top; some start on screen. A tail only
// grows below where its drop started, so nothing appears cut out.
const spawn = (col, onScreen) => {
  const y = onScreen ? Math.random() * h * 0.7 : -Math.random() * h * 0.5;
  return { col, y, start: y, speed: (260 + Math.random() * 420) * options.speed };
};
const fit = () => {
  const box = burst ? { width: innerWidth, height: innerHeight } : host.getBoundingClientRect();
  if (box.width === w && box.height === h) return;
  w = box.width; h = box.height;
  canvas.width = w * dpr; canvas.height = h * dpr;
  canvas.style.width = w + "px"; canvas.style.height = h + "px";
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.font = font;
  ctx.textBaseline = "top";
  cols = Math.ceil(w / size);
  drops = Array.from({ length: cols * options.perColumn }, (_, n) => spawn(n % cols, n % 3 === 0));
};
fit();
const egg = (at, length, word = words[Math.floor(Math.random() * words.length)]) => {
  return {
    word, at, length,
    x: Math.random() * Math.max(0, w - word.length * size * 0.62),
    y: size * 2 + Math.random() * Math.max(0, h - size * 4),
  };
};
// Burst: zero to three different words. Loop: one now and then. Both only
// with the easter-egg setting on.
let eggs = burst && options.eggs
  ? words.map((word) => ({ word, key: Math.random() }))
      .sort((a, b) => a.key - b.key)
      .slice(0, Math.floor(Math.random() * 4))
      .map(({ word }) => egg(300 + Math.random() * 1700, 700, word))
  : [];
let nextEgg = 10000 + Math.random() * 10000;
const total = 2800, mid = 1300, start = performance.now();
// The lock screen rain runs for hours: at most about 60 frames a second
// (a 60 Hz display draws every frame, a 120 Hz one every second), none while
// hidden. 20 a second looked choppy; the glyph atlas keeps a frame cheap.
const step = burst ? 0 : 14;
let last = start, sent = false;
await new Promise((done) => {
  const frame = (now) => {
    if (!burst && (window.vantlyRain !== token || !host.isConnected)) { canvas.remove(); done(); return; }
    if (!burst && (document.hidden || now - last < step)) { requestAnimationFrame(frame); return; }
    // Time since the last DRAWN frame: the same speed at any refresh rate.
    // Capped, so a long pause (hidden window) does not jump the drops.
    const dt = Math.min(100, now - last) / 1000;
    last = now;
    const t = now - start;
    if (!burst) fit();
    if (burst && !sent && t >= mid) { sent = true; dioxus.send("mid"); }
    const density = burst
      ? (t < 250 ? t / 250 : t < 2200 ? 1 : Math.max(0, 1 - (t - 2200) / (total - 2200)))
      : Math.min(1, t / 600);
    ctx.clearRect(0, 0, w, h);
    if (burst) {
      // Covers the app completely from 1.1 s to 1.5 s, around the switch.
      const veil = t < mid - 200 ? t / (mid - 200) : t < mid + 200 ? 1 : Math.max(0, 1 - (t - mid - 200) / (total - mid - 200));
      ctx.globalAlpha = veil;
      ctx.fillStyle = bg;
      ctx.fillRect(0, 0, w, h);
    }
    for (let n = 0; n < drops.length; n++) {
      const drop = drops[n];
      drop.y += drop.speed * dt;
      if (drop.y - trail * size > h) drops[n] = spawn(drop.col, false);
      for (let k = 0; k < trail; k++) {
        const y = drop.y - k * size;
        if (y < drop.start || y < -size || y > h) continue;
        ctx.globalAlpha = density * (k === 0 ? 1 : 0.9 * (1 - k / trail));
        stamp(pick(), k === 0, drop.col * size, y);
      }
    }
    if (!burst && options.eggs && t >= nextEgg) {
      eggs = [egg(t, 1600)];
      nextEgg = t + 10000 + Math.random() * 10000;
    }
    for (const e of eggs) {
      const age = t - e.at;
      if (age < 0 || age > e.length) continue;
      ctx.globalAlpha = Math.sin((Math.PI * age) / e.length);
      ctx.shadowColor = accent;
      ctx.shadowBlur = 14;
      ctx.fillStyle = text;
      ctx.fillText(e.word, e.x, e.y);
      ctx.shadowBlur = 0;
    }
    ctx.globalAlpha = 1;
    if (!burst || t < total) requestAnimationFrame(frame);
    else { canvas.remove(); done(); }
  };
  requestAnimationFrame(frame);
});
"##;

#[cfg(test)]
#[path = "tests/rain.rs"]
mod tests;
