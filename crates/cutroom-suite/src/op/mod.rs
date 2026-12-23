//! The `OpenProcessor` HTTP client. Shapes and limits: the suite contract §1 (read from `OpenProcessor`'s source).

mod client;
mod read;
pub mod wire;

pub use client::{OpClient, OpConfig};
pub use read::{Original, Page};

/// Whether `value` may be put in an `OpenProcessor` URL path or a file name: ids and slugs only.
#[must_use]
pub fn is_safe_segment(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

#[cfg(test)]
mod tests {
    use super::is_safe_segment;

    #[test]
    fn refuses_text_that_could_change_the_path() {
        assert!(is_safe_segment("3fa85f6457174562b3fc2c963f66afa6"));
        assert!(is_safe_segment("family-library_2"));
        for bad in ["", "..", "a/b", "a?b", "a%2f", "a b", &"x".repeat(129)] {
            assert!(!is_safe_segment(bad), "{bad}");
        }
    }
}
