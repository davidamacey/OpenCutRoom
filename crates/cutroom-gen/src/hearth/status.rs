//! `GET /v1/hearth/status` to a [`Catalog`]. The feed merges other services' entries, so parsing is lenient: extra
//! fields are ignored, missing or null ones are tolerated, and an entry without an id or kind is skipped. A feed with
//! no `models` list, or with entries of which none can be read, has changed shape and is refused.

use serde::Deserialize;

use super::{HearthConfig, http::one_line};
use crate::provider::{Capability, Catalog, GenModel, ModelKind};

#[derive(Deserialize)]
struct Feed {
    models: Vec<serde_json::Value>,
}

#[derive(Deserialize)]
struct Entry {
    id: String,
    kind: String,
    name: Option<String>,
    state: Option<String>,
    available: Option<bool>,
    reason: Option<String>,
    capabilities: Option<Vec<String>>,
    summary: Option<String>,
    best_for: Option<String>,
}

impl Entry {
    fn usable(&self) -> bool {
        self.available != Some(false) && !matches!(self.state.as_deref(), Some("unavailable" | "error"))
    }
}

/// Read the feed. Sizes and clip lengths come from `config`: the feed does not carry them.
pub(super) fn parse(body: &[u8], config: &HearthConfig) -> Result<Catalog, serde_json::Error> {
    let feed: Feed = serde_json::from_slice(body)?;
    let mut catalog = Catalog { models: Vec::new(), chat_model: None };
    let listed = feed.models.len();
    let entries: Vec<Entry> = feed.models.into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect();
    if listed > 0 && entries.is_empty() {
        return Err(serde::de::Error::custom("no entry of the feed has an id and a kind"));
    }
    for entry in entries {
        match entry.kind.as_str() {
            "image" => catalog.models.push(model(entry, ModelKind::Image, config)),
            "video" => catalog.models.push(model(entry, ModelKind::Video, config)),
            "chat" if config.chat_url.is_some() && catalog.chat_model.is_none() && entry.usable() => {
                catalog.chat_model = Some(entry.id);
            }
            _ => {}
        }
    }
    Ok(catalog)
}

