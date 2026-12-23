//! The values the desktop app gives `cutroom`'s configuration, in place of the container's environment.
//!
//! Three layers, first match wins: what the app decides (bundled files, the access token), then the user's own
//! environment (suite addresses and keys, another data folder), then desktop defaults.

use std::io;
use std::path::{Path, PathBuf};

use crate::layout::Layout;

/// The file in the data folder that lists the folders the file browser may show.
pub const MEDIA_LIST: &str = "media-folders.txt";

/// The user's folders the app works with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folders {
    /// Database, engine library, assistant home.
    pub data: PathBuf,
    /// Finished films.
    pub films: PathBuf,
    /// Final Cut handoff folders.
    pub handoff: PathBuf,
    /// Folders the file browser may show.
    pub media: Vec<PathBuf>,
}

impl Folders {
    /// The folders for this start. Films go in an `OpenCutRoom` folder under `videos`, handoffs in the data folder,
    /// and the file browser shows the folders listed in [`MEDIA_LIST`], at first `defaults`. `env` supplies
    /// `CUTROOM_DATA` when the user set it.
    ///
    /// # Errors
    /// Any I/O error from the list.
    pub fn open(
        data: &Path,
        videos: &Path,
        defaults: &[PathBuf],
        env: impl Fn(&str) -> Option<String>,
        exists: impl Fn(&Path) -> bool,
    ) -> io::Result<Self> {
        let data = env("CUTROOM_DATA").map_or_else(|| data.to_path_buf(), PathBuf::from);
        let media = media_folders(&data, defaults, exists)?;
        Ok(Self { films: videos.join("OpenCutRoom"), handoff: data.join("handoff"), media, data })
    }
}

/// The folders in [`MEDIA_LIST`] that are there now. The list is written with `defaults` when there is none.
fn media_folders(data: &Path, defaults: &[PathBuf], exists: impl Fn(&Path) -> bool) -> io::Result<Vec<PathBuf>> {
    let list = data.join(MEDIA_LIST);
    let text = match std::fs::read_to_string(&list) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let mut text = String::from("# Folders OpenCutRoom may show, one a line. Read at each start.\n");
            for folder in defaults {
                text.push_str(&folder.to_string_lossy());
                text.push('\n');
            }
            std::fs::create_dir_all(data)?;
            // Written whole or not at all.
            let staging = list.with_extension("new");
            std::fs::write(&staging, &text)?;
            std::fs::rename(&staging, &list)?;
            text
        }
        Err(error) => return Err(error),
    };
    Ok(text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(PathBuf::from)
        .filter(|folder| exists(folder))
        .collect())
}

