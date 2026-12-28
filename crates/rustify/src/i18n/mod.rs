//! English text helpers. The interface has one language; the English strings in the code are the
//! keys. A `|` and what follows it tells apart uses of one English text and is not shown.
/// Sends English as the Spotify language, so its labels come back in English.
pub fn init() {
    rustify_core::client::set_accept_language(Some("en-US,en;q=0.9".into()));
}

/// The English text of a key.
pub fn tr<'a>(key: &'a str) -> &'a str {
    key.split('|').next().unwrap_or(key)
}

/// Translates a template key containing `{name}` placeholders and fills them.
pub fn tf(pattern: &str, args: &[(&str, &str)]) -> String {
    let mut out = tr(pattern).to_owned();
    for (name, value) in args {
        out = out.replace(&format!("{{{name}}}"), value);
    }
    out
}

/// A number with its noun, from the templates `one` and `many`, where `{count}` is the number.
pub fn tn(one: &str, many: &str, n: u64) -> String {
    let count = format_count(n);
    let args = [("count", count.as_str())];
    tf(if n == 1 { one } else { many }, &args)
}

/// The generic part of a card subtitle. `{count} followers` gets the right noun; other text stays.
pub fn subtitle(text: &str) -> String {
    if let Some(n) = text.strip_suffix(" followers").and_then(|n| n.parse().ok()) {
        return tn("{count} follower", "{count} followers", n);
    }
    text.to_owned()
}

/// Groups thousands with commas.
pub fn format_count(n: u64) -> String {
    rustify_core::catalog::format_count(n)
}

pub fn format_duration_long(ms: u64) -> String {
    let minutes = ms / 60_000;
    let (h, m) = ((minutes / 60).to_string(), (minutes % 60).to_string());
    if minutes >= 60 {
        tf("{h} hr {m} min", &[("h", &h), ("m", &m)])
    } else {
        tf("{m} min", &[("m", &m)])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_after_a_bar_are_not_shown() {
        assert_eq!(tr("Following|done"), "Following");
        assert_eq!(tr("Settings"), "Settings");
    }

    #[test]
    fn templates_fill_their_values_and_keep_the_rest() {
        assert_eq!(tf("{m}m {s}s", &[("m", "1"), ("s", "2.5")]), "1m 2.5s");
        assert_eq!(tn("{count} follower", "{count} followers", 1), "1 follower");
        assert_eq!(tn("{count} follower", "{count} followers", 12), "12 followers");
        assert_eq!(tn("{count} song", "{count} songs", 1_234), "1,234 songs");
    }

    #[test]
    fn subtitles_stay_english() {
        for text in ["Album", "Track · Rock", "2024 · Single", "Rock", "Profile · bob", ""] {
            assert_eq!(subtitle(text), text);
        }
        assert_eq!(subtitle("1 followers"), "1 follower");
        assert_eq!(format_duration_long(3_720_000), "1 hr 2 min");
        assert_eq!(format_duration_long(120_000), "2 min");
        assert_eq!(format_count(1_234_567), "1,234,567");
    }
}
