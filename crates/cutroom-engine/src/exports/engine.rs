//! The engine calls the export jobs need (Scarlet v0.1.1666). The server's typed engine client
//! implements [`ExportEngine`]; every call must carry its own timeout.

use std::collections::HashSet;
use std::path::Path;
use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::ExportError;

/// The name and footage of one version of a project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CutInfo {
    /// The project's name, used to name the export.
    pub project_name: String,
    /// The media the version's timeline uses.
    pub sources: Vec<CutSource>,
}

/// The picture a mix is set to; the parts of the engine's `ProjectSettings` that shape a film.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub struct Shape {
    /// Pixels.
    pub width: u32,
    /// Pixels.
    pub height: u32,
    /// Frames a second.
    pub fps: f64,
}

// The parts of Scarlet's `Project` and `cut_branches` answers a mix's settings are read from.
#[derive(Deserialize)]
struct OpenSettings {
    branch: Option<String>,
    settings: Shape,
}

#[derive(Deserialize)]
struct Branch {
    name: String,
    settings: Shape,
}

/// The mix the engine makes when a project is made.
pub(super) const MAIN_MIX: &str = "main";

impl Shape {
    /// The settings of the mix `name`, from `GET /projects/:id` and `GET /projects/:id/branches`. The open mix's are
    /// the project's own, which the engine draws it with.
    ///
    /// # Errors
    ///
    /// [`ExportError::Engine`] when either answer is not what Scarlet sends; [`ExportError::Invalid`] when the
    /// project has no such mix.
    pub fn of_mix(project: &Value, branches: &Value, name: &str) -> Result<Self, ExportError> {
        let open: OpenSettings = read(&project["project"], "project")?;
        if open.branch.as_deref().unwrap_or(MAIN_MIX) == name {
            return Ok(open.settings);
        }
        let branches: Vec<Branch> = read(&branches["branches"], "list of mixes")?;
        branches
            .into_iter()
            .find(|branch| branch.name == name)
            .map(|branch| branch.settings)
            .ok_or_else(|| ExportError::Invalid(format!("there is no mix named {name}")))
    }
}

fn read<T: DeserializeOwned>(answer: &Value, what: &str) -> Result<T, ExportError> {
    T::deserialize(answer).map_err(|e| ExportError::Engine(format!("its {what} could not be read: {e}")))
}

/// One piece of footage in a cut.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CutSource {
    /// The engine's media id.
    pub media_id: String,
    /// The media's name, never its path.
    pub name: String,
}

// The parts of Scarlet's `Project` and `Timeline` a `CutInfo` needs.
#[derive(Deserialize)]
struct EngineProject {
    name: String,
    media: Vec<EngineMedia>,
}

#[derive(Deserialize)]
struct EngineMedia {
    id: String,
    name: String,
}

#[derive(Deserialize)]
struct EngineTimeline {
    tracks: Vec<EngineTrack>,
    /// What its compound clips play, by the media id they name.
    #[serde(default)]
    compounds: Vec<EngineCompound>,
}

#[derive(Deserialize)]
struct EngineCompound {
    id: String,
    tracks: Vec<EngineTrack>,
}

impl EngineTimeline {
    /// The media ids `tracks` play, in the order they appear, a compound clip's where it does. Each compound clip is
    /// read once, so one that held itself would end too.
    fn played<'a>(&'a self, tracks: &'a [EngineTrack], read: &mut HashSet<&'a str>, found: &mut Vec<&'a str>) {
        for clip in tracks.iter().flat_map(|track| &track.clips).filter(|clip| clip.kind == "media") {
            let Some(id) = clip.media_id.as_deref().filter(|id| read.insert(*id)) else { continue };
            match self.compounds.iter().find(|compound| compound.id == id) {
                Some(compound) => self.played(&compound.tracks, read, found),
                None => found.push(id),
            }
        }
    }
}

