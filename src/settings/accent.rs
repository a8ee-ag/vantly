//! The accent colour: ready-made choices and strict parsing for the page CSS.

/// Ready-made accents: name and colour.
pub const ACCENTS: [(crate::i18n::Text, &str); 6] = [
    (crate::i18n::Text::AccentViolet, "#8b5cf6"),
    (crate::i18n::Text::AccentGreen, "#22a06b"),
    (crate::i18n::Text::AccentOrange, "#e8772e"),
    (crate::i18n::Text::AccentPink, "#e0457b"),
    (crate::i18n::Text::AccentTeal, "#0ea5b7"),
    (crate::i18n::Text::AccentGraphite, "#6b7280"),
];

/// Strict `#rrggbb`, lower-cased; anything else is refused, so a hand-edited
/// file can never put arbitrary text into the page's CSS.
pub fn parse_color(text: &str) -> Option<String> {
    let hex = text.trim().strip_prefix('#')?;
    (hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()))
        .then(|| format!("#{}", hex.to_ascii_lowercase()))
}

/// Black or white text, whichever reads better on `color` (WCAG luminance).
pub fn text_on(color: &str) -> &'static str {
    let Some(hex) = parse_color(color) else {
        return "#ffffff";
    };
    let channel = |i: usize| {
        let value = f64::from(u8::from_str_radix(&hex[i..i + 2], 16).unwrap_or(0)) / 255.0;
        if value <= 0.03928 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    let luminance = 0.2126 * channel(1) + 0.7152 * channel(3) + 0.0722 * channel(5);
    // Contrast with white beats contrast with black below ~0.179.
    if luminance > 0.179 {
        "#111111"
    } else {
        "#ffffff"
    }
}