fn model(entry: Entry, kind: ModelKind, config: &HearthConfig) -> GenModel {
    let listed = entry.capabilities.as_deref().unwrap_or_default();
    let has = |word: &str| listed.iter().any(|c| c == word);
    let capabilities = match kind {
        // An image model draws from words whatever else it lists; Hearth keeps its photo edits switched off.
        ModelKind::Image => vec![Capability::Image],
        // Hearth's vocabulary has no word for a last frame yet; `last-frame` follows its spelling.
        ModelKind::Video => [
            ("text-to-video", Capability::T2v),
            ("image-to-video", Capability::I2v),
            ("last-frame", Capability::LastFrame),
        ]
        .into_iter()
        .filter(|(word, _)| has(word))
        .map(|(_, capability)| capability)
        .collect(),
    };
    let mut available = entry.usable();
    // The name and the reason end up in cutroom's error sentences.
    let mut reason = entry.reason.as_deref().map(one_line);
    if kind == ModelKind::Image && config.swap_url.is_none() {
        available = false;
        reason = Some("no image server address is set".into());
    }
    let video = kind == ModelKind::Video;
    GenModel {
        name: entry.name.as_deref().map(one_line).filter(|n| !n.is_empty()).unwrap_or_else(|| entry.id.clone()),
        id: entry.id,
        kind,
        capabilities,
        available,
        state: entry.state.unwrap_or_default(),
        reason,
        summary: entry.summary,
        best_for: entry.best_for,
        sizes: if video { config.video.sizes.clone() } else { config.image_sizes.clone() },
        default_size: if video { config.video.default_size.clone() } else { config.default_image_size.clone() },
        default_seconds: video.then_some(config.video.default_seconds),
        max_seconds: video.then_some(config.video.max_seconds),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) const FEED: &str = r#"{"profile":"one-card","updated_at":0,"pools":[],"models":[
      {"id":"muse-glimmer-gptq","name":"Muse Glimmer","kind":"chat","state":"ready","available":true,
       "capabilities":[],"source":"static"},
      {"id":"flux-3-image-klein","name":"FLUX.3 Image Klein","kind":"image","state":"stopped","gpu":0,
       "available":true,"reason":null,"capabilities":["text-in-image","editing","multi-reference"],
       "summary":"Pictures","best_for":null,"voices_endpoint":null},
      {"id":"ltx-2.5-distilled","name":"LTX-2.5 distilled","kind":"video","state":"stopped","available":true,
       "capabilities":["text-to-video","image-to-video","audio"]},
      {"id":"wan","kind":"video","state":"unavailable","available":false,"reason":"no weights","capabilities":null},
      {"id":"kokoro","name":"Kokoro","kind":"speech","state":"ready"},
      {"kind":"video"},
      "junk"]}"#;

    fn config() -> HearthConfig {
        let mut config = HearthConfig::new("http://gw:8000", "k");
        config.swap_url = Some("http://swap:8080/v1".into());
        config.chat_url = Some("http://chat:8000/v1".into());
        config
    }

    #[test]
    fn a_feed_of_another_shape_is_refused_not_read_as_no_models() {
        for body in [
            r#"{"pools":[]}"#,
            r#"{"data":[{"id":"ltx","kind":"video"}]}"#,
            r#"{"models":[{"model_id":"ltx","type":"video"}]}"#,
        ] {
            assert!(parse(body.as_bytes(), &config()).is_err(), "{body}");
        }
        assert_eq!(parse(br#"{"models":[]}"#, &config()).unwrap().models.len(), 0);
    }

    /// The model's name and reason end up in cutroom's error sentences, which a chat model reads.
    #[test]
    fn a_models_name_and_reason_are_one_short_line() {
        let body = serde_json::json!({"models": [{"id": "wan", "kind": "video", "available": false,
            "name": "Wan\u{1b}[31m\nnew", "reason": "x\u{7}\r\ny ".repeat(200)}]});
        let catalog = parse(body.to_string().as_bytes(), &config()).unwrap();
        let wan = &catalog.models[0];
        assert_eq!(wan.name, "Wan [31m new");
        let reason = wan.reason.as_deref().unwrap();
        assert!(reason.starts_with("x y x y") && reason.chars().count() <= 200, "{reason:?}");
        assert!(!reason.chars().any(char::is_control), "{reason:?}");
    }

    #[test]
    fn lists_image_and_video_models_with_their_capabilities() {
        let catalog = parse(FEED.as_bytes(), &config()).unwrap();
        let ids: Vec<&str> = catalog.models.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["flux-3-image-klein", "ltx-2.5-distilled", "wan"]);
        assert_eq!(catalog.models[0].capabilities, [Capability::Image]);
        assert_eq!(catalog.models[1].capabilities, [Capability::T2v, Capability::I2v]);
        assert_eq!(catalog.models[1].default_size, "960x544");
        assert_eq!(catalog.models[1].max_seconds, Some(10.0));
        assert_eq!(catalog.models[0].max_seconds, None);
        assert_eq!(catalog.chat_model.as_deref(), Some("muse-glimmer-gptq"));
    }

    #[test]
    fn a_video_model_ends_on_a_picture_only_when_it_says_so() {
        let body = r#"{"models":[
          {"id":"a","kind":"video","capabilities":["image-to-video","last-frame"]},
          {"id":"b","kind":"video","capabilities":["image-to-video"]},
          {"id":"c","kind":"image","capabilities":["last-frame"]}]}"#;
        let catalog = parse(body.as_bytes(), &config()).unwrap();
        let ends: Vec<bool> = catalog.models.iter().map(|m| m.capabilities.contains(&Capability::LastFrame)).collect();
        assert_eq!(ends, [true, false, false]);
    }

    #[test]
    fn keeps_an_unavailable_model_with_its_reason() {
        let catalog = parse(FEED.as_bytes(), &config()).unwrap();
        let wan = &catalog.models[2];
        assert!(!wan.available);
        assert_eq!(wan.reason.as_deref(), Some("no weights"));
        assert_eq!(wan.name, "wan");
    }

    #[test]
    fn without_an_image_or_chat_address_neither_is_offered() {
        let catalog = parse(FEED.as_bytes(), &HearthConfig::new("http://gw:8000", "k")).unwrap();
        assert!(!catalog.models[0].available);
        assert_eq!(catalog.chat_model, None);
    }

    #[test]
    fn choose_takes_the_first_available_model_that_can() {
        let catalog = parse(FEED.as_bytes(), &config()).unwrap();
        assert_eq!(catalog.choose(None, Capability::I2v).unwrap().id, "ltx-2.5-distilled");
        assert_eq!(catalog.choose(Some("wan"), Capability::T2v).unwrap_err().code(), "model_unavailable");
        assert_eq!(catalog.choose(Some("nope"), Capability::T2v).unwrap_err().code(), "invalid_request");
        assert_eq!(catalog.choose(Some("flux-3-image-klein"), Capability::T2v).unwrap_err().code(), "invalid_request");
        assert_eq!(catalog.choose(None, Capability::ImageEdit).unwrap_err().code(), "model_unavailable");
    }
}