#[derive(Deserialize)]
struct EngineTrack {
    clips: Vec<EngineClip>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EngineClip {
    kind: String,
    #[serde(default)]
    media_id: Option<String>,
}

impl CutInfo {
    /// Reads the engine's answers, as sent: `project` from `GET /projects/:id` and `timeline` from
    /// `GET /projects/:id/timeline?version=`. The sources are the media the timeline's clips use,
    /// those inside its compound clips too, each once, in the order they appear.
    ///
    /// # Errors
    ///
    /// [`ExportError::Engine`] when either answer is not what Scarlet sends.
    pub fn from_engine(project: &Value, timeline: &Value) -> Result<Self, ExportError> {
        // `{project, ...}` and `{timeline}` wrap the two.
        let project: EngineProject = read(&project["project"], "project")?;
        let timeline: EngineTimeline = read(&timeline["timeline"], "timeline")?;
        let mut used = Vec::new();
        timeline.played(&timeline.tracks, &mut HashSet::new(), &mut used);
        let sources = used
            .into_iter()
            .filter_map(|id| project.media.iter().find(|media| media.id == id))
            .map(|media| CutSource { media_id: media.id.clone(), name: media.name.clone() })
            .collect();
        Ok(Self { project_name: project.name, sources })
    }
}

/// The body of `POST /projects/:id/renders`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenderSpec {
    /// The timeline version to draw.
    pub version: String,
    /// `full`, or `export` for custom output settings.
    pub kind: &'static str,
    /// `preview` or `delivery`.
    pub quality: &'static str,
    /// Set only for original quality.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub export_options: Option<ExportOptions>,
    /// A UUID; releasing it lets the engine stop or discard the render.
    pub owner: String,
    /// The mix whose settings the engine is asked to draw with; goes in the query, not the body.
    #[serde(skip)]
    pub mix: Option<String>,
}

/// The engine's `ExportOptions`, as far as `OpenCutRoom` sets them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportOptions {
    /// Keeps HDR and uses 320 kb/s sound.
    pub best_quality: bool,
}

/// Where a render stands. Deserializes the engine's `Render`; other fields are ignored.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Render {
    /// The engine's render id.
    pub id: String,
    /// The version it draws.
    pub version: String,
    /// Queued, running or over.
    pub state: RenderState,
    /// 0 to 1.
    #[serde(default)]
    pub progress: f64,
    /// Why it failed, for the editor.
    #[serde(default)]
    pub error: Option<String>,
    /// The settings the engine drew it with.
    #[serde(default, rename = "projectSettings")]
    pub settings: Option<Shape>,
}

/// The engine's render states.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RenderState {
    /// Waiting for the encoder.
    Queued,
    /// Encoding.
    Running,
    /// The file is ready.
    Done,
    /// Ended without a file.
    Failed,
    /// Stopped by the engine or a client.
    Cancelled,
}

/// The answer of `POST /projects/:id/versions/:v/handoff`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HandoffBundle {
    /// What the folder holds; the caller writes it.
    pub files: Vec<HandoffFile>,
    /// Processed audio waits in this staging folder until released.
    #[serde(default)]
    pub staging: Option<String>,
    /// False on a silent timeline; absent when audio was not asked for.
    #[serde(default)]
    pub processed_audio: Option<bool>,
}

/// One file of the handoff folder.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum HandoffFile {
    /// A file the engine wrote as text.
    Text {
        /// Relative to the folder.
        path: String,
        /// The whole content.
        text: String,
    },
    /// A copy of a file on the engine's computer, which is cutroom's.
    Copy {
        /// Relative to the folder.
        path: String,
        /// The absolute file to copy.
        source: std::path::PathBuf,
        /// Its size in bytes.
        size: u64,
    },
}

/// The engine calls of the export jobs.
pub trait ExportEngine: Send + Sync {
    /// The project's name and the media `version` of its timeline uses.
    fn cut(&self, project_id: &str, version: &str) -> impl Future<Output = Result<CutInfo, ExportError>> + Send;

    /// The picture the mix `mix` is set to.
    fn mix_shape(&self, project_id: &str, mix: &str) -> impl Future<Output = Result<Shape, ExportError>> + Send;

