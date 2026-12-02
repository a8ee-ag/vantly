use crate::{
    docker::{Action, Request, copies, parse_replicas},
    i18n::{Message, Text},
};

/// The open confirmation dialog. For scaling, `request` is rebuilt from `replicas`.
#[derive(Clone, PartialEq)]
pub(super) struct Pending {
    pub(super) request: Request,
    pub(super) typed: String,
    pub(super) replicas: String,
    pub(super) running: bool,
    pub(super) error: Option<Message>,
}

impl Pending {
    pub(super) fn new(request: Request) -> Self {
        let replicas = match request.action {
            Action::Scale { to, .. } => to.to_string(),
            _ => String::new(),
        };
        Self {
            request,
            typed: String::new(),
            replicas,
            running: false,
            error: None,
        }
    }

    /// The request as it will run, or why it cannot yet.
    pub(super) fn resolved(&self) -> Result<Request, Message> {
        let mut request = self.request.clone();
        if let Action::Scale { from, .. } = request.action {
            let to = parse_replicas(&self.replicas).map_err(Message::from)?;
            if to == from {
                return Err(Message::from(Text::DockerAlready).with("copies", copies(from)));
            }
            request.action = Action::Scale { from, to };
        }
        Ok(request)
    }
}
