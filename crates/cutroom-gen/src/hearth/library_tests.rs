//! The library calls, with answers in the shapes of `OpenSoundRoom`'s contract as the gateway passes them on.

use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde_json::{Value, json};

use super::*;
use crate::{
    library::{AddSound, SoundSearch, SoundSource},
    provider::Polled,
    sound::SoundKind,
    testing::{Log, Seen, serve},
};

const JOB: &str = "11111111-1111-7111-8111-111111111111";

async fn provider(answer: impl Fn(&Seen) -> Response + Clone + Send + Sync + 'static) -> (HearthProvider, Log) {
    let (url, log) = serve(answer).await;
    (HearthProvider::new(HearthConfig::new(url, "secret-key")).unwrap(), log)
}

fn item(licence: &str, attribution: &str) -> Value {
    json!({ "source": "openverse", "item_id": "8ff1", "title": "Rain\non tin", "creator": "Ann",
        "page_url": "javascript:alert(1)", "preview_url": "https://cdn.freesound.org/1.mp3", "seconds": 8.2, "bpm": null,
        "licence": { "id": licence, "url": "https://creativecommons.org/x", "home_use_only": false },
        "attribution": attribution })
}

fn rain(source: Option<SoundSource>) -> SoundSearch {
    SoundSearch {
        q: " rain & tin ".into(),
        sound: SoundKind::SoundEffect,
        source,
        cursor: Some("2".into()),
        limit: None,
    }
}

#[tokio::test]
async fn a_search_sends_the_words_and_reads_each_sound_with_its_credit() {
    let mut odd_id = item("CC0-1.0", "");
    odd_id["item_id"] = "../jobs".into();
    let items = json!([item("CC-BY-4.0", "\"Rain\" by Ann, CC BY 4.0"), item("CC-BY-4.0", " "), item("CC0-1.0", ""),
        odd_id, { "new": "shape" }]);
    let page = json!({ "items": items, "next_cursor": "3" }).to_string();
    let (hearth, log) = provider(move |_| page.clone().into_response()).await;
    let found = hearth.search_sounds(&rain(None)).await.unwrap();
    let seen = log.lock().unwrap()[0].clone();
    let path = "/v1/sound/library/search?q=rain+%26+tin&kind=sound_effect&source=openverse&limit=20&cursor=2";
    assert_eq!((seen.path.as_str(), seen.authorization.as_deref()), (path, Some("Bearer secret-key")));
    assert_eq!((found.items.len(), found.next_cursor.as_deref()), (3, Some("3")));
    let [credited, uncredited, free] = found.items.as_slice() else { unreachable!("{found:?}") };
    assert_eq!((credited.title.as_str(), credited.page_url.as_deref()), ("Rain on tin", None));
    assert_eq!((credited.credit.as_deref(), &credited.unusable), (Some("\"Rain\" by Ann, CC BY 4.0"), &None));
    assert!(uncredited.unusable.as_deref().unwrap().contains("credit line"), "{uncredited:?}");
    assert_eq!((&free.credit, &free.unusable), (&None, &None));
}

#[tokio::test]
async fn a_library_without_its_key_is_off_with_the_reason_and_a_limit_says_how_long() {
    let refusal = r#"{"code":"source_not_set_up","message":"This library needs your key: see Settings."}"#;
    let (hearth, _) = provider(move |_| (StatusCode::CONFLICT, refusal).into_response()).await;
    let error = hearth.search_sounds(&rain(Some(SoundSource::Freesound))).await.unwrap_err();
    let said = "Freesound is not set up in OpenSoundRoom. It says: This library needs your key: see Settings.";
    assert_eq!((error.code(), error.to_string().as_str()), ("sound_library_off", said));
    let (hearth, _) =
        provider(|_| (StatusCode::TOO_MANY_REQUESTS, [("retry-after", "90")], "{}").into_response()).await;
    let error = hearth.search_sounds(&rain(None)).await.unwrap_err();
    assert!(matches!(error, GenError::LibraryLimit { retry_after_s: 90 }), "{error:?}");
}

#[tokio::test]
async fn the_library_is_ready_only_when_the_service_says_so() {
    let answers = |ready: bool| {
        json!({ "operations": [{ "id": "music", "ready": true, "reason": null },
            { "id": "library_import", "ready": ready, "reason": "its worker is not running" }] })
        .to_string()
    };
    let (yes, no) = (answers(true), answers(false));
    let (hearth, _) = provider(move |_| yes.clone().into_response()).await;
    hearth.library_ready().await.unwrap();
    let (hearth, _) = provider(move |_| no.clone().into_response()).await;
    assert!(hearth.library_ready().await.unwrap_err().to_string().contains("its worker is not running"));
    let (hearth, _) = provider(|_| StatusCode::NOT_FOUND.into_response()).await;
    assert!(hearth.library_ready().await.unwrap_err().to_string().contains("OpenSoundRoom"));
}

#[tokio::test]
async fn a_sound_is_fetched_as_a_job_of_the_service() {
    let mut origin = item("CC-BY-4.0", "\"Rain\" by Ann, CC BY 4.0");
    origin.as_object_mut().unwrap().extend(json!({ "type": "library", "preview": true }).as_object().unwrap().clone());
    let done = json!({ "job_id": JOB, "status": "succeeded", "outputs": [{ "id": JOB, "media_type": "audio/mpeg",
        "origin": origin, "measured": { "seconds": 8.3, "loudness_lufs": null } }] });
    let failed = json!({ "job_id": JOB, "status": "failed", "error": "Its licence is not one that is allowed here." });
    let (hearth, log) = provider(move |seen| {
        let body = if seen.path.ends_with("failed") { &failed } else { &done };
        body.to_string().into_response()
    })
    .await;
    let sound = AddSound {
        source: SoundSource::Openverse,
        item_id: "8ff1".into(),
        sound: SoundKind::SoundEffect,
        at: Some(3.0),
        seconds: None,
        branch: None,
    };
    assert_eq!(hearth.start_import(&sound).await.unwrap(), JOB);
    let body: Value = serde_json::from_str(&log.lock().unwrap()[0].body).unwrap();
    let params = json!({ "source": "openverse", "item_id": "8ff1", "kind": "sound_effect" });
    assert_eq!(body, json!({ "operation": "library_import", "params": params }));
    let state = hearth.import_state(JOB).await.unwrap();
    let Polled::Done(file) = state else { unreachable!("{state:?}") };
    assert_eq!((file.extension, file.seconds, file.preview), ("mp3", 8.3, true));
    assert_eq!(file.sound.credit.as_deref(), Some("\"Rain\" by Ann, CC BY 4.0"));
    let said = "OpenSoundRoom could not fetch the sound: Its licence is not one that is allowed here.";
    assert_eq!(hearth.import_state("failed").await.unwrap(), Polled::Failed(said.into()));
}
