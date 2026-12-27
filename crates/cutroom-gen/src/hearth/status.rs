//! `GET /v1/hearth/status` to a [`Catalog`]. The feed merges other services' entries, so parsing is lenient: extra
//! fields are ignored, missing or null ones are tolerated, and an entry without an id or kind is skipped. A feed with
//! no `models` list, or with entries of which none can be read, has changed shape and is refused.

use serde::Deserialize;

use super::{HearthConfig, http::one_line, sound::WireLicence};
use crate::{
    provider::{Capability, Catalog, GenModel, ModelKind},
    sound::{Licence, SoundLimits, SoundOption, TempoRange},
};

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
    // Read apart from the entry, so an odd one does not hide the model. Limits come with a sound model only.
    limits: Option<serde_json::Value>,
    licence_info: Option<serde_json::Value>,
    licence: Option<serde_json::Value>,
    home_use_only: Option<serde_json::Value>,
}

#[derive(Deserialize)]
struct Limits {
    min_seconds: f64,
    max_seconds: f64,
    max_count: u8,
    bpm: Option<TempoRange>,
    #[serde(default)]
    accepts: Vec<serde_json::Value>,
}

impl From<Limits> for SoundLimits {
    fn from(limits: Limits) -> Self {
        // A word we do not know is a value we never send.
        let known = |word| serde_json::from_value::<SoundOption>(word).ok();
        Self {
            min_seconds: limits.min_seconds,
            max_seconds: limits.max_seconds,
            max_count: limits.max_count,
            bpm: limits.bpm,
            accepts: limits.accepts.into_iter().filter_map(known).collect(),
        }
    }
}

impl Entry {
    fn usable(&self) -> bool {
        self.available != Some(false) && !matches!(self.state.as_deref(), Some("unavailable" | "error"))
    }

    /// Its terms: the full ones a service gives, else Hearth's own name for them and its mark for home use.
    fn licence(&self) -> Option<Licence> {
        let full = |v: &serde_json::Value| WireLicence::deserialize(v).ok().map(Licence::from);
        let home_use_only = self.home_use_only.as_ref().and_then(serde_json::Value::as_bool).unwrap_or(false);
        if let Some(licence) = [&self.licence_info, &self.licence].into_iter().flatten().find_map(full) {
            return Some(Licence { home_use_only: licence.home_use_only || home_use_only, ..licence });
        }
        let name = self.licence.as_ref().and_then(serde_json::Value::as_str).map(one_line).filter(|n| !n.is_empty());
        let id = name.or_else(|| home_use_only.then(|| "not stated".into()))?;
        Some(Licence { id, url: None, home_use_only })
    }
}

/// Read the feed. Picture sizes and clip lengths come from `config`: the feed carries limits for sound models only.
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
            "sound" => catalog.models.push(sound_model(entry)),
            "chat" if config.chat_url.is_some() && catalog.chat_model.is_none() && entry.usable() => {
                catalog.chat_model = Some(entry.id);
            }
            _ => {}
        }
    }
    Ok(catalog)
}

fn named(entry: &Entry, words: &[(&str, Capability)]) -> Vec<Capability> {
    let listed = entry.capabilities.as_deref().unwrap_or_default();
    words.iter().filter(|(word, _)| listed.iter().any(|c| c == word)).map(|(_, capability)| *capability).collect()
}

fn model(entry: Entry, kind: ModelKind, config: &HearthConfig) -> GenModel {
    let video = kind == ModelKind::Video;
    let capabilities = if video {
        // Hearth's vocabulary has no word for a last frame yet; `last-frame` follows its spelling.
        let words = [
            ("text-to-video", Capability::T2v),
            ("image-to-video", Capability::I2v),
            ("last-frame", Capability::LastFrame),
        ];
        named(&entry, &words)
    } else {
        // An image model draws from words whatever else it lists; Hearth keeps its photo edits switched off.
        vec![Capability::Image]
    };
    let mut model = GenModel {
        sizes: if video { config.video.sizes.clone() } else { config.image_sizes.clone() },
        default_size: Some(if video { config.video.default_size.clone() } else { config.default_image_size.clone() }),
        default_seconds: video.then_some(config.video.default_seconds),
        max_seconds: video.then_some(config.video.max_seconds),
        ..bare(entry, kind, capabilities)
    };
    if !video && config.swap_url.is_none() {
        model.available = false;
        model.reason = Some("no image server address is set".into());
    }
    model
}

fn sound_model(mut entry: Entry) -> GenModel {
    let words = [("music", Capability::Music), ("sound-effects", Capability::SoundEffect)];
    let capabilities = named(&entry, &words);
    let limits = entry.limits.take().and_then(|v| serde_json::from_value::<Limits>(v).ok()).map(SoundLimits::from);
    let mut model =
        GenModel { max_seconds: limits.as_ref().map(|l| l.max_seconds), ..bare(entry, ModelKind::Sound, capabilities) };
    if model.reason.is_none() && model.available && limits.is_none() {
        model.reason = Some("its service does not say what it can make".into());
    }
    // The gateway keeps `available` true for a model whose own service says it cannot run, and passes on only why.
    model.available &= model.reason.is_none();
    GenModel { limits, ..model }
}

