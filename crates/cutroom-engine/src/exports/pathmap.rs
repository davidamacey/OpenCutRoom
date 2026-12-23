//! How the Mac with Final Cut sees cutroom's folders: a server path prefix and its Mac prefix.
//!
//! The engine builds the handoff's `file://` links from the folder it is given (contracts §3.10),
//! so the folder is mapped before the call. [`PathMap::rewrite_file_urls`] then corrects any link
//! in the text files that still names a server path.

use std::borrow::Cow;

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};

use super::ExportError;

/// Everything but what is safe in both a URL path segment and an XML attribute.
const SEGMENT: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'~')
    .remove(b'(')
    .remove(b')')
    .remove(b',')
    .remove(b'@');
const SCHEME: &str = "file://";

/// One path prefix as the server sees it and as the Mac sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PathMap {
    from: Vec<String>,
    to: Vec<String>,
}

fn segments(path: &str) -> Result<Vec<String>, ExportError> {
    let parts: Vec<String> = path.split('/').filter(|part| !part.is_empty()).map(str::to_owned).collect();
    let relative = parts.iter().any(|part| part == "." || part == "..");
    if !path.starts_with('/') || relative || parts.is_empty() {
        return Err(ExportError::NotConfigured(format!(
            "the Final Cut path map needs full folder paths, not \"{path}\""
        )));
    }
    Ok(parts)
}

impl PathMap {
    /// The map from the settings `fcp_path_from` and `fcp_path_to`; `None` when both are empty,
    /// for a Mac that sees the same paths as cutroom.
    ///
    /// # Errors
    ///
    /// [`ExportError::NotConfigured`] when only one is set or one is not a full path.
    pub fn new(from: &str, to: &str) -> Result<Option<Self>, ExportError> {
        match (from.trim(), to.trim()) {
            ("", "") => Ok(None),
            (from, to) => Ok(Some(Self { from: segments(from)?, to: segments(to)? })),
        }
    }

    /// `server` as the Mac sees it; `None` when it is outside the mapped folder.
    #[must_use]
    pub fn mac_path(&self, server: &str) -> Option<String> {
        let parts: Vec<&str> = server.split('/').filter(|part| !part.is_empty()).collect();
        if !server.starts_with('/') || parts.len() < self.from.len() {
            return None;
        }
        let (head, tail) = parts.split_at(self.from.len());
        if head.iter().zip(&self.from).any(|(a, b)| a != b) {
            return None;
        }
        let mut mac = String::new();
        for part in self.to.iter().map(String::as_str).chain(tail.iter().copied()) {
            mac.push('/');
            mac.push_str(part);
        }
        Some(mac)
    }

    /// Replaces the server prefix of every `file:///` link in `text`. The rest of each link is
    /// left byte for byte, so its percent-encoding is preserved.
    #[must_use]
    pub fn rewrite_file_urls<'a>(&self, text: &'a str) -> Cow<'a, str> {
        let mut out = String::new();
        let mut done = 0;
        for (at, _) in text.match_indices("file:///") {
            let start = at + SCHEME.len();
            let url = &text[start..];
            let url =
                &url[..url.find(|c: char| c.is_whitespace() || matches!(c, '"' | '<' | '>')).unwrap_or(url.len())];
            let Some(prefix) = self.prefix_len(url) else {
                continue;
            };
            out.push_str(&text[done..start]);
            for part in &self.to {
                out.push('/');
                out.extend(utf8_percent_encode(part, SEGMENT));
            }
            done = start + prefix;
        }
        if done == 0 {
            return Cow::Borrowed(text);
        }
        out.push_str(&text[done..]);
        Cow::Owned(out)
    }

    /// The bytes of `url_path` that spell the server prefix, whichever way they were encoded.
    fn prefix_len(&self, url_path: &str) -> Option<usize> {
        let mut parts = url_path.split('/');
        // The leading "/" leaves an empty first part.
        parts.next()?;
        let mut len = 0;
        for want in &self.from {
            let part = parts.next()?;
            if decode(part) != *want {
                return None;
            }
            len += 1 + part.len();
        }
        Some(len)
    }
}

/// One URL segment back to the folder name: percent-encoding, then the XML entities around it.
fn decode(segment: &str) -> String {
    percent_decode_str(segment).decode_utf8_lossy().replace("&apos;", "'").replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(from: &str, to: &str) -> PathMap {
        PathMap::new(from, to).expect("valid").expect("set")
    }

    #[test]
    fn the_folder_moves_to_the_mac_prefix() {
        let map = map("/data/exports/", "/Volumes/appdata/opencutroom/exports");
        assert_eq!(
            map.mac_path("/data/exports/Trip 2026-12-22").as_deref(),
            Some("/Volumes/appdata/opencutroom/exports/Trip 2026-12-22")
        );
        assert_eq!(map.mac_path("/data/exports-old/x"), None);
        assert_eq!(map.mac_path("/data"), None);
    }

    #[test]
    fn an_unset_map_is_none_and_a_half_set_one_is_refused() {
        assert_eq!(PathMap::new(" ", "").expect("empty"), None);
        assert!(PathMap::new("/data", "").is_err());
        assert!(PathMap::new("data", "/Volumes/x").is_err());
        assert!(PathMap::new("/data/../etc", "/Volumes/x").is_err());
    }

    #[test]
    fn links_keep_their_encoding_after_the_prefix() {
        let map = map("/data/my exports", "/Volumes/NAS & co");
        let xml = r#"<media-rep src="file:///data/my%20exports/Trip%20%231/Media/caf%C3%A9%2541.mov"/>
<pathurl>file:///data/my%20exports/a.wav</pathurl>"#;
        assert_eq!(
            map.rewrite_file_urls(xml),
            r#"<media-rep src="file:///Volumes/NAS%20%26%20co/Trip%20%231/Media/caf%C3%A9%2541.mov"/>
<pathurl>file:///Volumes/NAS%20%26%20co/a.wav</pathurl>"#
        );
    }

    #[test]
    fn a_prefix_escaped_for_xml_still_matches() {
        let map = map("/data/Tom & Jerry's", "/Volumes/x");
        assert_eq!(
            map.rewrite_file_urls(r#"src="file:///data/Tom%20&amp;%20Jerry&apos;s/a.mov""#),
            r#"src="file:///Volumes/x/a.mov""#
        );
    }

    #[test]
    fn other_links_are_left_alone() {
        let map = map("/data/exports", "/Volumes/x");
        let text = "file:///Volumes/x/a.mov file:///data/exportsx/a.mov /data/exports/a.mov";
        assert!(matches!(map.rewrite_file_urls(text), Cow::Borrowed(t) if t == text));
    }
}
