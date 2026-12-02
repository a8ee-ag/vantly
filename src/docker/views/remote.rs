use crate::{
    desktop::Session,
    docker::DockerError,
    i18n::{Message, Text},
    servers::Server,
    ssh::SshError,
};
use dioxus::prelude::*;
use vantly_platform::{Keychain, blocking};
use vantly_secrets::{KeySigner, Keyring};

/// Loads the server's key and runs `work` on its own thread.
pub(super) async fn on_server<T: Send + 'static>(
    session: Session,
    server: Server,
    work: impl FnOnce(&Server, KeySigner) -> Result<T, DockerError> + Send + 'static,
) -> Result<T, Message> {
    let session_key = session
        .peek()
        .clone()
        .ok_or(Message::from(Text::AppLocked))?;
    let key_id = server
        .key_id
        .clone()
        .ok_or(Message::from(SshError::NoKey))?;
    blocking(move || {
        let signer = Keyring::new(&Keychain)
            .signer(&session_key, &key_id)
            .map_err(Message::from)?;
        work(&server, signer).map_err(Message::from)
    })
    .await
    .unwrap_or_else(|| Err(Text::OperationInterrupted.into()))
}