/// The value of configuration variable `key`, or `None`.
#[must_use]
pub fn value(
    key: &str,
    layout: &Layout,
    folders: &Folders,
    token: &str,
    env: impl Fn(&str) -> Option<String>,
) -> Option<String> {
    let path = |p: &Path| Some(p.to_string_lossy().into_owned());
    match key {
        "CUTROOM_ACCESS_TOKEN" => Some(token.to_owned()),
        // The token replaces the password; an exported web password must not apply here.
        "CUTROOM_PASSWORD" => Some(String::new()),
        "CUTROOM_DATA" => path(&folders.data),
        "CUTROOM_STATIC" => path(&layout.page),
        "CUTROOM_SCARLET" => path(&layout.scarlet),
        "CUTROOM_NODE" => path(&layout.node),
        "CUTROOM_ENGINE_BIN" => path(&layout.engine),
        "CUTROOM_MCP" => path(&layout.mcp),
        "CUTROOM_SKILLS" => path(&layout.skills),
        "SCARLET_SAMPLE_DIR" => path(&layout.sample),
        // Never the home of a Scarlet installed beside us.
        "SCARLET_HOME" => path(&folders.data.join("agent")),
        _ => env(key).or_else(|| match key {
            "CUTROOM_ENGINE_PORT" => Some("0".to_owned()),
            "CUTROOM_MEDIA_ROOTS" => {
                Some(folders.media.iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>().join(","))
            }
            "CUTROOM_FILMS_DIR" => path(&folders.films),
            "CUTROOM_EXPORTS_DIR" => path(&folders.handoff),
            _ => None,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::Os;

    fn layout() -> Layout {
        Layout::new(Path::new("/usr/bin"), Path::new("/res"), Os::Linux)
    }

    fn scratch(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("opencutroom-settings-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        root
    }

    fn folders() -> Folders {
        Folders {
            data: PathBuf::from("/h/data"),
            films: PathBuf::from("/h/Videos/OpenCutRoom"),
            handoff: PathBuf::from("/h/data/handoff"),
            media: vec![PathBuf::from("/h/Videos"), PathBuf::from("/h/Pictures")],
        }
    }

    #[test]
    fn films_go_to_the_video_folder_and_handoffs_to_the_app_data() {
        let root = scratch("films");
        let videos = root.join("Videos");
        let f = Folders::open(&root.join("data"), &videos, &[], |_| None, |_| true).unwrap();
        assert_eq!(f.films, videos.join("OpenCutRoom"));
        assert_eq!(f.handoff, root.join("data").join("handoff"));
        let moved = Folders::open(
            &root.join("data"),
            &videos,
            &[],
            |k| (k == "CUTROOM_DATA").then(|| root.join("big").to_string_lossy().into_owned()),
            |_| true,
        )
        .unwrap();
        assert_eq!(moved.data, root.join("big"));
        assert_eq!(moved.handoff, root.join("big").join("handoff"));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn media_folders_start_as_the_defaults_and_then_are_the_users() {
        let root = scratch("media");
        let data = root.join("data");
        let defaults = [root.join("Videos"), root.join("Pictures"), root.join("Gone")];
        let exists = |path: &Path| !path.ends_with("Gone");
        let first = Folders::open(&data, &root, &defaults, |_| None, exists).unwrap();
        assert_eq!(first.media, [root.join("Videos"), root.join("Pictures")]);
        let list = data.join(MEDIA_LIST);
        let written = std::fs::read_to_string(&list).unwrap();
        assert!(written.starts_with('#'), "{written}");
        std::fs::write(&list, "# mine\n\n  /footage  \n/Gone\n").unwrap();
        let second = Folders::open(&data, &root, &defaults, |_| None, exists).unwrap();
        assert_eq!(second.media, [PathBuf::from("/footage")]);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn the_apps_own_values_beat_the_environment_and_defaults_do_not() {
        let env = |k: &str| match k {
            "CUTROOM_PASSWORD" => Some("short".to_owned()),
            "CUTROOM_STATIC" | "SCARLET_HOME" => Some("/elsewhere".to_owned()),
            "CUTROOM_FILMS_DIR" => Some("/my/films".to_owned()),
            "CUTROOM_HEARTH_URL" => Some("http://hearth.test".to_owned()),
            _ => None,
        };
        let f = folders();
        let get = |k: &str| value(k, &layout(), &f, "tok", env);
        assert_eq!(get("CUTROOM_ACCESS_TOKEN").as_deref(), Some("tok"));
        assert_eq!(get("CUTROOM_PASSWORD").as_deref(), Some(""), "a web password must not apply to the desktop app");
        assert_eq!(get("CUTROOM_STATIC").as_deref(), Some("/res/page"));
        assert_eq!(get("SCARLET_HOME").as_deref(), Some("/h/data/agent"));
        assert_eq!(get("CUTROOM_ENGINE_BIN").as_deref(), Some("/res/bin/scarlet-engine"));
        assert_eq!(get("CUTROOM_NODE").as_deref(), Some("/res/bin/cutroom-node"));
        assert_eq!(get("CUTROOM_SCARLET").as_deref(), Some("/res/scarlet"));
        assert_eq!(get("CUTROOM_MCP").as_deref(), Some("/res/mcp/dist/index.js"));
        assert_eq!(get("CUTROOM_FILMS_DIR").as_deref(), Some("/my/films"));
        assert_eq!(get("CUTROOM_EXPORTS_DIR").as_deref(), Some("/h/data/handoff"));
        assert_eq!(get("CUTROOM_ENGINE_PORT").as_deref(), Some("0"));
        assert_eq!(get("CUTROOM_MEDIA_ROOTS").as_deref(), Some("/h/Videos,/h/Pictures"));
        assert_eq!(get("CUTROOM_HEARTH_URL").as_deref(), Some("http://hearth.test"));
        assert_eq!(get("CUTROOM_LOCAL_MODEL_URL"), None);
    }
}
