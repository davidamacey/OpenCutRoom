//! Free sounds and music over the gateway's `/v1/sound`: `OpenSoundRoom` searches the libraries, holds their keys and
//! fetches the files (its `docs-site/docs/using/jobs.md`, "Libraries"). Nothing here talks to a library itself.

use reqwest::{StatusCode, Url, header::RETRY_AFTER};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{
    HearthProvider, MAX_STATUS, SHORT, UPLOAD, http,
    http::{one_line, whole_line},
    sound::{Accepted, Job, Measured, WireLicence, extension, unusable},
};
use crate::{
    error::GenError,
    library::{AddSound, ImportState, ImportedSound, LibrarySound, LibrarySounds, SoundSearch, SoundSource, credit},
};
use cutroom_core::id::safe_segment;

/// The service may wait 20 s for the library.
const SEARCH: std::time::Duration = std::time::Duration::from_secs(25);
/// A search page may hold 50 items, each with its texts.
const MAX_PAGE: usize = 4 * MAX_STATUS;
const NO_SERVICE: &str = "Free sounds come from OpenSoundRoom, set up in Hearth. This Hearth does not offer it.";

#[derive(Deserialize)]
struct Operations {
    operations: Vec<Operation>,
}

#[derive(Deserialize)]
struct Operation {
    id: String,
    ready: bool,
    reason: Option<String>,
}

#[derive(Deserialize)]
struct Page {
    items: Vec<Value>,
    next_cursor: Option<String>,
}

/// An item of a search, or the origin of a fetched file: both name the sound with the same fields.
#[derive(Deserialize)]
struct Item {
    source: SoundSource,
    #[serde(rename = "item_id")]
    id: String,
    title: String,
    creator: Option<String>,
    page_url: String,
    preview_url: Option<String>,
    seconds: Option<f64>,
    bpm: Option<f64>,
    licence: WireLicence,
    #[serde(default)]
    attribution: String,
}

#[derive(Deserialize)]
struct Fetched {
    id: String,
    media_type: String,
    origin: Origin,
    measured: Measured,
}

#[derive(Deserialize)]
struct Origin {
    #[serde(flatten)]
    item: Item,
    #[serde(default)]
    preview: bool,
}

fn web(url: String) -> Option<String> {
    Url::parse(&url).is_ok_and(|url| matches!(url.scheme(), "http" | "https")).then_some(url)
}

impl From<Item> for LibrarySound {
    fn from(item: Item) -> Self {
        let title = one_line(&item.title);
        let creator = item.creator.as_deref().map(one_line).filter(|name| !name.is_empty());
        let licence = item.licence.into();
        let (credit, unusable) = match credit(&title, creator.as_deref(), &licence, &whole_line(&item.attribution)) {
            Ok(credit) => (credit, None),
            Err(why) => (None, Some(why)),
        };
        Self {
            source: item.source,
            item_id: item.id,
            title,
            creator,
            page_url: web(item.page_url),
            preview_url: item.preview_url.and_then(web),
            seconds: item.seconds,
            bpm: item.bpm,
            licence,
            credit,
            unusable,
        }
    }
}

impl TryFrom<Fetched> for ImportedSound {
    type Error = GenError;

    fn try_from(file: Fetched) -> Result<Self, GenError> {
        Ok(Self {
            extension: extension(&file.media_type)?,
            id: file.id,
            seconds: file.measured.seconds,
            preview: file.origin.preview,
            sound: file.origin.item.into(),
        })
    }
}

impl HearthProvider {
    pub(super) async fn library_state(&self) -> Result<(), GenError> {
        let call = self.client.get(self.gateway("/v1/sound/operations")).bearer_auth(&self.config.api_key);
        let answer: Operations = match self.read_json(call.timeout(SHORT), MAX_STATUS).await {
            Err(GenError::NotFound(_)) => return Err(GenError::LibraryOff(NO_SERVICE.into())),
            answer => answer?,
        };
        match answer.operations.into_iter().find(|operation| operation.id == "library_import") {
            Some(Operation { ready: true, .. }) => Ok(()),
            Some(Operation { reason, .. }) => {
                let why = reason.as_deref().map_or_else(|| "it does not say why".into(), one_line);
                Err(GenError::LibraryOff(format!("OpenSoundRoom cannot fetch free sounds now: {why}.")))
            }
            None => Err(GenError::LibraryOff("This OpenSoundRoom has no libraries of free sounds.".into())),
        }
    }

    pub(super) async fn search_library(&self, search: &SoundSearch) -> Result<LibrarySounds, GenError> {
        let mut url = Url::parse(&self.gateway("/v1/sound/library/search"))
            .map_err(|_| GenError::Upstream("The Hearth address is not usable.".into()))?;
        let source = search.source.unwrap_or_default();
        url.query_pairs_mut()
            .append_pair("q", search.q.trim())
            .append_pair("kind", search.sound.operation())
            .append_pair("source", source.id())
            .append_pair("limit", &search.limit().to_string());
        if let Some(cursor) = &search.cursor {
            url.query_pairs_mut().append_pair("cursor", cursor);
        }
        let call = self.client.get(url).bearer_auth(&self.config.api_key).timeout(SEARCH);
        let response = call.send().await.map_err(|e| http::transport(&e))?;
        let response = match response.status() {
            StatusCode::CONFLICT => {
                let said = http::bounded(response, 16 * 1024).await.ok().and_then(|body| http::detail(&body));
                let said = said.map(|said| format!(" It says: {said}.")).unwrap_or_default();
                let name = source.name();
                return Err(GenError::LibraryOff(format!("{name} is not set up in OpenSoundRoom.{said}")));
            }
            StatusCode::TOO_MANY_REQUESTS => {
                let wait = response.headers().get(RETRY_AFTER).and_then(|v| v.to_str().ok()?.parse().ok());
                return Err(GenError::LibraryLimit { retry_after_s: wait.unwrap_or(60) });
            }
            _ => http::checked(response).await?,
        };
        let body = http::bounded(response, MAX_PAGE).await?;
        let page: Page = serde_json::from_slice(&body).map_err(|_| unusable("list of sounds"))?;
        // An item this version cannot read, or whose id would change an address, hides no other.
        let items = page.items.into_iter().filter_map(|item| serde_json::from_value::<Item>(item).ok());
        let items = items.filter(|item| safe_segment(&item.id)).map(LibrarySound::from).collect();
        Ok(LibrarySounds { items, next_cursor: page.next_cursor })
    }

    pub(super) async fn queue_import(&self, sound: &AddSound) -> Result<String, GenError> {
        let params = json!({ "source": sound.source, "item_id": sound.item_id, "kind": sound.sound });
        let call = self.client.post(self.gateway("/v1/sound/jobs")).bearer_auth(&self.config.api_key);
        let call = call.json(&json!({ "operation": "library_import", "params": params })).timeout(UPLOAD);
        let accepted: Accepted = self.read_json(call, MAX_STATUS).await?;
        Ok(accepted.job_id)
    }

    pub(super) async fn read_import(&self, id: &str) -> Result<ImportState, GenError> {
        let call = self.client.get(self.sound_url("jobs", id, "")?).bearer_auth(&self.config.api_key);
        let job: Job<Fetched> = self.read_json(call.timeout(SHORT), MAX_STATUS).await?;
        Ok(job.state("OpenSoundRoom could not fetch the sound", |files| {
            files.into_iter().next().ok_or_else(|| unusable("sound")).and_then(ImportedSound::try_from)
        }))
    }
}