/// What every kind of model has.
fn bare(entry: Entry, kind: ModelKind, capabilities: Vec<Capability>) -> GenModel {
    GenModel {
        available: entry.usable(),
        licence: entry.licence(),
        // The name and the reason end up in cutroom's error sentences.
        name: entry.name.as_deref().map(one_line).filter(|n| !n.is_empty()).unwrap_or_else(|| entry.id.clone()),
        reason: entry.reason.as_deref().map(one_line),
        id: entry.id,
        kind,
        capabilities,
        state: entry.state.unwrap_or_default(),
        summary: entry.summary,
        best_for: entry.best_for,
        sizes: Vec::new(),
        default_size: None,
        default_seconds: None,
        max_seconds: None,
        limits: None,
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
        assert_eq!(catalog.models[1].default_size.as_deref(), Some("960x544"));
        assert_eq!(catalog.models[1].max_seconds, Some(10.0));
        assert_eq!(catalog.models[0].max_seconds, None);
        assert_eq!(catalog.chat_model.as_deref(), Some("muse-glimmer-gptq"));
    }

    /// Hearth's own words for a picture or video model, from its `registry.yaml`.
    #[test]
    fn a_picture_or_video_model_is_listed_with_its_licence() {
        let body = r#"{"models":[
          {"id":"flux","kind":"image","licence":"FLUX\nNon-Commercial","home_use_only":true},
          {"id":"ltx","kind":"video","licence":"LTX-2.x Community Licence","home_use_only":false},
          {"id":"own","kind":"video","licence":{"id":"MIT","url":"https://x.org/l"}},
          {"id":"both","kind":"video","licence_info":{"id":"MIT"},"licence":"mit","home_use_only":true},
          {"id":"flag","kind":"image","licence":null,"home_use_only":true},
          {"id":"odd","kind":"image","licence":7,"home_use_only":"maybe"},
          {"id":"none","kind":"image"}]}"#;
        let catalog = parse(body.as_bytes(), &config()).unwrap();
        let shown = |id: &str| {
            let model = catalog.models.iter().find(|m| m.id == id).unwrap();
            model.licence.as_ref().map(|l| (l.id.as_str(), l.url.as_deref(), l.home_use_only))
        };
        assert_eq!(shown("flux"), Some(("FLUX Non-Commercial", None, true)));
        assert_eq!(shown("ltx"), Some(("LTX-2.x Community Licence", None, false)));
        assert_eq!(shown("own"), Some(("MIT", Some("https://x.org/l"), false)));
        assert_eq!(shown("both"), Some(("MIT", None, true)), "either mark for home use counts");
        assert_eq!(shown("flag"), Some(("not stated", None, true)));
        assert_eq!((shown("odd"), shown("none")), (None, None));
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

    const SOUNDS: &str = r#"{"models":[
      {"id":"ace","name":"ACE-Step","kind":"sound","state":"stopped","available":true,"reason":null,"licence":"MIT",
       "capabilities":["music","vocals","tempo"],"licence_info":{"id":"MIT","url":"https://x.org/l","home_use_only":true},
       "limits":{"min_seconds":10.0,"max_seconds":600.0,"max_count":4,"bpm":{"min":30,"max":300},
                 "accepts":["bpm","key","stems","seed"]}},
      {"id":"moss","name":"MOSS","kind":"sound","state":"stopped","available":true,"reason":"it is not downloaded",
       "capabilities":["sound-effects"],
       "limits":{"min_seconds":1,"max_seconds":30,"max_count":4,"accepts":["seed"]}},
      {"id":"down","kind":"sound","state":"error","available":true,"reason":"its status feed is not reachable",
       "capabilities":["music"]},
      {"id":"mute","kind":"sound","state":"ready","available":true,"capabilities":["music"],"limits":{"odd":1}}]}"#;

    #[test]
    fn a_sound_model_is_listed_with_the_limits_and_licence_of_the_feed() {
        let catalog = parse(SOUNDS.as_bytes(), &config()).unwrap();
        let ace = &catalog.models[0];
        assert_eq!(
            (ace.kind, ace.available, &ace.capabilities[..]),
            (ModelKind::Sound, true, &[Capability::Music][..])
        );
        assert_eq!((ace.default_size.as_deref(), ace.sizes.len(), ace.max_seconds), (None, 0, Some(600.0)));
        let limits = ace.limits.as_ref().unwrap();
        assert_eq!((limits.min_seconds, limits.max_count), (10.0, 4));
        assert_eq!(limits.bpm, Some(TempoRange { min: 30, max: 300 }));
        // A word this version does not know is left out.
        assert_eq!(limits.accepts, [SoundOption::Bpm, SoundOption::Key, SoundOption::Seed]);
        let licence = ace.licence.as_ref().unwrap();
        assert_eq!((licence.id.as_str(), licence.home_use_only), ("MIT", true));
    }

    #[test]
    fn a_sound_model_that_cannot_run_is_listed_with_why() {
        let catalog = parse(SOUNDS.as_bytes(), &config()).unwrap();
        let off: Vec<(&str, bool, &str)> =
            catalog.models[1..].iter().map(|m| (m.id.as_str(), m.available, m.reason.as_deref().unwrap())).collect();
        assert_eq!(
            off,
            [
                ("moss", false, "it is not downloaded"),
                ("down", false, "its status feed is not reachable"),
                ("mute", false, "its service does not say what it can make"),
            ]
        );
        let error = catalog.choose(None, Capability::SoundEffect).unwrap_err();
        assert_eq!(error.to_string(), "Hearth's MOSS is not available: it is not downloaded.");
    }
}
