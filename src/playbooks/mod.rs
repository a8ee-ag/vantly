//! The "Playbooks" section: the list, import and export, and the editor
//! with Ansible hints. Storage lives in `vantly-core`; the editor is
//! CodeMirror 5, shipped inside the app (`assets/codemirror`) and working
//! offline.

pub mod installer;
pub mod ready;
pub mod runs;
pub mod views;

pub use vantly_core::playbooks::*;

const CSS: [&str; 3] = [
    include_str!("../../assets/codemirror/codemirror.css"),
    include_str!("../../assets/codemirror/show-hint.css"),
    include_str!("../../assets/codemirror/dialog.css"),
];
/// The editor first, then its mode and add-ons.
const JS: [&str; 6] = [
    include_str!("../../assets/codemirror/codemirror.js"),
    include_str!("../../assets/codemirror/yaml.js"),
    include_str!("../../assets/codemirror/show-hint.js"),
    include_str!("../../assets/codemirror/dialog.js"),
    include_str!("../../assets/codemirror/searchcursor.js"),
    include_str!("../../assets/codemirror/search.js"),
];

/// CodeMirror for the page head: loaded once, before any editor opens.
pub fn head() -> String {
    let mut head = String::new();
    for css in CSS {
        head.push_str(&format!("<style>{css}</style>"));
    }
    for js in JS {
        head.push_str(&format!("<script>{}</script>", ascii(js)));
    }
    head
}

/// Script text with every non-ASCII character written as `\uXXXX`. The
/// web view does not read the head as UTF-8: CodeMirror's no-break space
/// (`C2 A0`) turned into a visible `Â` on empty lines. In CodeMirror these
/// characters only occur inside string literals, where the escape is the
/// same character.
fn ascii(js: &str) -> String {
    let mut out = String::with_capacity(js.len());
    for c in js.chars() {
        if c.is_ascii() {
            out.push(c);
        } else {
            let mut units = [0u16; 2];
            for unit in c.encode_utf16(&mut units) {
                out.push_str(&format!("\\u{unit:04x}"));
            }
        }
    }
    out
}

#[cfg(test)]
#[path = "tests/head.rs"]
mod tests;
