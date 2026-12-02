use crate::{Language, Message, Plural, Text, interpolate, placeholders};

#[test]
fn every_text_has_both_languages_with_the_same_placeholders() {
    for key in Text::ALL {
        let (ru, en) = key.translations();
        assert!(!ru.trim().is_empty() && !en.trim().is_empty(), "{key:?}");
        let mut ru_names = placeholders(ru);
        let mut en_names = placeholders(en);
        ru_names.sort_unstable();
        en_names.sort_unstable();
        assert_eq!(ru_names, en_names, "{key:?}");
    }
}

#[test]
fn values_are_inserted_but_never_read_as_templates() {
    let values = [("name", "{name}".to_owned())];
    assert_eq!(
        interpolate("«{name}» и {other}", &values),
        "«{name}» и {other}"
    );
    assert_eq!(interpolate("{", &[]), "{");
}

#[test]
fn messages_render_in_the_chosen_language_with_nested_values() {
    let message = Message::from(Text::IssueOffline).with(
        "reason",
        Message::from(Text::SshTimeout).with("secs", 10u64),
    );
    assert_eq!(
        Language::Russian.render(&message),
        "не в сети: Сервер не ответил за 10 с."
    );
    assert_eq!(
        Language::English.render(&message),
        "offline: The server did not answer within 10 s."
    );
    assert_eq!(
        Language::English.render(&Message::raw("as is {x}")),
        "as is {x}"
    );
}

#[test]
fn counts_take_the_right_form() {
    let ru: Vec<String> = [0, 1, 2, 5, 11, 12, 21, 22, 25]
        .map(|n| Language::Russian.render(&Message::Count(n, Plural::Copies)))
        .to_vec();
    assert_eq!(
        ru,
        [
            "0 копий",
            "1 копия",
            "2 копии",
            "5 копий",
            "11 копий",
            "12 копий",
            "21 копия",
            "22 копии",
            "25 копий"
        ]
    );
    assert_eq!(
        Language::English.render(&Message::Count(1, Plural::Copies)),
        "1 copy"
    );
    assert_eq!(
        Language::English.render(&Message::Count(4, Plural::Copies)),
        "4 copies"
    );
}
