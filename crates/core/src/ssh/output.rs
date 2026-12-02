//! Running one command on a session channel and collecting what it prints.

use super::SshError;
use russh::{Channel, ChannelMsg, client};

/// Commands we run print little; anything larger is cut, not buffered without bound.
const MAX_OUTPUT: usize = 1024 * 1024;

/// Runs `command` on an open session channel until the server closes it.
pub(super) async fn collect(
    channel: &mut Channel<client::Msg>,
    command: &str,
) -> Result<Output, SshError> {
    channel
        .exec(true, command)
        .await
        .map_err(|e| SshError::Protocol(e.to_string()))?;
    let mut output = Output::default();
    while let Some(message) = channel.wait().await {
        match message {
            ChannelMsg::Data { data } => append(&mut output.stdout, &data),
            ChannelMsg::ExtendedData { data, .. } => append(&mut output.stderr, &data),
            ChannelMsg::ExitStatus { exit_status } => output.status = Some(exit_status),
            _ => {}
        }
    }
    Ok(output)
}

fn append(buffer: &mut Vec<u8>, data: &[u8]) {
    let room = MAX_OUTPUT.saturating_sub(buffer.len());
    buffer.extend_from_slice(&data[..data.len().min(room)]);
}

#[derive(Debug, Default)]
pub struct Output {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub status: Option<u32>,
}

impl Output {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.stdout).trim().to_owned()
    }
}
