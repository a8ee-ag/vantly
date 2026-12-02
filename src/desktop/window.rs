//! Native window configuration.

use crate::{
    i18n::{Language, Text},
    settings::{self, views::theme_head},
};
use dioxus::desktop::{Config, LogicalSize, WindowBuilder};

pub fn config() -> Config {
    // Read again by the app; here only for what must exist before the first
    // paint (theme) or the first event (menu). An unreadable file means
    // defaults here; the app reports it.
    let saved = settings::load().unwrap_or_default();
    let window = WindowBuilder::new()
        .with_title("Vantly")
        .with_theme(None)
        .with_inner_size(LogicalSize::new(1100.0, 760.0))
        .with_min_inner_size(LogicalSize::new(420.0, 480.0));
    #[cfg(target_os = "macos")]
    let window = {
        use dioxus::desktop::tao::platform::macos::WindowBuilderExtMacOS;
        window
            .with_titlebar_transparent(true)
            .with_title_hidden(true)
            .with_fullsize_content_view(true)
    };
    let config = Config::new()
        .with_window(window)
        .with_custom_head(format!(
            "{}{}{}",
            theme_head(saved.theme),
            crate::terminal::head(),
            crate::playbooks::head()
        ))
        .with_disable_context_menu(true)
        // Dioxus itself opens http(s) and mailto links in the browser before
        // asking this handler; everything else that would navigate away from
        // the local UI (file:, other schemes) is refused here.
        .with_navigation_handler(|_| false);
    match menu(saved.language()) {
        Some(menu) => config.with_menu(menu),
        None => config,
    }
}

/// The menu bar in the interface language at launch: the app menu, Edit
/// (its items carry ⌘C/⌘V/⌘Z and friends for the text fields) and Window.
/// `None` keeps Dioxus' default if building it fails.
fn menu(t: Language) -> Option<dioxus::desktop::muda::Menu> {
    use dioxus::desktop::muda::{Menu, PredefinedMenuItem as Item, Submenu};
    let text = |key: Text| Some(t.text(key));
    // On macOS the first submenu is the app menu, titled with the app's name.
    let app = Submenu::new("Vantly", true);
    app.append_items(&[
        &Item::hide(text(Text::MenuHide)),
        &Item::hide_others(text(Text::MenuHideOthers)),
        &Item::show_all(text(Text::MenuShowAll)),
        &Item::separator(),
        &Item::quit(text(Text::MenuQuit)),
    ])
    .ok()?;
    let edit = Submenu::new(t.text(Text::MenuEdit), true);
    edit.append_items(&[
        &Item::undo(text(Text::MenuUndo)),
        &Item::redo(text(Text::MenuRedo)),
        &Item::separator(),
        &Item::cut(text(Text::MenuCut)),
        &Item::copy(text(Text::MenuCopy)),
        &Item::paste(text(Text::MenuPaste)),
        &Item::select_all(text(Text::MenuSelectAll)),
    ])
    .ok()?;
    let window = Submenu::new(t.text(Text::MenuWindow), true);
    window
        .append_items(&[
            &Item::minimize(text(Text::MenuMinimize)),
            &Item::maximize(text(Text::MenuZoom)),
            &Item::fullscreen(text(Text::MenuFullscreen)),
            &Item::separator(),
            &Item::close_window(text(Text::MenuCloseWindow)),
        ])
        .ok()?;
    let menu = Menu::new();
    menu.append_items(&[&app, &edit, &window]).ok()?;
    #[cfg(target_os = "macos")]
    window.set_as_windows_menu_for_nsapp();
    Some(menu)
}
