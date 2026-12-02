//! The dump in two panes: hex with offsets, and the same bytes as text
//! (UTF-8). A click puts the cursor on a byte, a drag or Shift+click
//! selects; both panes always show the same selection.

use super::buffer::Selection;
use crate::{
    i18n::{Text, use_language},
    listener::{Direction, ROW, text_cells},
};
use dioxus::prelude::*;

fn class(at: usize, direction: Option<Direction>, chosen: Option<(usize, usize, usize)>) -> String {
    let mut class = String::from("b");
    match direction {
        Some(Direction::In) => class.push_str(" in"),
        Some(Direction::Out) => class.push_str(" out"),
        None => {}
    }
    if let Some((first, last, cursor)) = chosen {
        if (first..=last).contains(&at) {
            class.push_str(" sel");
        }
        if at == cursor {
            class.push_str(" cur");
        }
    }
    class
}

#[component]
pub(super) fn Dump(
    bytes: Vec<(u8, Option<Direction>)>,
    base: usize,
    source: Option<u64>,
    mut selection: Signal<Option<Selection>>,
    mut dragging: Signal<bool>,
) -> Element {
    let t = use_language();
    // The text pane decodes UTF-8 over the page's bytes, cell per byte.
    let raw: Vec<u8> = bytes.iter().map(|(b, _)| *b).collect();
    let text: Vec<(char, Option<Direction>)> = text_cells(&raw)
        .into_iter()
        .zip(bytes.iter().map(|(_, d)| *d))
        .collect();
    let chosen = (*selection.read()).filter(|s| s.source == source).map(|s| {
        let (first, last) = s.range();
        (first, last, s.head)
    });
    // One handler pair per byte; hex and ASCII cells share them.
    let mut press = move |at: usize, event: MouseEvent| {
        event.prevent_default();
        let current = selection.peek().filter(|s| s.source == source);
        selection.set(Some(match current {
            Some(s) if event.modifiers().shift() => Selection { head: at, ..s },
            _ => Selection::at(source, at),
        }));
        dragging.set(true);
    };
    let mut enter = move |at: usize| {
        // Read first: the guard must be gone before the write below.
        let current = selection.peek().filter(|s| s.source == source);
        if *dragging.peek()
            && let Some(s) = current
            && s.head != at
        {
            selection.set(Some(Selection { head: at, ..s }));
        }
    };

    rsx! {
        // Two panes side by side, scrolled together: their rows line up.
        div {
            class: "dump",
            onmouseup: move |_| dragging.set(false),
            onmouseleave: move |_| dragging.set(false),
            div { class: "dump-pane hex",
                div { class: "pane-title", "Hex" }
                for (row, cells) in bytes.chunks(ROW).enumerate() {
                    div { key: "{base + row * ROW}", class: "dump-row",
                        span { class: "dump-offset", {format!("{:08x}", base + row * ROW)} }
                        span { class: "dump-hex",
                            for (i, (byte, direction)) in cells.iter().copied().enumerate() {
                                span {
                                    key: "{i}",
                                    class: class(base + row * ROW + i, direction, chosen),
                                    onmousedown: move |e| press(base + row * ROW + i, e),
                                    onmouseenter: move |_| enter(base + row * ROW + i),
                                    {format!("{byte:02x}")}
                                }
                            }
                        }
                    }
                }
            }
            div { class: "dump-pane text",
                div { class: "pane-title", {t.text(Text::ListenerTextPane)} }
                for (row, cells) in text.chunks(ROW).enumerate() {
                    div { key: "{base + row * ROW}", class: "dump-row",
                        span { class: "dump-ascii",
                            for (i, (shown, direction)) in cells.iter().copied().enumerate() {
                                span {
                                    key: "{i}",
                                    class: class(base + row * ROW + i, direction, chosen),
                                    onmousedown: move |e| press(base + row * ROW + i, e),
                                    onmouseenter: move |_| enter(base + row * ROW + i),
                                    "{shown}"
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
