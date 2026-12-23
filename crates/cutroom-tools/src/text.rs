//! Free text on its way out: one short line, with anything that looks like a file path, a key or a place in numbers
//! taken out. The answers go to a chat model, and what people and models wrote into the project is untrusted.

/// Longest excerpt of a request, a question or a change's description.
pub(crate) const EXCERPT: usize = 140;
/// Longest name of a project, file or skill.
pub(crate) const NAME: usize = 80;

/// One line of at most `max` characters, scrubbed.
pub(crate) fn excerpt(text: &str, max: usize) -> String {
    let mut out = String::new();
    for word in text.split(|c: char| c.is_whitespace() || c.is_control()).filter(|w| !w.is_empty()) {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(scrub(word));
        if out.chars().count() > max {
            let mut short: String = out.chars().take(max.saturating_sub(3)).collect();
            short.push_str("...");
            return short;
        }
    }
    out
}

fn scrub(word: &str) -> &str {
    let bare = word.trim_matches(|c: char| !c.is_ascii_alphanumeric() && !matches!(c, '/' | '\\' | '-' | '_' | '.'));
    if is_secret(bare) {
        "[secret]"
    } else if is_path(bare) {
        "[path]"
    } else if word.split([',', ';', '/']).any(is_coordinate) {
        "[location]"
    } else {
        word
    }
}

fn is_secret(word: &str) -> bool {
    word.len() >= 16 && ["sct_", "cutk_", "sk-", "op_", "Bearer "].iter().any(|p| word.starts_with(p))
}

/// An absolute path with at least two parts, or a Windows one. A `/skill` command has one part.
fn is_path(word: &str) -> bool {
    let unix = word.strip_prefix('/').is_some_and(|rest| rest.trim_end_matches('/').contains('/'));
    let home = word.starts_with("~/");
    let windows = word.as_bytes().get(1..3) == Some(b":\\");
    let url = word.starts_with("file:");
    unix || home || windows || url
}

/// A number with four or more decimals that could be a latitude or longitude.
fn is_coordinate(word: &str) -> bool {
    let word = word.trim_matches(|c: char| !c.is_ascii_digit() && c != '-' && c != '.');
    let Some((whole, fraction)) = word.strip_prefix('-').unwrap_or(word).split_once('.') else { return false };
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    digits(whole) && digits(fraction) && fraction.len() >= 4 && whole.parse::<u32>().is_ok_and(|w| w <= 180)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_short_line() {
        assert_eq!(excerpt("  make it\n\tshorter  ", EXCERPT), "make it shorter");
        let long = excerpt(&"word ".repeat(100), 20);
        assert_eq!(long.chars().count(), 20);
        assert!(long.ends_with("..."));
    }

    #[test]
    fn paths_keys_and_coordinates_are_taken_out() {
        let text = "Use /srv/media/a.mp4 (sct_0123456789abcdef0123) at 48.858370,2.294481 near -33.8568 C:\\x\\y";
        assert_eq!(excerpt(text, 200), "Use [path] [secret] at [location] near [location] [path]");
    }

    #[test]
    fn commands_and_plain_numbers_stay() {
        let text = "/vertical-short at 12.5 seconds, 16/9, 1920.0 wide";
        assert_eq!(excerpt(text, 200), text);
    }
}
