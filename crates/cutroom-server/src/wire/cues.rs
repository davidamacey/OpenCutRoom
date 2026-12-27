//! Editing cues (`cutroom_suite::cues`): the settings in effect, the engine's sound facts and the `transcribe_links`
//! table.

use cutroom_core::store::sound_facts::{SoundAnalysis, SoundMoment};
use cutroom_suite::cues::{CueError, CueSettings, CuesState};

use crate::state::AppState;

fn internal(e: &cutroom_core::Error) -> CueError {
    CueError::Internal(e.to_string())
}

impl CuesState for AppState {
    fn cue_settings(&self) -> impl Future<Output = CueSettings> + Send {
        let settings = self.settings.get();
        std::future::ready(CueSettings {
            enabled: settings.cues_enabled,
            emotion: settings.cues_emotion,
            backend_url: settings.transcribe_backend_url.clone(),
            backend_token: settings.transcribe_backend_token.as_ref().map(|t| t.expose().to_owned()),
        })
    }

    async fn heard(
        &self,
        project: String,
        media: String,
    ) -> Result<Option<(SoundAnalysis, Vec<SoundMoment>)>, CueError> {
        self.store.sound_of_media(project, media).await.map_err(|e| internal(&e))
    }

    async fn transcribe_link(&self, project: String, media: String) -> Result<Option<String>, CueError> {
        self.store.transcribe_file(project, media).await.map_err(|e| internal(&e))
    }

    async fn set_transcribe_link(&self, project: String, media: String, file: String) -> Result<(), CueError> {
        self.store.link_transcribe_file(project, media, file).await.map_err(|e| internal(&e))
    }

    async fn remove_transcribe_link(&self, project: String, media: String) -> Result<bool, CueError> {
        self.store.unlink_transcribe_file(project, media).await.map_err(|e| internal(&e))
    }
}
