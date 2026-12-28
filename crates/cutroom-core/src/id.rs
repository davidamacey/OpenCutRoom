//! What may be put into a URL path or a file name as an id. One rule for every crate; a caller that wants less than
//! this adds its own limit on top.

/// The longest id any caller takes.
pub const MAX_LEN: usize = 128;
/// The longest name of a mix, in characters.
const MAX_MIX_NAME: usize = 200;

/// Whether `value` is one plain path segment: 1 to [`MAX_LEN`] ASCII letters, digits, `-` or `_`.
#[must_use]
pub fn safe_segment(value: &str) -> bool {
    bounded(value) && value.bytes().all(plain)
}

/// As [`safe_segment`], with dots allowed after the first character (library slugs, model ids). The leading dot it
/// refuses covers `.`, `..` and hidden file names.
#[must_use]
pub fn safe_dotted_segment(value: &str) -> bool {
    bounded(value) && !value.starts_with('.') && value.bytes().all(|b| plain(b) || b == b'.')
}

/// Whether `value` can name a timeline version: a saved one, or a compound clip of one opened as a timeline of its own
/// (`<version>~<definition>`, as Scarlet's `openedVersion` writes it).
#[must_use]
pub fn timeline_version(value: &str) -> bool {
    let (version, inside) = value.split_once('~').map_or((value, None), |(version, id)| (version, Some(id)));
    safe_segment(version) && inside.is_none_or(|id| safe_segment(id) && is_compound(id))
}

/// Whether a clip's `mediaId` names a small timeline of its own instead of a media file (Scarlet's compound clips).
#[must_use]
pub fn is_compound(media_id: &str) -> bool {
    media_id.starts_with("compound_")
}

/// Whether `value` can be a mix's name. People write these, so it is any text and never goes into a path.
#[must_use]
pub fn mix_name(value: &str) -> bool {
    !value.trim().is_empty() && value.chars().count() <= MAX_MIX_NAME && !value.chars().any(char::is_control)
}

fn bounded(value: &str) -> bool {
    (1..=MAX_LEN).contains(&value.len())
}

fn plain(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_'
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_segment_cannot_change_a_path() {
        for fine in ["3fa85f6457174562b3fc2c963f66afa6", "family-library_2", &"x".repeat(MAX_LEN)] {
            assert!(safe_segment(fine) && safe_dotted_segment(fine), "{fine}");
        }
        for bad in ["", ".", "..", "a/b", "a\\b", "a?b", "a#b", "a%2f", "a b", "a\n", "é", &"x".repeat(MAX_LEN + 1)] {
            assert!(!safe_segment(bad) && !safe_dotted_segment(bad), "{bad}");
        }
    }

    #[test]
    fn a_mix_is_named_in_any_words() {
        assert!(mix_name("Promo 9:16") && mix_name("Été"));
        for bad in ["", "  ", "a\nb", &"x".repeat(MAX_MIX_NAME + 1)] {
            assert!(!mix_name(bad), "{bad}");
        }
    }

    #[test]
    fn a_version_can_be_a_compound_clip_opened() {
        assert!(timeline_version("4f1c") && timeline_version("4f1c~compound_9a"));
        for bad in ["", "a/b", "4f1c~", "4f1c~m1", "~compound_9a", "4f1c~compound_9a~compound_b", "4f1c~compound_/.."] {
            assert!(!timeline_version(bad), "{bad}");
        }
    }

    #[test]
    fn dots_are_only_for_the_dotted_form_and_never_first() {
        assert!(!safe_segment("qwen3-1.7b"));
        assert!(safe_dotted_segment("qwen3-1.7b"));
        assert!(safe_dotted_segment("a..b"));
        assert!(!safe_dotted_segment(".hidden"));
    }
}
