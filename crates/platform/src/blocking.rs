//! Runs blocking work (Touch ID prompts, keychain calls) off the UI thread.

pub async fn blocking<T: Send + 'static>(task: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (sender, receiver) = tokio::sync::oneshot::channel();
    std::thread::spawn(move || {
        let _ = sender.send(task());
    });
    receiver.await.ok()
}