    /// `GET /projects/:id/export-reports?renderId=&wait=`: the engine's measurements of one finished export, as it
    /// sends them.
    fn export_report(
        &self,
        project_id: &str,
        render_id: &str,
        wait: Duration,
    ) -> impl Future<Output = Result<Value, ExportError>> + Send;

    /// `POST /projects/:id/renders`.
    fn request_render(
        &self,
        project_id: &str,
        spec: &RenderSpec,
    ) -> impl Future<Output = Result<Render, ExportError>> + Send;

    /// `GET /renders/:id?wait=`: the render once it is over, or as it stands after `wait`.
    fn wait_render(&self, render_id: &str, wait: Duration) -> impl Future<Output = Result<Render, ExportError>> + Send;

    /// `DELETE /renders/:id/owners/:owner`.
    fn release_render(&self, render_id: &str, owner: &str) -> impl Future<Output = Result<(), ExportError>> + Send;

    /// Streams `GET /renders/:id/file` into the new file `dest`.
    fn download_render(&self, render_id: &str, dest: &Path) -> impl Future<Output = Result<(), ExportError>> + Send;

    /// `POST /projects/:id/versions/:v/handoff[?branch=]`; `folder` is the path as the Mac will see it, and
    /// `branch` the mix the timeline files are titled after.
    fn handoff(
        &self,
        project_id: &str,
        version: &str,
        branch: Option<&str>,
        folder: &str,
        processed_audio: bool,
    ) -> impl Future<Output = Result<HandoffBundle, ExportError>> + Send;

    /// `DELETE /api/devices/handoffs/:staging`.
    fn release_handoff(&self, staging: &str) -> impl Future<Output = Result<(), ExportError>> + Send;
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_cut_lists_each_used_media_once_in_clip_order() {
        let project = json!({"project": {"name": "Lake", "media": [
            {"id": "a", "name": "A.mov", "path": "/private/A.mov"},
            {"id": "b", "name": "B.mov"},
            {"id": "unused", "name": "C.mov"},
        ]}});
        let timeline = json!({"timeline": {"tracks": [
            {"clips": [{"kind": "media", "mediaId": "b"}, {"kind": "text", "text": "Hi"}]},
            {"clips": [{"kind": "media", "mediaId": "a"}, {"kind": "media", "mediaId": "b"},
                       {"kind": "media", "mediaId": "gone"}]},
        ]}});

        let cut = CutInfo::from_engine(&project, &timeline).expect("read");

        assert_eq!(cut.project_name, "Lake");
        let used: Vec<_> = cut.sources.iter().map(|s| (s.media_id.as_str(), s.name.as_str())).collect();
        assert_eq!(used, [("b", "B.mov"), ("a", "A.mov")]);
    }

    #[test]
    fn a_cut_lists_the_media_inside_its_compound_clips_and_not_in_unused_ones() {
        let media = |id: &str| json!({"id": id, "name": id});
        let project = json!({"project": {"name": "Lake", "media": [media("a"), media("b"), media("c"), media("d")]}});
        let play = |id: &str| json!({"clips": [{"kind": "media", "mediaId": id}]});
        let timeline = json!({"timeline": {
            "tracks": [play("compound_1"), play("d")],
            "compounds": [
                {"id": "compound_1", "tracks": [play("a"), play("compound_2")]},
                {"id": "compound_2", "tracks": [play("b"), play("a")]},
                {"id": "compound_3", "tracks": [play("c")]},
            ],
        }});
        let cut = CutInfo::from_engine(&project, &timeline).expect("read");
        assert_eq!(cut.sources.iter().map(|s| s.media_id.as_str()).collect::<Vec<_>>(), ["a", "b", "d"]);
    }

    #[test]
    fn an_answer_without_a_name_is_refused() {
        let project = json!({"project": {"media": []}});
        let timeline = json!({"timeline": {"tracks": []}});
        let error = CutInfo::from_engine(&project, &timeline).expect_err("refused");
        assert!(matches!(error, ExportError::Engine(_)), "{error:?}");
    }
}
