use crate::{
    docker::{Container, Group, Mode, Request, available, scale_from},
    i18n::{Message, Text, use_language},
};
use dioxus::prelude::*;

#[component]
pub(super) fn GroupBlock(group: Group, on_action: EventHandler<Request>) -> Element {
    let t = use_language();
    let current = group.current().into_iter().cloned().collect::<Vec<_>>();
    let finished = group.finished().into_iter().cloned().collect::<Vec<_>>();
    let counts = match group.service.as_ref() {
        Some(service) if service.mode == Mode::Job => t.render(
            &Message::from(Text::DockerJobCompleted)
                .with("completed", service.completed.unwrap_or(0))
                .with("desired", service.desired),
        ),
        Some(service) => t.render(
            &Message::from(Text::DockerCopiesOf)
                .with("running", service.running)
                .with("desired", service.desired),
        ),
        None => t.render(&Message::from(Text::DockerCopiesHere).with("count", current.len())),
    };
    let scale = scale_from(&group);
    rsx! {
        div { class: "docker-group",
            div { class: "docker-group-head",
                span { class: "card-title", "{group.name}" }
                span { class: "badge", "Swarm" }
                span { class: "muted small", "{counts}" }
                if let Some(from) = scale {
                    button {
                        onclick: {
                            let group = group.clone();
                            move |_| on_action.call(Request::scale(&group, from, from))
                        },
                        {t.text(Text::DockerScale)}
                    }
                }
            }
            if group.service.is_none() {
                p { class: "muted small", {t.text(Text::DockerWorkerNode)} }
            }
            if current.is_empty() && finished.is_empty() {
                p { class: "muted small", {t.text(Text::DockerNoCopiesHere)} }
            }
            ul { class: "containers",
                for container in current {
                    ContainerRow { key: "{container.id}", container, on_action }
                }
            }
            if !finished.is_empty() {
                details { class: "finished",
                    summary { class: "muted small",
                        {t.render(&Message::from(Text::DockerFinished).with("count", finished.len()))}
                    }
                    ul { class: "containers",
                        for container in finished {
                            ContainerRow { key: "{container.id}", container, on_action }
                        }
                    }
                }
            }
        }
    }
}

#[component]
pub(super) fn ContainerRow(container: Container, on_action: EventHandler<Request>) -> Element {
    let t = use_language();
    let state = container.state;
    rsx! {
        li { class: "container",
            div { class: "container-main",
                span { class: "container-name", "{container.display_name()}" }
                span { class: "status {state.class()}", {t.text(state.label())} }
                span { class: "muted small", "{container.status}" }
                span { class: "container-image", title: "{container.short_id()}", "{container.image}" }
                if let Some(project) = container.compose_project.as_ref() {
                    span { class: "muted small",
                        {t.render(&Message::from(Text::DockerComposeProject).with("project", Message::raw(project.as_str())))}
                    }
                }
            }
            div { class: "server-actions",
                for action in available(&container) {
                    button {
                        class: if action.is_dangerous() { "danger" } else { "" },
                        onclick: {
                            let container = container.clone();
                            move |_| on_action.call(Request::container(action, &container))
                        },
                        {t.text(action.label())}
                    }
                }
            }
        }
    }
}
