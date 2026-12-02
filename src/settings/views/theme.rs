use crate::settings::Theme;
use dioxus::prelude::*;

/// Sets `data-theme` from `mode` ("light", "dark", "time" or "system"). With
/// no choice the attribute is removed and the CSS follows the macOS
/// appearance live. Fixed text; `mode` is always one of the known codes.
const THEME_BODY: &str = r#"
const root = document.documentElement;
clearInterval(window.vantlyThemeTimer);
const apply = () => {
  if (mode === "light" || mode === "dark") root.dataset.theme = mode;
  else if (mode === "time") {
    const hour = new Date().getHours();
    root.dataset.theme = hour >= 7 && hour < 19 ? "light" : "dark";
  } else delete root.dataset.theme;
};
apply();
if (mode === "time") window.vantlyThemeTimer = setInterval(apply, 60000);
"#;

fn theme_mode(theme: Option<Theme>) -> &'static str {
    theme.map_or("system", Theme::code)
}

/// Applies the theme to the running page (after a change in the settings).
pub fn apply_theme(theme: Option<Theme>) {
    let mode = theme_mode(theme);
    document::eval(&format!("const mode = \"{mode}\";\n{THEME_BODY}"));
}

/// The same, as a `<script>` for the window's head: it runs before the first
/// paint, so the app never flashes the system theme at start.
pub fn theme_head(theme: Option<Theme>) -> String {
    let mode = theme_mode(theme);
    format!("<script>(() => {{\nconst mode = \"{mode}\";\n{THEME_BODY}}})();</script>")
}

/// Switches to the opposite of what is on screen and returns it ("light" or
/// "dark"). A circle grows from the button with the new theme inside it;
/// without View Transitions or with reduced motion it switches at once.
/// Fixed text only.
pub const TOGGLE_THEME_SCRIPT: &str = r#"
const root = document.documentElement;
const dark = root.dataset.theme
  ? root.dataset.theme === "dark"
  : matchMedia("(prefers-color-scheme: dark)").matches;
const next = dark ? "light" : "dark";
clearInterval(window.vantlyThemeTimer);
const apply = () => { root.dataset.theme = next; };
const button = document.getElementById("theme-toggle");
const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
if (!document.startViewTransition || still || !button) { apply(); return next; }
const box = button.getBoundingClientRect();
const x = box.left + box.width / 2;
const y = box.top + box.height / 2;
const r = Math.hypot(Math.max(x, innerWidth - x), Math.max(y, innerHeight - y));
document.startViewTransition(apply).ready.then(() => {
  root.animate(
    { clipPath: [`circle(0px at ${x}px ${y}px)`, `circle(${r}px at ${x}px ${y}px)`] },
    { duration: 550, easing: "ease-in-out", pseudoElement: "::view-transition-new(root)" },
  );
});
return next;
"#;

/// The theme on screen right now, as the page script sees it.
pub(super) const VISIBLE_THEME_SCRIPT: &str = r#"
const root = document.documentElement;
const dark = root.dataset.theme
  ? root.dataset.theme === "dark"
  : matchMedia("(prefers-color-scheme: dark)").matches;
return dark ? "dark" : "light";
"#;

pub fn theme_from_code(code: &str) -> Theme {
    if code == "dark" {
        Theme::Dark
    } else {
        Theme::Light
    }
}
