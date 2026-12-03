//! Where there is no agent yet: playbooks, its only user, do not run there.

use crate::signer::KeySigner;
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum AgentError {
    #[error("could not start the agent: {0}")]
    Start(String),
}

pub struct Agent(std::convert::Infallible);

impl Agent {
    pub fn start(_signers: Vec<KeySigner>) -> Result<Self, AgentError> {
        Err(AgentError::Start("not available on this system".into()))
    }

    pub fn socket(&self) -> &Path {
        match self.0 {}
    }

    pub fn signatures(&self) -> usize {
        match self.0 {}
    }
}

/// Like the real one, which stops and cleans up.
impl Drop for Agent {
    fn drop(&mut self) {}
}
