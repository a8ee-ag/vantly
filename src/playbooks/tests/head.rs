use super::{ascii, head};

#[test]
fn the_editor_scripts_reach_the_page_as_plain_ascii() {
    assert_eq!(ascii("a\u{a0}b"), "a\\u00a0b");
    assert_eq!(ascii("\u{200b}•"), "\\u200b\\u2022");
    // Outside the basic plane: a surrogate pair, as JS strings hold it.
    assert_eq!(ascii("🙂"), "\\ud83d\\ude42");
    let page = head();
    let scripts: String = page.split("<script>").skip(1).collect();
    assert!(scripts.is_ascii());
    assert!(
        scripts.contains("\\u00a0"),
        "CodeMirror's no-break space is kept, escaped"
    );
}
