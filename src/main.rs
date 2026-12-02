#![forbid(unsafe_code)]

fn main() {
    let _ = dioxus::logger::init(dioxus::logger::tracing::Level::INFO);
    dioxus::LaunchBuilder::desktop()
        .with_cfg(vantly::desktop::window::config())
        .launch(vantly::desktop::App);
}
