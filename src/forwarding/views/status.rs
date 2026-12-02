use crate::{
    forwarding::RuleState,
    i18n::{Language, Message, Text},
};

pub(super) fn status(
    t: Language,
    on: bool,
    state: Option<&RuleState>,
    invalid: Option<&Message>,
) -> (&'static str, String) {
    // A bad rule from the file never runs: say why even while it is off.
    if let Some(message) = invalid {
        return ("error", t.render(message));
    }
    match (on, state) {
        (false, _) => ("muted", t.text(Text::RuleOff).into()),
        (true, None | Some(RuleState::Connecting)) => {
            ("muted", t.text(Text::StatusConnecting).into())
        }
        (true, Some(RuleState::Running)) => ("live", t.text(Text::StateRunning).into()),
        (true, Some(RuleState::Failed(message))) => ("error", t.render(message)),
    }
}
